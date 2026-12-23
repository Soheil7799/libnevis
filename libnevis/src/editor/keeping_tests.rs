//! Text that must not get lost: an edit in the middle of a composition and its undo, a save
//! while composing, a file another program wrote before a rename, a file from Windows, a
//! dropped file whose note was left, and the links of a note's first save.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use gpui::{AsyncApp, EntityInputHandler, WindowHandle};

use super::pointer_tests::{with_editor, with_editor_at};
use super::{Editor, Undo};
use crate::file::{self, Disk};

/// A new empty folder for the test `name`.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("libnevis-{name}-{}", std::process::id()));
    fs::remove_dir_all(&dir).ok();
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn on<T>(window: WindowHandle<Editor>, cx: &mut AsyncApp, f: impl FnOnce(&mut Editor, &mut gpui::Window, &mut gpui::Context<Editor>) -> T) -> T {
    window.update(cx, f).unwrap()
}

#[test]
fn an_edit_in_the_middle_of_a_composition_undoes_step_by_step() {
    with_editor("hello world".to_owned(), async move |window, cx| {
        on(window, cx, |e, window, cx| {
            e.place(5, false);
            e.replace_and_mark_text_in_range(None, "سل", None, window, cx);
            // Pasted while it is composed.
            e.edit(e.sel.clone(), "pasted", false, window, cx);
            e.replace_text_in_range(None, "z", window, cx);
            assert_eq!(e.text(), "helloسلpastedz world");
            for before in ["helloسلpasted world", "helloسل world", "hello world"] {
                e.undo(&Undo, window, cx);
                assert_eq!(e.text(), before);
            }
        });
    });
}

#[test]
fn a_save_while_composing_stays_unsaved_until_the_text_is_settled() {
    let dir = folder("composing");
    let path = dir.join("a.md");
    fs::write(&path, "ab").unwrap();
    with_editor_at(path.clone(), "ab".to_owned(), async move |window, cx| {
        on(window, cx, |e, window, cx| {
            e.disk = file::stamp(&path);
            e.place(2, false);
            e.replace_and_mark_text_in_range(None, "ni", None, window, cx);
            assert!(e.save_now(window, cx));
            // Cancelled: the file has text the note no longer has.
            e.replace_and_mark_text_in_range(None, "", None, window, cx);
            e.unmark_text(window, cx);
            assert_eq!((e.text().as_str(), fs::read_to_string(&path).unwrap().as_str()), ("ab", "abni"));
            assert!(e.is_modified());
            assert!(e.save_now(window, cx) && !e.is_modified());
            assert_eq!(fs::read_to_string(&path).unwrap(), "ab");
        });
        fs::remove_dir_all(&dir).unwrap();
    });
}

#[test]
fn a_rename_keeps_what_another_program_wrote_in_mind() {
    let dir = folder("renamed");
    let (old, new) = (dir.join("a.md"), dir.join("b.md"));
    fs::write(&old, "mine").unwrap();
    with_editor_at(old.clone(), "mine".to_owned(), async move |window, cx| {
        on(window, cx, |e, window, cx| {
            e.disk = file::stamp(&old);
            fs::rename(&old, &new).unwrap();
            e.moved_to(new.clone(), window, cx);
            assert_eq!(file::compare(e.disk, file::stamp(&new)), Disk::Same, "a rename alone changes nothing");
            fs::write(&new, "theirs, longer").unwrap();
            fs::rename(&new, &old).unwrap();
            e.moved_to(old.clone(), window, cx);
            assert_eq!(file::compare(e.disk, file::stamp(&old)), Disk::Changed);
        });
        fs::remove_dir_all(&dir).unwrap();
    });
}

#[test]
fn a_file_from_windows_keeps_its_line_breaks() {
    let dir = folder("crlf");
    let path = dir.join("a.txt");
    fs::write(&path, "one\r\ntwo\r\n").unwrap();
    with_editor_at(path.clone(), "one\r\ntwo\r\n".to_owned(), async move |window, cx| {
        on(window, cx, |e, window, cx| {
            e.disk = file::stamp(&path);
            assert_eq!((e.text().as_str(), e.is_modified()), ("one\ntwo\n", false));
            e.place(3, false);
            e.replace_text_in_range(None, "X", window, cx);
            assert!(e.save_now(window, cx));
            assert_eq!(fs::read_to_string(&path).unwrap(), "oneX\r\ntwo\r\n");
            // Opened again, and saved as another file: still as it was.
            e.open(path.clone(), None, window, cx);
            assert_eq!(e.text(), "oneX\ntwo\n");
            e.save_as_to(dir.join("b.txt"), window, cx);
            assert_eq!(fs::read_to_string(dir.join("b.txt")).unwrap(), "oneX\r\ntwo\r\n");
            // One with "\n" gets none.
            fs::write(dir.join("c.txt"), "one\ntwo").unwrap();
            e.open(dir.join("c.txt"), None, window, cx);
            assert!(e.save_now(window, cx));
            assert_eq!(fs::read_to_string(dir.join("c.txt")).unwrap(), "one\ntwo");
        });
        fs::remove_dir_all(&dir).unwrap();
    });
}

#[test]
fn a_dropped_file_is_not_linked_in_another_note() {
    let dir = folder("dropped");
    let (a, b) = (dir.join("a/a.md"), dir.join("b/b.md"));
    for note in [&a, &b] {
        fs::create_dir_all(note.parent().unwrap()).unwrap();
        fs::write(note, "text").unwrap();
    }
    fs::write(dir.join("big.pdf"), "pdf").unwrap();
    with_editor_at(a.clone(), "text".to_owned(), async move |window, cx| {
        on(window, cx, |e, window, cx| {
            e.drop_files(&gpui::ExternalPaths([dir.join("big.pdf")].into_iter().collect()), window, cx);
            e.open(b, None, window, cx);
        });
        for _ in 0..100 {
            cx.background_executor().timer(Duration::from_millis(20)).await;
            if on(window, cx, |e, _, _| e.asking) {
                break;
            }
        }
        on(window, cx, |e, _, _| assert!(e.asking && e.text() == "text", "told, not linked: {}", e.text()));
        assert!(dir.join("a/attachments/big.pdf").exists());
        fs::remove_dir_all(&dir).unwrap();
    });
}

#[test]
fn a_first_save_writes_its_links_though_a_file_is_missing() {
    nevis_core::positions::set_state_name(Box::leak(format!("libnevis-test-{}", std::process::id()).into_boxed_str()));
    let aside = nevis_core::attachments::aside();
    fs::create_dir_all(&aside).unwrap();
    fs::write(aside.join("twice.png"), "picture").unwrap();
    let dir = folder("first-save");
    let at = aside.display().to_string();
    let text = format!("![]({at}/twice.png)\n![]({at}/gone.png)\n![]({at}/twice.png)\n");
    with_editor(text, async move |window, cx| {
        on(window, cx, |e, window, cx| {
            e.save_as_to(dir.join("note.md"), window, cx);
            let saved = format!("![](attachments/twice.png)\n![]({at}/gone.png)\n![](attachments/twice.png)\n");
            assert_eq!(fs::read_to_string(dir.join("note.md")).unwrap(), saved);
            assert!(e.asking && !e.is_modified(), "the missing one is told, after the save");
        });
        assert_eq!(fs::read_to_string(dir.join("attachments/twice.png")).unwrap(), "picture");
        fs::remove_dir_all(&dir).unwrap();
        fs::remove_dir(&aside).ok();
        fs::remove_dir(aside.parent().unwrap()).ok();
    });
}
