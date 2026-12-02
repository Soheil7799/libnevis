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
/// With a `vault` prefix the links are written from the vault's root (`Vault::attachments`).
fn settle_into(text: &str, aside: &Path, aside_text: &str, folder: &Path, vault: Option<&str>) -> (String, Option<String>) {
    let mut failed = None;
    let settled = attachments::settle_with(text, aside_text, vault, |name| {
        let from = aside.join(name);
        if !std::fs::symlink_metadata(&from).is_ok_and(|meta| meta.is_file()) {
            return None;
        }
        let moved = std::fs::create_dir_all(folder).and_then(|()| {
            let placed = attachments::free(name, |n| folder.join(n).symlink_metadata().is_ok());
            crate::file::move_io(&from, &folder.join(&placed)).map(|()| placed)
        });
        match moved {
            Ok(placed) => Some(placed),
            Err(err) => {
                failed.get_or_insert(format!("{err} ({})", from.display()));
                None
            }
        }
    });
    (settled, failed)
}

/// Where a note keeps its attachments, and how it links to one there.
enum Place {
    /// In `attachments/` beside the note, linked from it.
    Beside(PathBuf),
    /// Aside, while the note has no file: linked by its absolute path until the first save.
    Aside(PathBuf),
    /// In the host's folder for the note's vault, linked from the vault's root with this
    /// prefix (`Vault::attachments`).
    Vault(PathBuf, String),
}

impl Place {
    fn folder(&self) -> &Path {
        match self {
            Place::Beside(folder) | Place::Aside(folder) | Place::Vault(folder, _) => folder,
        }
    }

    /// The note's link to the file `name` here: a picture for an image, else a link.
    fn link(&self, name: &str) -> String {
        match self {
            Place::Beside(_) => attachments::file_link(&format!("attachments/{name}")),
            Place::Aside(folder) => attachments::file_link(&folder.join(name).to_string_lossy()),
            Place::Vault(_, prefix) => attachments::vault_link(&format!("{prefix}{name}")),
        }
    }

    /// The note's link to the pasted image `name` here, shown whatever its kind.
    fn picture_link(&self, name: &str) -> String {
        match self {
            Place::Beside(_) => attachments::link(&format!("attachments/{name}")),
            Place::Aside(folder) => attachments::link(&folder.join(name).to_string_lossy()),
            Place::Vault(_, prefix) => format!("![[{prefix}{name}]]"),
        }
    }
}

impl Editor {
    /// Where the note keeps attachments: the host's folder for its vault if it names one,
    /// else beside the note, or aside while it has no file.
    fn attachment_place(&self) -> Place {
        if let Some((folder, prefix)) = self.vault.as_ref().and_then(|vault| vault.attachments(self.note_path())) {
            Place::Vault(folder, prefix)
        } else if self.path.as_os_str().is_empty() {
            Place::Aside(attachments::aside())
        } else {
            Place::Beside(self.folder().join("attachments"))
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
        let taken = |name: &str| folder.join(name).exists();
        let png = attachments::name(crate::clock::local(0), taken);
        let name = match image.format.extension() {
            "png" => png,
            extension => attachments::free(&format!("{}.{extension}", png.trim_end_matches(".png")), taken),
        };
        let saved = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(folder.join(&name), &image.bytes));
        match saved {
            Ok(()) => {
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
        let from_root = matches!(place, Place::Vault(..));
        // A note with no file yet has no place to link from: its drops are copied (aside, or
        // to the vault's folder). Links into the vault are written from the note's folder, or
        // from the vault's root when the host places attachments.
        let vault = (from_root || !self.path.as_os_str().is_empty())
            .then(|| self.vault_root())
            .flatten()
            .and_then(|root| root.canonicalize().ok());
        let link_from = if from_root { vault.clone() } else { self.folder().canonicalize().ok() };
        let mut links = Vec::new();
        let mut copies = Vec::new();
        for file in dropped.paths().iter().filter(|path| path.is_file()) {
            if let (Some(vault), Some(link_from), Ok(file)) = (&vault, &link_from, file.canonicalize())
                && file.starts_with(vault)
            {
                let path = attachments::relative(link_from, &file);
                links.push(if from_root { attachments::vault_link(&path) } else { attachments::file_link(&path) });
                continue;
            }
            copies.push(file.clone());
        }
        // Copied off the UI thread (a large file takes a while), linked once copied.
        let target = place.folder().to_path_buf();
        let copying = cx.background_spawn(async move {
            let mut copied = Vec::new();
            for file in copies {
                match attachments::copy_in(&file, &target) {
                    Ok(name) => copied.push(name),
                    Err(err) => return (copied, Some(format!("{err} ({})", file.display()))),
                }
            }
            (copied, None)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (copied, failed) = copying.await;
            let done = this.update_in(cx, |editor, window, cx| {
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
    pub(super) fn settle_attachments(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let aside = attachments::aside();
        let Some(aside_text) = aside.to_str() else { return };
        let (folder, vault) = match self.attachment_place() {
            Place::Vault(folder, prefix) => (folder, Some(prefix)),
            _ => (self.folder().join("attachments"), None),
        };
        let (settled, failed) = settle_into(&self.rope.to_string(), &aside, aside_text, &folder, vault.as_deref());
        if let Some(detail) = failed {
            self.alert("Some pasted images stay where they were", &detail, window, cx);
        }
        self.replace_changed(&settled, window, cx);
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
        let (settled, failed) = settle_into(&text, &aside, a, &folder, None);
        assert_eq!(settled, format!("![](attachments/a%202.png) ![]({a}/../../secret.md) ![]({a}/missing.png)"));
        assert_eq!(failed, None);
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
        let (settled, failed) = settle_into(&text, &aside, a, &folder, Some("Attachments/"));
        assert_eq!((settled.as_str(), failed), ("x\n![[Attachments/Pasted image.png]]\n", None));
        assert_eq!(fs::read_to_string(folder.join("Pasted image.png")).unwrap(), "new");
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
