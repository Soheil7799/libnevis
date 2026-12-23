//! Attachments in a Markdown note, as GTK nevis's: an image pasted with no text (a screenshot)
//! is saved in `attachments/` beside the note and linked on a line of its own. New here: a file
//! dropped on the note is copied there and linked (a picture shown, any other file by name);
//! one already in the note's vault is linked where it is.
//! A note with no file keeps them aside (`nevis_core::attachments::aside`) until its first
//! save moves them beside it and its links follow.

use std::path::{Path, PathBuf};

use gpui::{AppContext, ClipboardEntry, ClipboardItem, Context, ExternalPaths, Window};
use nevis_core::attachments;

use super::Editor;

/// Where `old` and `new` differ: the first byte that changed, and where the change ends in
/// each (character boundaries of both).
fn changed(old: &str, new: &str) -> (usize, usize, usize) {
    let mut start = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count();
    while !old.is_char_boundary(start) || !new.is_char_boundary(start) {
        start -= 1;
    }
    let (old_rest, new_rest) = (&old[start..], &new[start..]);
    let mut same = old_rest.bytes().rev().zip(new_rest.bytes().rev()).take_while(|(a, b)| a == b).count();
    while !old_rest.is_char_boundary(old_rest.len() - same) || !new_rest.is_char_boundary(new_rest.len() - same) {
        same -= 1;
    }
    (start, old.len() - same, new.len() - same)
}

/// `text` with the files kept in `aside` that it links moved into `folder` and its links
/// following them, and the first failure to move one. Only regular files directly in
/// `aside` move (`settle_with` gives plain names only), each under a free name: a file of the
/// same name in `folder` stays, and one made there meanwhile makes the move fail rather than
/// be replaced.
/// With a `vault` prefix the links are written from the vault's root (`Vault::attachments`)
/// and the files named `wiki_safe`. A linked file no longer aside is a failure too.
/// `only`: just those files (the ones whose move failed before), so a later save never takes
/// a file another note keeps aside. Also the names not moved.
fn settle_into(
    text: &str,
    aside: &Path,
    aside_text: &str,
    folder: &Path,
    vault: Option<&str>,
    only: Option<&[String]>,
) -> (String, Option<String>, Vec<String>) {
    let mut failed = None;
    let mut unmoved = Vec::new();
    // Moved once, however many links name it.
    let mut placed_as = std::collections::HashMap::<String, String>::new();
    let mut place = |name: &str| {
        if let Some(placed) = placed_as.get(name) {
            return Some(String::clone(placed));
        }
        if only.is_some_and(|only| !only.iter().any(|n| n == name)) {
            return None;
        }
        let from = aside.join(name);
        if !std::fs::symlink_metadata(&from).is_ok_and(|meta| meta.is_file()) {
            failed.get_or_insert(format!("{name} is no longer in {}", aside.display()));
            return None;
        }
        let own = if vault.is_some() { attachments::wiki_safe_name(name) } else { name.to_owned() };
        let moved = std::fs::create_dir_all(folder).and_then(|()| {
            let placed = attachments::free(&own, |n| folder.join(n).symlink_metadata().is_ok());
            crate::file::move_io(&from, &folder.join(&placed)).map(|()| placed)
        });
        match moved {
            Ok(placed) => {
                placed_as.insert(name.to_owned(), placed.clone());
                Some(placed)
            }
            Err(err) => {
                failed.get_or_insert(format!("{err} ({})", from.display()));
                unmoved.push(name.to_owned());
                None
            }
        }
    };
    let settled = match vault {
        Some(prefix) => attachments::settle_in_vault(text, aside_text, prefix, &mut place),
        None => attachments::settle_with(text, aside_text, &mut place),
    };
    (settled, failed, unmoved)
}

/// Where a note keeps its attachments, and how it links to one there.
enum Place {
    /// In `attachments/` beside the note, linked from it.
    Beside(PathBuf),
    /// Aside, while the note has no file: linked by its absolute path until the first save.
    Aside(PathBuf),
    /// In the host's folder for the note's vault, linked from the vault's root
    /// (`Vault::attachments`).
    Vault(crate::vault::Attachments),
}

impl Place {
    fn folder(&self) -> &Path {
        match self {
            Place::Beside(folder) | Place::Aside(folder) => folder,
            Place::Vault(place) => &place.folder,
        }
    }

    /// The note's link to the file `name` here: a picture for an image, else a link.
    fn link(&self, name: &str) -> String {
        match self {
            Place::Beside(_) => attachments::file_link(&format!("attachments/{name}")),
            Place::Aside(folder) => attachments::file_link(&folder.join(name).to_string_lossy()),
            Place::Vault(place) => attachments::vault_link(&format!("{}{name}", place.prefix)),
        }
    }

    /// The note's link to the pasted image `name` here, shown whatever its kind.
    fn picture_link(&self, name: &str) -> String {
        match self {
            Place::Beside(_) => attachments::link(&format!("attachments/{name}")),
            Place::Aside(folder) => attachments::link(&folder.join(name).to_string_lossy()),
            Place::Vault(place) => format!("![[{}{name}]]", place.prefix),
        }
    }
}

impl Editor {
    /// Where the note keeps attachments: aside while it has no file (until the first save
    /// moves them), else the host's folder for its vault if it names one, else beside it.
    fn attachment_place(&self) -> Place {
        let Some(note) = self.note_path() else { return Place::Aside(attachments::aside()) };
        // A folder a `[[link]]` can't name would break every link into it: beside the note.
        match self.vault.as_ref().and_then(|vault| vault.attachments(note)).filter(|place| attachments::wiki_safe(&place.prefix)) {
            Some(place) => Place::Vault(place),
            None => Place::Beside(self.folder().join("attachments")),
        }
    }

    /// `links` at the caret (over the selection), each on a line of its own, as one undo step.
    fn insert_on_own_lines(&mut self, links: &[String], window: &mut Window, cx: &mut Context<Self>) {
        let (start, end) = (self.sel.start, self.sel.end);
        let (line_start, _) = self.line_bounds(start);
        let (_, line_end) = self.line_bounds(end);
        let before = if start == line_start { "" } else { "\n" };
        let after = if end == line_end { "" } else { "\n" };
        self.change(start..end, &format!("{before}{}{after}", links.join("\n")), false, window, cx);
    }

    /// Ctrl+V of an image with no text in a Markdown note: saved and linked. Whether it was one.
    pub(super) fn paste_attachment(&mut self, item: &ClipboardItem, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.markdown || item.text().is_some() {
            return false;
        }
        let Some(image) = item.entries().iter().find_map(|e| match e {
            ClipboardEntry::Image(image) => Some(image),
            _ => None,
        }) else {
            return false;
        };
        let place = self.attachment_place();
        let folder = place.folder();
        // Never written through a name already there, a dangling link included: a new file.
        let taken = |name: &str| folder.join(name).symlink_metadata().is_ok();
        let saved = std::fs::create_dir_all(folder).and_then(|()| loop {
            let png = attachments::name(crate::clock::local(0), taken);
            let name = match image.format.extension() {
                "png" => png,
                extension => attachments::free(&format!("{}.{extension}", png.trim_end_matches(".png")), taken),
            };
            let path = folder.join(&name);
            match std::fs::File::options().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    break std::io::Write::write_all(&mut file, &image.bytes).map(|()| name).inspect_err(|_| {
                        std::fs::remove_file(&path).ok();
                    });
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => break Err(err),
            }
        });
        match saved {
            Ok(name) => {
                let link = place.picture_link(&name);
                self.insert_on_own_lines(&[link], window, cx);
            }
            Err(err) => self.alert("Couldn't save the pasted image", &format!("{err} ({})", folder.display()), window, cx),
        }
        true
    }

    /// Files dropped on a Markdown note, linked at the caret: one already in the note's vault
    /// where it is (as Obsidian), any other copied into its attachments.
    /// shortcut: at the caret, not where they were dropped (GPUI's drop gives no position here).
    pub(super) fn drop_files(&mut self, dropped: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        if !self.markdown {
            return;
        }
        let place = self.attachment_place();
        // A note with no file yet has no place to link from: its drops are copied aside. Links
        // into the vault are written from the note's folder, or from the vault's root when the
        // host places attachments (then a name a `[[link]]` can't hold links from the note).
        // Files in a folder Obsidian hides (".trash", ".obsidian") are copied, not linked.
        let vault = (!self.path.as_os_str().is_empty())
            .then(|| self.vault_root())
            .flatten()
            .and_then(|root| root.canonicalize().ok());
        let note_folder = self.folder().canonicalize().ok();
        let mut links = Vec::new();
        let mut copies = Vec::new();
        for file in dropped.paths().iter().filter(|path| path.is_file()) {
            if let (Some(vault), Some(note_folder), Ok(file)) = (&vault, &note_folder, file.canonicalize())
                && let Ok(inside) = file.strip_prefix(vault)
                && !(matches!(place, Place::Vault(_))
                    && inside.components().any(|part| part.as_os_str().to_string_lossy().starts_with('.')))
            {
                let from_root = attachments::relative(vault, &file);
                links.push(if matches!(place, Place::Vault(_)) && attachments::wiki_safe(&from_root) {
                    attachments::vault_link(&from_root)
                } else {
                    attachments::file_link(&attachments::relative(note_folder, &file))
                });
                continue;
            }
            copies.push(file.clone());
        }
        let wiki = matches!(place, Place::Vault(_));
        // Copied off the UI thread (a large file takes a while), linked once copied.
        let target = place.folder().to_path_buf();
        let copying = cx.background_spawn(async move {
            let mut copied = Vec::new();
            for file in copies {
                let own = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                let named = if wiki { attachments::wiki_safe_name(&own) } else { own };
                match attachments::copy_in_named(&file, &target, &named) {
                    Ok(name) => copied.push(name),
                    Err(err) => return (copied, Some(format!("{err} ({})", file.display()))),
                }
            }
            (copied, None)
        });
        let opened = self.opened;
        cx.spawn_in(window, async move |this, cx| {
            let (copied, failed) = copying.await;
            let done = this.update_in(cx, |editor, window, cx| {
                if editor.opened != opened {
                    if !copied.is_empty() {
                        let detail = format!("Another note was opened meanwhile. They are in {}: {}", place.folder().display(), copied.join(", "));
                        editor.alert("The dropped files aren't linked", &detail, window, cx);
                    }
                    return;
                }
                // The note got its file meanwhile: its next save moves these beside it too.
                if matches!(place, Place::Aside(_)) && !editor.path.as_os_str().is_empty() {
                    editor.unsettled.extend(copied.iter().cloned());
                }
                links.extend(copied.iter().map(|name| place.link(name)));
                if !links.is_empty() {
                    window.focus(&editor.focus, cx);
                    editor.insert_on_own_lines(&links, window, cx);
                }
                if let Some(detail) = &failed {
                    editor.alert("Couldn't attach the file", detail, window, cx);
                }
            });
            if done.is_err() {
                eprintln!("libnevis: the note closed before its dropped files were linked: {copied:?} {failed:?}");
            }
        })
        .detach();
    }

    /// The note was saved for the first time (it is at `self.path` now): the attachments kept
    /// aside move where it keeps attachments (beside it, into `attachments/`, or the vault's
    /// folder), and its links to them follow, never left absolute when the move works.
    /// `retry`: a later save, moving only the files whose move failed before (`unsettled`).
    /// What went wrong with the first file that didn't move, for the caller to tell (at the
    /// first save only: a lasting failure isn't shown at every one).
    pub(super) fn settle_attachments(&mut self, retry: bool, window: &mut Window, cx: &mut Context<Self>) -> Option<String> {
        let aside = attachments::aside();
        let aside_text = aside.to_str()?;
        let (folder, vault) = match self.attachment_place() {
            Place::Vault(place) => (place.folder, Some(place.prefix)),
            _ => (self.folder().join("attachments"), None),
        };
        let only = retry.then(|| std::mem::take(&mut self.unsettled));
        let (settled, failed, unmoved) =
            settle_into(&self.rope.to_string(), &aside, aside_text, &folder, vault.as_deref(), only.as_deref());
        self.unsettled = unmoved;
        self.replace_changed(&settled, window, cx);
        failed
    }

    /// The whole text becomes `new`, as one undo step changing only what differs; the caret
    /// stays where it was in the text around the change.
    pub fn replace_changed(&mut self, new: &str, window: &mut Window, cx: &mut Context<Self>) {
        let old = self.rope.to_string();
        let (start, old_end, new_end) = changed(&old, new);
        if start == old_end && start == new_end {
            return;
        }
        let sel = self.sel.clone();
        self.change(start..old_end, &new[start..new_end], false, window, cx);
        let shift = |at: usize| {
            if at <= start {
                at
            } else if at >= old_end {
                at - old_end + new_end
            } else {
                new_end
            }
        };
        self.sel = shift(sel.start)..shift(sel.end);
        // Redo puts the shifted selection back too.
        self.history.set_after(self.selection());
    }
}

#[cfg(test)]
mod tests {
    use super::{changed, settle_into};
    use std::fs;

    #[test]
    fn settling_keeps_files_already_there_and_moves_nothing_outside_aside() {
        let root = std::env::temp_dir().join(format!("nevis-settle-test-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        let (aside, folder) = (root.join("state/attachments"), root.join("notes/attachments"));
        fs::create_dir_all(&aside).unwrap();
        fs::create_dir_all(&folder).unwrap();
        fs::write(aside.join("a.png"), "new").unwrap();
        fs::write(folder.join("a.png"), "already there").unwrap();
        fs::write(root.join("secret.md"), "not an attachment").unwrap();
        let a = aside.to_str().unwrap();
        let text = format!("![]({a}/a.png) ![]({a}/../../secret.md) ![]({a}/missing.png)");
        let (settled, failed, unmoved) = settle_into(&text, &aside, a, &folder, None, None);
        assert!(unmoved.is_empty());
        assert_eq!(settled, format!("![](attachments/a%202.png) ![]({a}/../../secret.md) ![]({a}/missing.png)"));
        // A linked file gone from aside keeps its link, and is told.
        assert!(failed.is_some_and(|failed| failed.starts_with("missing.png is no longer in ")));
        assert_eq!(fs::read_to_string(folder.join("a.png")).unwrap(), "already there");
        assert_eq!(fs::read_to_string(folder.join("a 2.png")).unwrap(), "new");
        assert!(root.join("secret.md").exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_note_saved_into_a_vault_links_its_kept_aside_files_from_the_root() {
        let root = std::env::temp_dir().join(format!("nevis-settle-vault-test-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        let (aside, folder) = (root.join("state/attachments"), root.join("vault/Attachments"));
        fs::create_dir_all(&aside).unwrap();
        fs::write(aside.join("Pasted image.png"), "new").unwrap();
        let a = aside.to_str().unwrap();
        let text = format!("x\n![]({a}/Pasted%20image.png)\n");
        let (settled, failed, _) = settle_into(&text, &aside, a, &folder, Some("Attachments/"), None);
        assert_eq!((settled.as_str(), failed), ("x\n![[Attachments/Pasted image.png]]\n", None));
        assert_eq!(fs::read_to_string(folder.join("Pasted image.png")).unwrap(), "new");
        // A later save retries only its own failed moves: another note's file stays aside.
        fs::write(aside.join("theirs.png"), "another note's").unwrap();
        let text = format!("![]({a}/theirs.png)");
        let only = ["mine.png".to_owned()];
        let (settled, failed, _) = settle_into(&text, &aside, a, &folder, Some("Attachments/"), Some(&only));
        assert_eq!((settled, failed), (text, None));
        assert!(aside.join("theirs.png").exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn only_what_differs_is_replaced_on_character_boundaries() {
        let (old, new) = ("a [[Plan]] b", "a [[Trip]] b");
        assert_eq!(changed(old, new), (4, 8, 8));
        assert_eq!(changed("x", "x"), (1, 1, 1));
        // "س" and "ش" share their first byte: the change starts at the character.
        assert_eq!(changed("[[سفر]]", "[[شفر]]"), (2, 4, 4));
        assert_eq!(changed("ab", "aXb"), (1, 1, 2));
    }
}
