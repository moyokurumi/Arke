//! Browsing an archive as a virtual folder (#515).

use std::io::{Cursor, Write};
use std::sync::Arc;

use super::*;
use arke_core::NavKind;

fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for (name, bytes) in entries {
        if name.ends_with('/') {
            zip.add_directory(*name, options).unwrap();
        } else {
            zip.start_file(*name, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
    }
    zip.finish().unwrap().into_inner()
}

fn names(view: &Entity<Explorer>, cx: &mut VisualTestContext) -> Vec<String> {
    view.update(cx, |v, _| {
        v.view()
            .map_or_default(|entries| entries.iter().map(|e| e.name.to_string()).collect())
    })
}

/// A zip opens in the tab as folders and files; entering a folder and going up works like a real
/// folder, and up from its root leaves the archive.
#[gpui::test]
fn a_zip_opens_as_virtual_folders(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    let shell = Arc::new(FakeShell::default());
    fs.insert_dir(r"C:\z", vec![file("a.zip", 100), file("plain.txt", 1)]);
    fs.set_content(
        r"C:\z\a.zip",
        zip_bytes(&[("dir/", b""), ("dir/one.txt", b"one"), ("top.txt", b"top")]),
    );
    let (view, cx) = setup(cx, fs, Arc::clone(&shell), r"C:\z");
    wait_until(cx, &view, "load", loaded(r"C:\z"));

    // Enter on the zip opens its contents, as a folder would.
    cx.simulate_keystrokes("home enter");
    wait_until(cx, &view, "archive", loaded(r"C:\z\a.zip"));
    assert_eq!(names(&view, cx), ["dir", "top.txt"]);
    assert_eq!(
        view.update(cx, |v, _| v.tab_title().to_string()),
        "a.zip",
        "the tab says it is the archive"
    );

    view.update(cx, |v, cx| {
        v.navigate(PathBuf::from(r"C:\z\a.zip\dir"), NavKind::New, cx);
    });
    wait_until(cx, &view, "folder", loaded(r"C:\z\a.zip\dir"));
    assert_eq!(names(&view, cx), ["one.txt"]);
    assert_eq!(
        view.update(cx, |v, _| v.tab_title().to_string()),
        "dir — a.zip"
    );

    // Enter on a file extracts that entry to the temp folder and hands it to its program.
    cx.simulate_keystrokes("home enter");
    wait_until_app(cx, &view, "entry extracted", |_, _| {
        !shell.opened.lock().is_empty()
    });
    let opened = shell.opened.lock().pop().expect("opened");
    assert!(
        opened.starts_with(std::env::temp_dir()),
        "opened from the temp folder: {}",
        opened.display()
    );
    assert_eq!(std::fs::read(&opened).unwrap(), b"one");
    let entries: Vec<_> = std::fs::read_dir(opened.parent().unwrap())
        .unwrap()
        .collect();
    assert_eq!(entries.len(), 1, "a sibling was not extracted");
    let _ = std::fs::remove_file(&opened);
    let _ = std::fs::remove_dir(opened.parent().unwrap());

    cx.simulate_keystrokes("alt-up");
    wait_until(cx, &view, "root", loaded(r"C:\z\a.zip"));
    assert_eq!(view.update(cx, |v, _| v.tab_title().to_string()), "a.zip");
    cx.simulate_keystrokes("alt-up");
    wait_until(cx, &view, "left the archive", loaded(r"C:\z"));
    assert_eq!(
        view.update(cx, |v, _| v.tab_title().to_string()),
        "z",
        "back to the real folder"
    );
    assert_eq!(names(&view, cx), ["a.zip", "plain.txt"]);
}

#[gpui::test]
fn zip_completion_shows_the_destination_in_arke_only_when_requested(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().unwrap();
    let zip = temp.path().join("sample.zip");
    let hidden = temp.path().join("Do not show");
    let shown = temp.path().join("Show in Arke");
    std::fs::write(&zip, zip_bytes(&[("report.txt", b"hello")])).unwrap();

    let fs = FakeFs::new();
    let shell = Arc::new(FakeShell::default());
    fs.insert_dir(r"C:\z", vec![]);
    fs.insert_dir(shown.to_string_lossy().as_ref(), vec![file("report.txt", 5)]);
    let (view, cx) = setup(cx, fs, Arc::clone(&shell), r"C:\z");
    wait_until(cx, &view, "initial folder", loaded(r"C:\z"));

    view.update(cx, |v, cx| {
        v.extract_zip_to(zip.clone(), hidden.clone(), false, cx);
    });
    wait_until(cx, &view, "unchecked extraction complete", |v| v.archives.jobs.is_empty());
    assert_eq!(std::fs::read(hidden.join("report.txt")).unwrap(), b"hello");
    assert!(view.update(cx, |v, _| v.current_path() == Some(Path::new(r"C:\z"))));

    view.update(cx, |v, cx| {
        v.extract_zip_to(zip, shown.clone(), true, cx);
    });
    wait_until(cx, &view, "destination opened in Arke", loaded(shown.to_string_lossy().as_ref()));
    assert_eq!(std::fs::read(shown.join("report.txt")).unwrap(), b"hello");
    assert_eq!(names(&view, cx), ["report.txt"]);
    assert!(shell.opened.lock().is_empty(), "no external Explorer launch");
}
