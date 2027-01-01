//! `App` clipboard: cut, copy, and paste of items through the shell, and of
//! text while a name or the filter bar is edited.

use std::collections::HashSet;
use std::path::PathBuf;

use plinth_core::{Desktop, ItemId, SpaceId};
use plinth_platform::{ClipboardFiles, DropAction, EditKey, EditOutcome, TextEdit, Ui};

use super::desktop_lock::LockedAt;
use super::undo::paste_items_label;
use super::{App, Surface};

/// The most characters a paste types: a file name's limit.
const PASTE_LIMIT: usize = 255;

/// Applies `key` to `edit`. The clipboard keys, which a `TextEdit` leaves to
/// its owner, copy, cut, and paste its text.
pub(super) fn apply_text_key(ui: &mut Ui, edit: &mut TextEdit, key: EditKey) -> EditOutcome {
    match key {
        EditKey::Copy => {
            copy_text(ui, edit);
            EditOutcome::Ignored
        }
        // Text that did not reach the clipboard stays where it is.
        EditKey::Cut if copy_text(ui, edit) => edit.apply(EditKey::Delete),
        EditKey::Cut => EditOutcome::Ignored,
        EditKey::Paste => paste_text(edit, &ui.clipboard_text().unwrap_or_default()),
        _ => edit.apply(key),
    }
}

/// Copies the selected text and returns whether it did. With none selected
/// the clipboard keeps what it holds.
fn copy_text(ui: &mut Ui, edit: &TextEdit) -> bool {
    let selected = edit.selected_text();
    !selected.is_empty() && ui.set_clipboard_text(selected)
}

/// Types the first line of `text` over the selection, without control
/// characters: a name has one line. Nothing to type leaves the selection.
fn paste_text(edit: &mut TextEdit, text: &str) -> EditOutcome {
    let line = text.split(['\r', '\n']).next().unwrap_or_default();
    let typed: String = line
        .chars()
        .filter(|c| !c.is_control())
        .take(PASTE_LIMIT)
        .collect();
    if typed.is_empty() {
        return EditOutcome::Ignored;
    }
    edit.insert(&typed);
    EditOutcome::Changed
}

impl App {
    /// Puts the selected items on the shell clipboard, cut (to be moved on
    /// paste) or copied. Cut items are drawn ghosted until the paste.
    pub(super) fn copy_selection(&mut self, ui: &mut Ui, cut: bool) {
        let active = self.active_items();
        let paths: Vec<PathBuf> = active
            .iter()
            .filter_map(|item| self.config.desktop.item(*item))
            .map(|item| item.path.clone())
            .filter(|path| path.exists())
            .collect();
        if paths.is_empty() {
            return;
        }
        // A cut would move the files on a paste, which a locked desktop or
        // template-owned normal space refuses; copying changes nothing.
        let at = LockedAt::selected(self.selection.surface);
        if cut && self.lock_refuses(ui, at) {
            return;
        }
        if cut
            && self
                .selection
                .surface
                .is_some_and(|surface| self.template_items_refuses(surface))
        {
            self.flash_lock_at(ui, at);
            return;
        }
        if !ui.set_clipboard_files(&paths, cut) {
            return;
        }
        // Replacing the cut set un-ghosts the previous items, which may live in
        // other spaces, so repaint every space that showed one.
        let mut touched: HashSet<SpaceId> = self
            .selection
            .cut
            .iter()
            .filter_map(|item| self.config.desktop.space_containing(*item))
            .collect();
        self.selection.cut = if cut {
            active.iter().copied().collect()
        } else {
            HashSet::new()
        };
        touched.extend(
            self.selection
                .cut
                .iter()
                .filter_map(|item| self.config.desktop.space_containing(*item)),
        );
        if let Some(Surface::Space(space)) = self.selection.surface {
            touched.insert(space);
        }
        for id in touched {
            self.refresh_space(ui, id);
        }
        if self.selection.surface == Some(Surface::Desktop) {
            self.refresh_desktop_layer(ui);
        }
    }

    /// Clears cut ghosting when the clipboard no longer holds the cut, for
    /// example after another app (or the desktop) copies, cuts, or pastes it.
    /// A paste elsewhere has moved the files, so any item whose file is gone is
    /// dropped. A failed clipboard read keeps the ghost rather than clearing it
    /// wrongly, since another process can hold the clipboard for a moment.
    pub(super) fn sync_cut_with_clipboard(&mut self, ui: &mut Ui) {
        if self.selection.cut.is_empty() {
            return;
        }
        let cut_paths: Vec<PathBuf> = self
            .selection
            .cut
            .iter()
            .filter_map(|item| self.config.desktop.item(*item))
            .map(|item| item.path.clone())
            .collect();
        let Some(clipboard) = ui.clipboard_files() else {
            return;
        };
        if cut_matches_clipboard(&clipboard, &cut_paths) {
            return;
        }
        let touched: HashSet<SpaceId> = self
            .selection
            .cut
            .iter()
            .filter_map(|item| self.config.desktop.space_containing(*item))
            .collect();
        self.selection.cut.clear();
        for id in touched {
            self.prune_missing(ui, id);
            self.refresh_space(ui, id);
        }
        // A cut loose item drawn ghosted on the layer needs its ghost cleared.
        if self.layer_active() {
            self.refresh_desktop_layer(ui);
        }
    }

    /// Un-ghosts every cut item, including any not part of a paste, and
    /// returns the spaces that showed them so the caller can repaint them.
    fn release_cut(&mut self) -> HashSet<SpaceId> {
        std::mem::take(&mut self.selection.cut)
            .into_iter()
            .filter_map(|item| self.config.desktop.space_containing(item))
            .collect()
    }

    /// Adds the clipboard's files to the current space through the drop path
    /// (`App::add_to_space`), as one "Paste" undo entry, and selects them. On
    /// a normal space every original stays: each file gets a shortcut, and a
    /// cut moves only items already in a space to this one. On a lens the
    /// files go into its folder instead, moved or copied as a drop does
    /// (`drop_into_lens`).
    pub(super) fn paste_clipboard(&mut self, ui: &mut Ui) {
        // Pasting lands in a space, never on the loose desktop layer.
        let Some(Surface::Space(target)) = self.selection.surface else {
            return;
        };
        if self.lock_refuses(ui, LockedAt::Space(target))
            || self.refuse_if_template_blocked(
                ui,
                target,
                self.template_items_refuses(Surface::Space(target)),
            )
        {
            return;
        }
        let Some(clipboard) = ui.clipboard_files() else {
            return;
        };
        if clipboard.paths.is_empty() {
            return;
        }
        if let Some(folder) = self.lens_folder(target) {
            let action = if clipboard.cut {
                DropAction::Move
            } else {
                DropAction::Copy
            };
            self.drop_into_lens(ui, folder, clipboard.paths, action);
            if clipboard.cut {
                ui.clear_clipboard();
                let ghosted = self.release_cut();
                for id in ghosted {
                    self.refresh_space(ui, id);
                }
            }
            return;
        }
        // A normal space holds shortcuts (ROADMAP D3), so a paste moves no
        // file: a cut moves only the items Plinth lists between spaces, and
        // a copy links to every file, a listed one too.
        let action = if clipboard.cut {
            DropAction::KeepInPlace
        } else {
            DropAction::Copy
        };
        let at = self.space_center(target);
        let before = item_ids(&self.config.desktop, target);
        self.undo.begin(paste_items_label(clipboard.paths.len()));
        let mut touched = self.add_to_space(target, at, clipboard.paths, action);
        // Select what was pasted, as Explorer does.
        let pasted: Vec<ItemId> = item_ids(&self.config.desktop, target)
            .into_iter()
            .filter(|item| !before.contains(item))
            .collect();
        if !pasted.is_empty() {
            self.undo.set_label(paste_items_label(pasted.len()));
            self.selection.select_items(Surface::Space(target), pasted);
        }
        self.finish_undo();

        if clipboard.cut {
            touched.extend(self.release_cut());
            ui.clear_clipboard();
        }
        for id in &touched {
            self.refresh_space(ui, *id);
        }
        self.sync_watches(ui);
        self.refresh_tray(ui);
        self.save(ui);
    }
}

/// Whether `clipboard` is the cut Plinth put there: the same paths in any
/// order, still marked as a cut.
fn cut_matches_clipboard(clipboard: &ClipboardFiles, cut: &[PathBuf]) -> bool {
    clipboard.cut
        && clipboard.paths.len() == cut.len()
        && cut.iter().all(|path| {
            clipboard
                .paths
                .iter()
                .any(|clip| crate::storage::same_path(clip, path))
        })
}

/// The items `space` lists, in order; none when it is gone.
fn item_ids(desktop: &Desktop, space: SpaceId) -> Vec<ItemId> {
    desktop
        .space(space)
        .map(|space| space.items().iter().map(|item| item.id).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paste_types_the_first_line_over_the_selection() {
        let mut edit = TextEdit::new("Żółty plik");
        edit.set_caret("Żółty".len(), false);
        edit.apply(EditKey::Move {
            dir: plinth_platform::MoveDir::Home,
            select: true,
        });
        assert_eq!(
            paste_text(&mut edit, "Nowy\t\u{7}\r\nsecond line"),
            EditOutcome::Changed
        );
        assert_eq!(edit.text(), "Nowy plik");
        assert_eq!(edit.caret(), "Nowy".len());
    }

    #[test]
    fn a_paste_with_nothing_to_type_leaves_the_text() {
        for text in ["", "\r\nsecond line", "\t"] {
            let mut edit = TextEdit::new("Work");
            assert_eq!(paste_text(&mut edit, text), EditOutcome::Ignored);
            assert_eq!(edit.selected_text(), "Work");
        }
    }

    #[test]
    fn a_long_paste_stops_at_the_limit() {
        let mut edit = TextEdit::new("");
        paste_text(&mut edit, &"é".repeat(PASTE_LIMIT + 40));
        assert_eq!(edit.text().chars().count(), PASTE_LIMIT);
    }

    #[test]
    fn cut_matches_only_the_same_cut_files() {
        let cut = vec![PathBuf::from("C:/A/B.txt")];
        let matching = ClipboardFiles {
            paths: vec![PathBuf::from("c:/a/b.TXT")],
            cut: true,
        };
        assert!(cut_matches_clipboard(&matching, &cut));
        assert!(!cut_matches_clipboard(
            &ClipboardFiles {
                cut: false,
                ..matching.clone()
            },
            &cut
        ));
        assert!(!cut_matches_clipboard(
            &ClipboardFiles {
                paths: vec![PathBuf::from("C:/A/other.txt")],
                cut: true,
            },
            &cut
        ));
    }
}
