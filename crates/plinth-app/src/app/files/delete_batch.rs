//! Deleting several selected spaces at once (ROADMAP F-74, D42).

#[cfg(test)]
use std::path::{Path, PathBuf};

use plinth_core::{Command, SpaceId};
use plinth_platform::{IconUser, Play, Ui, Way};

use super::super::desktop_lock::LockedAt;
use super::super::{App, Surface};
use super::StoredFiles;
use super::delete::{FileSteps, STORED_FILES_CHOICES, delete_needs_confirmation, stored_files_for};

fn batch_delete_question(count: usize, stored: usize) -> String {
    if stored == 0 {
        format!(
            "Delete {count} spaces?\n\nTheir items will be removed from Plinth. \
             The files and folders themselves stay where they are."
        )
    } else {
        let files = if stored == 1 { "file" } else { "files" };
        format!(
            "Delete {count} spaces?\n\nThe {stored} {files} stored in these spaces \
             can move back to the desktop, or be deleted to the Recycle Bin."
        )
    }
}

impl App {
    pub(in crate::app) fn delete_spaces(&mut self, ui: &mut Ui, clicked: SpaceId, ids: &[SpaceId]) {
        if ids.len() <= 1 {
            self.delete_space(ui, clicked);
            return;
        }
        if self.lock_refuses(ui, LockedAt::Space(clicked)) {
            return;
        }
        let existing: Vec<SpaceId> = ids
            .iter()
            .copied()
            .filter(|&id| self.config.desktop.space(id).is_some())
            .collect();
        if let Some(&blocked) = existing
            .iter()
            .find(|&&id| self.config.desktop.is_template_space(id))
        {
            self.flash_lock_at(ui, LockedAt::Space(blocked));
            return;
        }
        if existing.len() <= 1 {
            if let Some(&only) = existing.first() {
                self.delete_space(ui, only);
            }
            return;
        }
        let asks = existing.iter().any(|&id| {
            self.config
                .desktop
                .space(id)
                .is_some_and(delete_needs_confirmation)
        });
        let total_stored: usize = existing
            .iter()
            .filter_map(|&id| self.config.desktop.space(id))
            .filter(|space| !space.is_lens())
            .map(|space| {
                space
                    .items()
                    .iter()
                    .filter(|item| self.storage.contains(&item.path))
                    .count()
            })
            .sum();
        let stored_files = if !asks {
            StoredFiles::ToDesktop
        } else {
            let question = batch_delete_question(existing.len(), total_stored);
            if total_stored > 0 {
                let buttons = STORED_FILES_CHOICES.map(|(label, _)| label);
                match stored_files_for(ui.choose("Delete spaces", &question, &buttons, 0)) {
                    Some(choice) => choice,
                    None => return,
                }
            } else if ui.confirm("Delete spaces", &question) {
                StoredFiles::ToDesktop
            } else {
                return;
            }
        };
        self.remove_spaces(ui, &existing, stored_files);
    }

    fn remove_spaces(&mut self, ui: &mut Ui, ids: &[SpaceId], stored: StoredFiles) {
        let mut group_peers = Vec::new();
        for &id in ids {
            for peer in self.tab_group_peers(id) {
                if !ids.contains(&peer) && !group_peers.contains(&peer) {
                    group_peers.push(peer);
                }
            }
        }
        let delete = ids
            .first()
            .map(|&id| self.space_play(id, plinth_core::animation::Kind::Delete, Way::Out))
            .unwrap_or_else(|| Play::instant(Way::Out));
        let mut completed_steps = Vec::new();
        let mut desktop_changed = false;
        let mut errors = Vec::new();
        for &id in ids {
            if self.config.desktop.space(id).is_none() {
                continue;
            }
            let steps = self.release_files(id, stored, None, |paths| {
                ui.delete_files(paths, false);
            });
            if !steps.failed.is_empty() {
                errors.push(self.recover_deletion(id, steps, Some(ui)));
                self.refresh_space(ui, id);
            } else {
                if stored == StoredFiles::ToDesktop && !steps.completed.is_empty() {
                    desktop_changed = true;
                }
                completed_steps.push((id, steps));
            }
        }
        let (deleted, mut more_errors) = self.finish_batch_deletion(completed_steps, Some(ui));
        errors.append(&mut more_errors);
        if desktop_changed {
            self.resync_desktop_layer(ui);
        }
        for id in &deleted {
            self.selection.forget_space(*id);
        }
        for &peer in &group_peers {
            self.refresh_space(ui, peer);
        }
        self.sync_watches(ui);
        if group_peers.is_empty() {
            self.sync_windows_with_delete(ui, delete);
        } else {
            self.sync_windows_with_delete(ui, Play::instant(Way::Out));
        }
        self.save(ui);
        if !errors.is_empty() {
            ui.alert("Plinth kept some spaces", &errors.join("\n\n"));
        }
    }

    fn finish_batch_deletion(
        &mut self,
        entries: Vec<(SpaceId, FileSteps)>,
        mut ui: Option<&mut Ui>,
    ) -> (Vec<SpaceId>, Vec<String>) {
        if entries.is_empty() {
            return (Vec::new(), Vec::new());
        }
        self.undo.begin("Delete spaces");
        let mut deleted = Vec::new();
        let mut errors = Vec::new();
        for (id, steps) in entries {
            let applied = self
                .dispatch(Command::DeleteSpace { id }, self.space_center(id))
                .is_applied();
            if !applied {
                errors.push(self.recover_deletion(id, steps, ui.as_deref_mut()));
                continue;
            }
            for (_, change) in steps.completed {
                self.undo.note_file(change);
            }
            if self.selection.surface == Some(Surface::Space(id)) {
                self.selection.clear();
            }
            self.selection.forget_space(id);
            self.pointer.clear_hover_on(Surface::Space(id));
            self.view_cache.forget(id);
            self.filter.remove(id);
            self.icons.forget_user(IconUser::Space(id.0));
            self.unavailable_lenses.remove(&id);
            deleted.push(id);
        }
        if deleted.is_empty() {
            self.undo.cancel();
        } else {
            self.finish_undo();
        }
        (deleted, errors)
    }

    #[cfg(test)]
    pub(in crate::app) fn delete_spaces_with(
        &mut self,
        ids: &[SpaceId],
        stored: StoredFiles,
        desktop: Option<&Path>,
        mut recycle: impl FnMut(&[PathBuf]),
    ) -> (Vec<SpaceId>, Vec<String>) {
        let mut completed = Vec::new();
        let mut errors = Vec::new();
        for &id in ids {
            let steps = self.release_files(id, stored, desktop, |paths| recycle(paths));
            if !steps.failed.is_empty() {
                errors.push(self.recover_deletion(id, steps, None));
            } else {
                completed.push((id, steps));
            }
        }
        let (deleted, mut more) = self.finish_batch_deletion(completed, None);
        errors.append(&mut more);
        (deleted, errors)
    }
}
