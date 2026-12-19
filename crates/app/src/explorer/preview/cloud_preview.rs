//! A single explicit Quick Look request for a Windows cloud placeholder.
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use arke_core::{Entry, EntryKind, fs::Fs};
use gpui::Context;

use super::load::PreviewScope;
use super::{Explorer, Preview, PreviewBody, Saved, saved_since, spawn_thread};

const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(90);

pub(super) fn can_download(path: &Path, entry: &Entry) -> bool {
    cfg!(windows)
        && !arke_core::remote::is_remote(path)
        && entry.kind == EntryKind::File
        && entry.is_cloud_placeholder()
}

pub(super) struct CloudDownload {
    pub(super) path: PathBuf,
    generation: u64,
    cancelled: Arc<AtomicBool>,
}

impl Drop for CloudDownload {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

/// Opening the file for content permits Windows and the sync provider to recall its ranges.
/// Read through this one handle to the listed end; it also works for providers that download
/// lazily on first read rather than at open. No pin, sibling reads, or replacement file.
fn download(fs: &dyn Fs, path: &Path, requested: &Entry, cancelled: &AtomicBool) -> io::Result<Entry> {
    let current = fs.stat(path)?;
    if current.kind != EntryKind::File || saved_since(requested, &current) == Saved::Content {
        return Err(io::Error::other("cloud placeholder was replaced"));
    }
    if !current.is_cloud_placeholder() {
        return Ok(current);
    }
    if cancelled.load(Ordering::Relaxed) {
        return Err(io::ErrorKind::Interrupted.into());
    }
    // Open even an empty placeholder for providers that recall it at open.
    let mut reader = fs.open(path)?;
    read_ranges(&mut reader, current.size, cancelled)?;
    drop(reader);
    let local = fs.stat(path)?;
    if saved_since(&current, &local) == Saved::Content || local.is_cloud_placeholder() {
        return Err(io::Error::other("cloud provider didn't leave this file available locally"));
    }
    Ok(local)
}

fn read_ranges(reader: &mut impl Read, size: u64, cancelled: &AtomicBool) -> io::Result<()> {
    let mut remaining = size;
    let mut buffer = vec![0_u8; 128 * 1024];
    while remaining != 0 {
        if cancelled.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let limit = remaining.min(buffer.len() as u64) as usize;
        match reader.read(&mut buffer[..limit]) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => remaining -= n as u64,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

impl Explorer {
    pub(super) fn download_for_look(
        &mut self,
        path: PathBuf,
        entry: Entry,
        cx: &mut Context<Self>,
    ) {
        let generation = self.preview.update(cx, |pane, cx| {
            let generation = pane.previewer.next_generation();
            pane.reset_zoom(cx);
            pane.set_preview(
                Some(Preview {
                    path: path.clone(),
                    entry: entry.clone(),
                    body: PreviewBody::CloudDownloading,
                }),
                cx,
            );
            cx.notify();
            generation
        });
        let cancelled = Arc::new(AtomicBool::new(false));
        self.quick_look.cloud_download = Some(CloudDownload {
            path: path.clone(),
            generation,
            cancelled: Arc::clone(&cancelled),
        });
        let fs = Arc::clone(&self.services.fs);
        let (tx, rx) = flume::bounded(1);
        spawn_thread("cloud-preview-download", move || {
            let _ = tx.send(download(fs.as_ref(), &path, &entry, &cancelled));
        });
        cx.spawn(async move |this, cx| {
            if let Ok(result) = rx.recv_async().await {
                let _ = this.update(cx, |this, cx| {
                    this.finish_cloud_preview(generation, result, cx);
                });
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DOWNLOAD_TIMEOUT).await;
            let _ = this.update(cx, |this, cx| {
                this.finish_cloud_preview(
                    generation,
                    Err(io::ErrorKind::TimedOut.into()),
                    cx,
                );
            });
        })
        .detach();
    }

    fn finish_cloud_preview(
        &mut self,
        generation: u64,
        result: io::Result<Entry>,
        cx: &mut Context<Self>,
    ) {
        let Some(active) = self.quick_look.cloud_download.as_ref() else {
            return;
        };
        if active.generation != generation {
            return;
        }
        let path = active.path.clone();
        self.quick_look.cloud_download = None;
        if !self.quick_look.open
            || !self.item_target(true).is_some_and(|(target, _)| target == path)
        {
            return;
        }
        if self.preview.read(cx).previewer.generation != generation {
            return;
        }
        if let Ok(local) = &result {
            self.quick_look.cloud_local = Some((path.clone(), local.clone()));
        }
        self.preview.update(cx, |pane, cx| {
            match result {
                Ok(local) => {
                    pane.start_preview(
                        path,
                        local,
                        pane.pdf_target(),
                        PreviewScope::JustDownloaded,
                        cx,
                    );
                }
                Err(err) => {
                    log::debug!("download for Quick Look failed: {err}");
                    if let Some(item) = pane.preview.as_mut() {
                        item.body = PreviewBody::CloudDownloadFailed;
                    }
                }
            }
            cx.notify();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_the_requested_byte_range() {
        let mut reader = io::Cursor::new([0; 16]);
        read_ranges(&mut reader, 7, &AtomicBool::new(false)).unwrap();
        assert_eq!(reader.position(), 7);
    }

    #[test]
    fn rejects_a_short_read() {
        let mut reader = io::Cursor::new([0; 3]);
        let err = read_ranges(&mut reader, 4, &AtomicBool::new(false)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn does_not_read_after_cancellation() {
        let mut reader = io::Cursor::new([0; 16]);
        let err = read_ranges(&mut reader, 16, &AtomicBool::new(true)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Interrupted);
        assert_eq!(reader.position(), 0);
    }
}
