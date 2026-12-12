//! Read-only archive browsing (#515): a zip, tar or 7z opened in a tab shows its folders as
//! virtual folders. Entries are listed from the archive off the UI thread; a file opens by being
//! extracted to the temp folder, which is also what Windows hands to its program.

use rust_i18n::t;

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use arke_core::archive::{
    ArchiveError, ArchiveKind, ArchiveListing, archive_kind, extract_entry, list, list_path,
};
use arke_core::{Entry, EntryKind, Gen, NavKind};
use gpui::{AppContext, Context, SharedString};

use super::{AppEvent, Explorer, spawn_thread};

/// An explicitly named regular ZIP file, not a folder named with a .zip suffix.
pub(crate) fn is_zip_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(arke_core::archive::is_browsable_zip)
        && path.is_file()
}

/// Most entries one archive listing keeps: browsing a huge archive stops there (a notice says
/// so), rather than holding millions of names.
const MAX_ITEMS: usize = 100_000;

/// A safe leaf name, using the same rules as Arke's full extraction.
fn temp_name(name: &str) -> std::ffi::OsString {
    arke_core::archive::safe_relative_path(name.as_bytes(), &|_| String::new())
        .and_then(|path| path.file_name().map(std::ffi::OsStr::to_os_string))
        .unwrap_or_else(|| "file".into())
}

/// The archive whose contents the list shows, and the folder inside it.
pub(super) struct Archive {
    pub(super) file: PathBuf,
    pub(super) kind: ArchiveKind,
    /// `/`-separated path in the archive; empty at the root.
    pub(super) folder: String,
    /// The whole listing, kept for later folder steps without rereading the archive.
    pub(super) _listing: Arc<ArchiveListing>,
}

/// Where a navigation wants to go inside the open archive.
pub(super) struct ArchiveTarget {
    file: PathBuf,
    kind: ArchiveKind,
    folder: String,
    /// The path the list should show (`C:\a.zip\sub`).
    path: PathBuf,
}

impl Explorer {
    /// Opens `file`'s contents in this tab as a read-only folder. A folder that merely ends in
    /// `.zip` is never taken for an archive: only a file opened here gets this far.
    pub(crate) fn open_archive(&mut self, file: PathBuf, cx: &mut Context<Self>) {
        let Some(kind) = file
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| arke_core::archive::is_browsable_zip(name))
            .and_then(archive_kind)
        else {
            self.open_file(file, cx);
            return;
        };
        // The folder that was open keeps a watcher otherwise, with events for a list this replaces.
        self.dir_service.cancel();
        self.archive = Some(Archive {
            file: file.clone(),
            kind,
            folder: String::new(),
            _listing: Arc::default(),
        });
        self.navigate(file, NavKind::New, cx);
    }

    /// Where `path` goes inside the open archive, if it is the archive or a folder in it.
    pub(super) fn archive_target(&self, path: &Path) -> Option<ArchiveTarget> {
        let archive = self.archive.as_ref()?;
        let inside = path.strip_prefix(&archive.file).ok()?;
        let mut folder = Vec::new();
        for part in inside.components() {
            match part {
                Component::Normal(name) => folder.push(name.to_string_lossy()),
                Component::CurDir => {}
                // `..`, a drive or a root: not a folder inside the archive.
                _ => return None,
            }
        }
        Some(ArchiveTarget {
            file: archive.file.clone(),
            kind: archive.kind,
            folder: folder.join("/"),
            path: path.to_path_buf(),
        })
    }

    /// Starts listing `target` in the background; `generation` keeps older answers out.
    pub(super) fn start_archive_listing(
        &self,
        target: ArchiveTarget,
        generation: Gen,
        cx: &mut Context<Self>,
    ) {
        let fs = Arc::clone(&self.services.fs);
        let shell = Arc::clone(&self.services.shell);
        let tx = self.events_tx.clone();
        let ArchiveTarget {
            file,
            kind,
            folder,
            path,
        } = target;
        spawn_thread("archive-list", move || {
            let decode = |bytes: &[u8]| shell.decode_ansi(bytes);
            let result = if kind.needs_path() {
                // RAR and the compressed tars are read by Windows' libarchive, which opens the
                // file itself; a server path can't be listed that way.
                if arke_core::remote::is_remote(&file) {
                    Err(ArchiveError::NeedsFile {
                        format: kind.label(),
                    })
                } else {
                    list_path(kind, &file, MAX_ITEMS, &decode)
                }
            } else {
                match fs.open(&file) {
                    Ok(reader) => list(kind, reader, MAX_ITEMS, &decode),
                    Err(source) => Err(ArchiveError::Open {
                        path: file.clone(),
                        source,
                    }),
                }
            };
            let _ = tx.send(AppEvent::ArchiveListing {
                generation,
                path,
                file,
                kind,
                folder,
                result,
            });
        });
        let _ = cx;
    }

    /// An archive listing arrived. The pending navigation is committed and the folder's entries
    /// are put in the model, like a real listing.
    pub(super) fn handle_archive_listing(
        &mut self,
        generation: Gen,
        path: PathBuf,
        file: PathBuf,
        kind: ArchiveKind,
        folder: String,
        result: Result<ArchiveListing, ArchiveError>,
        cx: &mut Context<Self>,
    ) {
        let matches = self
            .pending
            .as_ref()
            .is_some_and(|p| p.generation == generation && p.path == path);
        if !matches {
            return;
        }
        let listing = match result {
            Ok(listing) => listing,
            Err(error) => {
                if self
                    .model
                    .as_ref()
                    .is_none_or(|model| !model.path.starts_with(&file))
                {
                    self.archive = None;
                }
                self.list_failed(path, error.to_string(), arke_core::net::FailKind::Other, cx);
                return;
            }
        };
        let Some(pending) = self.pending.take() else {
            return;
        };
        let entries = archive_entries(&listing, &folder);
        self.archive = Some(Archive {
            file,
            kind,
            folder,
            _listing: Arc::new(listing),
        });
        let sorted_by = self.list_sort();
        let stepped = self.commit_navigation(pending, &path, sorted_by);
        cx.emit(super::ExplorerEvent::Navigated {
            path: path.clone(),
            stepped,
            kind: NavKind::New,
        });
        if let Some(model) = self.model.as_mut() {
            model.set_snapshot(Arc::new(entries), sorted_by, true);
        }
        self.hidden_count = 0;
        self.showing_cached = false;
        if let Some(view) = self.view() {
            self.selection.adopt_case(&view);
            self.selection.retain_existing(&view);
        }
        self.after_content_change(cx);
        cx.notify();
    }

    /// Opens an entry of the archive shown: extract it to the temp folder, then let Windows open
    /// it, as a real file would. Read-only: the archive itself is never changed.
    pub(super) fn open_archive_entry(&self, path: PathBuf) {
        let Some(archive) = self.archive.as_ref() else {
            return;
        };
        let Some(inside) = path.strip_prefix(&archive.file).ok().and_then(|p| {
            let parts: Option<Vec<_>> = p
                .components()
                .map(|c| match c {
                    Component::Normal(n) => Some(n.to_string_lossy().into_owned()),
                    Component::CurDir => Some(String::new()),
                    _ => None,
                })
                .collect();
            parts
        }) else {
            return;
        };
        let inside = inside
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("/");
        let name = path
            .file_name()
            .map_or_else(|| "file".into(), |n| n.to_string_lossy().into_owned());
        let file = archive.file.clone();
        let kind = archive.kind;
        let fs = Arc::clone(&self.services.fs);
        let shell = Arc::clone(&self.services.shell);
        let tx = self.events_tx.clone();
        spawn_thread("archive-entry", move || {
            let dir = match tempfile::Builder::new().prefix("ArkeZip-").tempdir() {
                Ok(dir) => dir,
                Err(source) => {
                    let error = ArchiveError::Create {
                        path: std::env::temp_dir(),
                        source,
                    };
                    let _ = tx.send(AppEvent::Notice(Err(error.to_string())));
                    return;
                }
            };
            let dest = dir.path().join(temp_name(&name));
            let decode = |bytes: &[u8]| shell.decode_ansi(bytes);
            let result = match fs.open(&file) {
                Ok(reader) => extract_entry(kind, reader, &inside, &dest, &decode),
                Err(source) => Err(ArchiveError::Open {
                    path: file.clone(),
                    source,
                }),
            };
            match result {
                Ok(true) => {
                    if let Err(error) = arke_core::archive::preserve_zip_zone(&file, &dest) {
                        let _ = tx.send(AppEvent::Notice(Err(error.to_string())));
                        return;
                    }
                    match shell.open(&dest, None) {
                        Err(error) => {
                            let _ = tx.send(AppEvent::OpenFailed { path: dest, error });
                        }
                        Ok(()) => {
                            // The default app may open asynchronously; its file must survive
                            // closing this tab. It remains in the OS temporary directory.
                            let _ = dir.keep();
                        }
                    }
                }
                Ok(false) => {
                    let _ = tx.send(AppEvent::Notice(Err(t!(
                        "archive.entry_missing",
                        name = name
                    )
                    .into_owned())));
                }
                Err(error) => {
                    let _ = tx.send(AppEvent::Notice(Err(error.to_string())));
                }
            }
        });
    }

    /// Says that archive contents are read-only for now.
    pub(super) fn archive_read_only(&mut self, cx: &mut Context<Self>) {
        self.notice.text = Some(t!("archive.read_only").into_owned());
        cx.notify();
    }

    /// The tab's title when an archive is shown: its name, and the folder inside it.
    pub(super) fn archive_title(&self) -> Option<SharedString> {
        let archive = self.archive.as_ref()?;
        let base = archive.file.file_name().map_or_else(
            || archive.file.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        Some(if archive.folder.is_empty() {
            base.into()
        } else {
            format!(
                "{} — {base}",
                archive.folder.rsplit('/').next().unwrap_or_default()
            )
            .into()
        })
    }
}

/// The entries directly in `folder`, from an archive listing: folders implied by a path count
/// too. Names are deduplicated (a file and a folder can share one in a malformed archive).
fn archive_entries(listing: &ArchiveListing, folder: &str) -> Vec<Entry> {
    let prefix = if folder.is_empty() {
        String::new()
    } else {
        format!("{folder}/")
    };
    let mut seen = HashSet::new();
    let mut entries = Vec::new();
    for item in &listing.items {
        let Some(rest) = item.path.strip_prefix(&prefix) else {
            continue;
        };
        let (name, is_dir) = match rest.split_once('/') {
            Some((name, _)) => (name, true),
            None => (rest, item.is_dir),
        };
        if name.is_empty()
            || !item.path.split('/').all(|c| {
                !c.is_empty() && c != "." && c != ".." && !c.contains(':') && !c.contains('\0')
            })
            || !seen.insert(name.to_owned())
        {
            continue;
        }
        entries.push(Entry::new(
            name,
            if is_dir {
                EntryKind::Dir
            } else {
                EntryKind::File
            },
            if is_dir { 0 } else { item.size },
            None,
            0,
        ));
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_zip_path_is_a_file_not_a_shell_folder() {
        let root = tempfile::tempdir().unwrap();
        let archive = root.path().join("資料 その一.ZIP");
        let directory = root.path().join("folder.zip");
        std::fs::write(&archive, b"extension dispatch does not parse content").unwrap();
        std::fs::create_dir(&directory).unwrap();
        assert!(is_zip_file(&archive));
        assert!(!is_zip_file(&directory));
        assert!(!is_zip_file(&archive.join("entry.txt")));
    }

    #[test]
    fn entries_are_the_folders_direct_children() {
        let listing = ArchiveListing {
            items: vec![
                arke_core::archive::ArchiveItem {
                    path: "dir".into(),
                    size: 0,
                    is_dir: true,
                },
                arke_core::archive::ArchiveItem {
                    path: "dir/a.txt".into(),
                    size: 3,
                    is_dir: false,
                },
                arke_core::archive::ArchiveItem {
                    path: "top.txt".into(),
                    size: 1,
                    is_dir: false,
                },
            ],
            ..ArchiveListing::default()
        };
        let entries = archive_entries(&listing, "");
        let names: Vec<&str> = entries.iter().map(|e| &*e.name).collect();
        assert_eq!(names, ["dir", "top.txt"]);
        assert!(entries[0].is_dir_like());
        assert_eq!(entries[1].size, 1);
        let entries = archive_entries(&listing, "dir");
        assert_eq!(entries.len(), 1);
        assert_eq!(&*entries[0].name, "a.txt");
    }

    #[test]
    fn temp_names_are_safe() {
        assert_eq!(temp_name("name:b?.txt"), "name_b_.txt");
        assert_eq!(temp_name("folder."), "folder");
        assert_eq!(temp_name(""), "file");
    }
}

/// Destination and completion behavior for the Explorer-style ZIP dialog.
pub(super) struct ExtractDialog {
    archive: PathBuf,
    destination: gpui::Entity<crate::text_input::TextInput>,
    focus: gpui::FocusHandle,
    show: bool,
    browsing: bool,
    invalid: bool,
    _input: gpui::Subscription,
}

impl Explorer {
    pub(super) fn render_zip_extract_button(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        use gpui::IntoElement as _;
        let archive = self.archive.as_ref()?;
        (archive.kind == ArchiveKind::Zip).then(|| {
            crate::components::Button::new("zip-extract-all", t!("zip_extract.title").into_owned())
                .on_click(cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
                    this.show_zip_extract_dialog(window, cx);
                }))
                .into_any_element()
        })
    }

    fn show_zip_extract_dialog(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        use crate::text_input::{InputEvent, TextInput};
        use gpui::Focusable as _;
        let Some(file) = self.archive.as_ref().map(|archive| archive.file.clone()) else {
            return;
        };
        let Some((parent, name)) = file.parent().zip(file.file_name()) else {
            return;
        };
        let initial = parent.join(arke_core::archive::folder_name_for(&name.to_string_lossy()));
        let destination = cx.new(|cx| {
            let mut input = TextInput::new("", cx);
            input.set_text(initial.to_string_lossy().into_owned(), cx);
            input
        });
        let input = cx.subscribe_in(
            &destination,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Confirm => this.confirm_zip_extract(window, cx),
                InputEvent::Cancel => this.dismiss_zip_extract(window, cx),
                InputEvent::Changed => {
                    if let Some(dialog) = this.zip_extract.as_mut() {
                        dialog.invalid = false;
                        cx.notify();
                    }
                }
            },
        );
        window.focus(&destination.focus_handle(cx), cx);
        self.zip_extract = Some(ExtractDialog {
            archive: file,
            destination,
            focus: cx.focus_handle(),
            show: true,
            browsing: false,
            invalid: false,
            _input: input,
        });
        cx.notify();
    }

    fn dismiss_zip_extract(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        self.zip_extract = None;
        window.focus(&self.list_focus, cx);
        cx.notify();
    }

    fn confirm_zip_extract(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.zip_extract.as_mut() else {
            return;
        };
        if dialog.browsing {
            return;
        }
        let dest = PathBuf::from(dialog.destination.read(cx).text().trim());
        if !dest.is_absolute() {
            dialog.invalid = true;
            cx.notify();
            return;
        }
        let (archive, show) = (dialog.archive.clone(), dialog.show);
        self.dismiss_zip_extract(window, cx);
        self.extract_zip_to(archive, dest, show, cx);
    }

    fn browse_zip_destination(&mut self, window: &gpui::Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.zip_extract.as_mut() else {
            return;
        };
        if dialog.browsing {
            return;
        }
        dialog.browsing = true;
        let request = crate::shell::PickRequest {
            directories: true,
            title: t!("zip_extract.destination").into_owned(),
            filter_name: String::new(),
            patterns: String::new(),
            folder: dialog.archive.parent().map(Path::to_path_buf),
        };
        let owner = Self::owner_from(window);
        let shell = Arc::clone(&self.services.shell);
        let destination = dialog.destination.clone();
        let (tx, rx) = flume::bounded(1);
        spawn_thread("zip-destination", move || {
            let _ = tx.send(shell.pick_file(&request, owner));
        });
        cx.spawn(async move |this, cx| {
            let result = rx.recv_async().await;
            let _ = this.update(cx, |this, cx| {
                let Some(dialog) = this.zip_extract.as_mut() else {
                    return;
                };
                if dialog.destination != destination {
                    return;
                }
                dialog.browsing = false;
                match result {
                    Ok(Ok(Some(path))) => dialog.destination.update(cx, |input, cx| {
                        input.set_text(path.to_string_lossy().into_owned(), cx);
                    }),
                    Ok(Err(error)) => {
                        log::warn!("ZIP destination picker: {error}");
                        dialog.invalid = true;
                    }
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_zip_extract_dialog(
        &self,
        window: &gpui::Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        use crate::components::{Button, Checkbox, Dialog, DialogButtons, error_line};
        use crate::net_dialog::{field, label};
        use crate::theme;
        use gpui::{IntoElement as _, div, prelude::*};
        let dialog = self.zip_extract.as_ref()?;
        let weak = cx.entity().downgrade();
        Some(
            Dialog::new("zip-extract", t!("zip_extract.title").into_owned())
                .focus_scope(&dialog.focus)
                .on_dismiss(cx.listener(|this, _: &gpui::MouseDownEvent, window, cx| {
                    this.dismiss_zip_extract(window, cx);
                }))
                .child(label(t!("zip_extract.destination").into_owned()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme::s_8())
                        .child(div().flex_1().min_w_0().child(field(
                            &dialog.destination,
                            window,
                            cx,
                        )))
                        .child(
                            Button::new("zip-browse", t!("zip_extract.browse").into_owned())
                                .on_click(cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
                                    this.browse_zip_destination(window, cx);
                                })),
                        ),
                )
                .child(
                    Checkbox::new(
                        "zip-show-after",
                        t!("zip_extract.show_after").into_owned(),
                        dialog.show,
                    )
                    .key_stop()
                    .on_toggle(move |value, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            if let Some(dialog) = this.zip_extract.as_mut() {
                                dialog.show = value;
                                cx.notify();
                            }
                        });
                    }),
                )
                .when(dialog.invalid, |d| {
                    d.child(error_line(
                        t!("zip_extract.invalid_destination").into_owned(),
                    ))
                })
                .buttons(DialogButtons::new(
                    Button::new("zip-cancel", t!("confirm.cancel").into_owned()).on_click(
                        cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
                            this.dismiss_zip_extract(window, cx);
                        }),
                    ),
                    Button::new("zip-confirm", t!("zip_extract.confirm").into_owned()).on_click(
                        cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
                            this.confirm_zip_extract(window, cx);
                        }),
                    ),
                ))
                .into_any_element(),
        )
    }
}
