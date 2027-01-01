//! Find anything global search pop-up (ROADMAP F-87): opens over any
//! foreground app via a configurable global hotkey, searches across all
//! spaces, tabs, folded spaces, and loaded lenses, and lets `Enter` open the
//! chosen item or `Shift+Enter` reveal, scroll to, and select it.

use plinth_core::theme::Backdrop;
use plinth_core::{Command, GlobalSearchIndex, ItemId, SearchMatch, SpaceId};
use plinth_platform::{EditKey, EditOutcome, FindPopup, FindPopupRow, TextEdit, Ui};

use crate::scene::space_style;

use super::clipboard::apply_text_key;
use super::rename::CARET_BLINK_MS;
use super::{App, Surface, Timer};

const MAX_RESULTS: usize = 8;
const MIN_TINT_ALPHA: u8 = 232;

/// Session-only state for the Find anything pop-up.
#[derive(Debug)]
pub(super) struct FindState {
    open: bool,
    edit: TextEdit,
    index: GlobalSearchIndex,
    matches: Vec<SearchMatch>,
    selected: usize,
    caret_visible: bool,
}

impl Default for FindState {
    fn default() -> Self {
        Self {
            open: false,
            edit: TextEdit::new(""),
            index: GlobalSearchIndex::default(),
            matches: Vec::new(),
            selected: 0,
            caret_visible: true,
        }
    }
}

impl FindState {
    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    pub(super) fn toggle_caret(&mut self) {
        self.caret_visible = !self.caret_visible;
    }

    fn open_with(&mut self, index: GlobalSearchIndex) {
        self.open = true;
        self.edit = TextEdit::new("");
        self.index = index;
        self.matches = self.index.search("", MAX_RESULTS);
        self.selected = 0;
        self.caret_visible = true;
    }

    fn close(&mut self) {
        self.open = false;
        self.matches.clear();
        self.selected = 0;
    }

    fn refresh_matches(&mut self) {
        self.matches = self.index.search(self.edit.text(), MAX_RESULTS);
        self.selected = 0;
    }

    fn step_selection(&mut self, delta: isize) {
        let len = self.matches.len();
        if len == 0 {
            self.selected = 0;
            return;
        }
        let next = (self.selected as isize + delta).rem_euclid(len as isize);
        self.selected = next as usize;
    }

    fn chosen(&self, index: Option<usize>) -> Option<(SpaceId, ItemId)> {
        let idx = index.unwrap_or(self.selected);
        self.matches
            .get(idx)
            .map(|m| (m.entry.space_id, m.entry.item_id))
    }

    /// Pure key handler for tests and `App::on_find_edit_key`.
    fn apply_key(&mut self, key: EditKey) -> FindKeyAction {
        match key {
            EditKey::MoveUp => {
                self.step_selection(-1);
                self.caret_visible = true;
                FindKeyAction::Redraw
            }
            EditKey::MoveDown => {
                self.step_selection(1);
                self.caret_visible = true;
                FindKeyAction::Redraw
            }
            EditKey::Cancel => {
                self.close();
                FindKeyAction::Close
            }
            EditKey::Commit => {
                let target = self.chosen(None);
                self.close();
                match target {
                    Some((space, item)) => FindKeyAction::Open { space, item },
                    None => FindKeyAction::Close,
                }
            }
            EditKey::CommitShift => {
                let target = self.chosen(None);
                self.close();
                match target {
                    Some((space, item)) => FindKeyAction::Reveal { space, item },
                    None => FindKeyAction::Close,
                }
            }
            EditKey::Blur => {
                self.close();
                FindKeyAction::Close
            }
            other => match self.edit.apply(other) {
                EditOutcome::Changed => {
                    self.caret_visible = true;
                    self.refresh_matches();
                    FindKeyAction::Redraw
                }
                EditOutcome::Ignored => FindKeyAction::None,
                EditOutcome::Commit => {
                    let target = self.chosen(None);
                    self.close();
                    match target {
                        Some((space, item)) => FindKeyAction::Open { space, item },
                        None => FindKeyAction::Close,
                    }
                }
                EditOutcome::Cancel => {
                    self.close();
                    FindKeyAction::Close
                }
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FindKeyAction {
    None,
    Redraw,
    Close,
    Open { space: SpaceId, item: ItemId },
    Reveal { space: SpaceId, item: ItemId },
}

impl App {
    pub(super) fn toggle_find_popup(&mut self, ui: &mut Ui) {
        if self.find.is_open() {
            self.close_find_popup(ui);
        } else {
            self.open_find_popup(ui);
        }
    }

    pub(super) fn open_find_popup(&mut self, ui: &mut Ui) {
        self.unfocus_filter_bar(ui);
        self.close_overview(ui);
        if self.edit.is_active() {
            self.finish_rename(ui, true);
        }
        let index = GlobalSearchIndex::from_desktop_filtered(&self.config.desktop, |id| {
            let masked = self.masking(Surface::Space(id));
            !masked.names && !masked.titles
        });
        self.find.open_with(index);
        ui.capture_text_input(true);
        Self::set_timer(ui, Timer::Caret, CARET_BLINK_MS);
        self.sync_outside_watch(ui);
        self.push_find_popup(ui);
    }

    pub(super) fn close_find_popup(&mut self, ui: &mut Ui) {
        if !self.find.is_open() {
            return;
        }
        self.find.close();
        ui.hide_find_popup();
        let still_editing = self.captures_text_input();
        ui.capture_text_input(still_editing);
        if !still_editing {
            Self::clear_timer(ui, Timer::Caret);
        }
        self.sync_outside_watch(ui);
    }

    pub(super) fn push_find_popup(&self, ui: &mut Ui) {
        if !self.find.is_open() {
            return;
        }
        let mut theme = self.config.theme.clone();
        if theme.backdrop == Backdrop::Clear {
            theme.backdrop = Backdrop::Acrylic;
        }
        let system_dark = self.system.dark();
        let pal = theme.palette(system_dark);
        let rows = self
            .find
            .matches
            .iter()
            .enumerate()
            .map(|(i, m)| FindPopupRow {
                label: m.entry.label.clone(),
                space_title: m.entry.space_title.clone(),
                selected: i == self.find.selected,
            })
            .collect();
        ui.show_find_popup(FindPopup {
            query: self.find.edit.text().to_owned(),
            caret: self.find.edit.caret(),
            anchor: self.find.edit.anchor(),
            caret_visible: self.find.caret_visible,
            rows,
            style: space_style(&theme, system_dark),
            tint: pal.tint.with_alpha(pal.tint.a.max(MIN_TINT_ALPHA)),
            text: pal.title_text,
            muted: pal.title_text.fade(150),
            hover: pal.hover_fill,
            selected_fill: pal.selected_fill,
            border: pal.border,
        });
    }

    pub(super) fn on_find_edit_key(&mut self, ui: &mut Ui, key: EditKey) -> bool {
        if !self.find.is_open() {
            return false;
        }
        if matches!(key, EditKey::Copy | EditKey::Cut | EditKey::Paste) {
            if apply_text_key(ui, &mut self.find.edit, key) == EditOutcome::Changed {
                self.find.caret_visible = true;
                self.find.refresh_matches();
                self.push_find_popup(ui);
            }
            return true;
        }
        match self.find.apply_key(key) {
            FindKeyAction::None => {}
            FindKeyAction::Redraw => self.push_find_popup(ui),
            FindKeyAction::Close => self.finish_find_close(ui),
            FindKeyAction::Open { item, .. } => {
                self.finish_find_close(ui);
                self.open_item(ui, item);
            }
            FindKeyAction::Reveal { space, item } => {
                self.finish_find_close(ui);
                self.reveal_find_match(ui, space, item);
            }
        }
        true
    }

    pub(super) fn on_find_click(&mut self, ui: &mut Ui, index: usize, shift: bool) {
        if !self.find.is_open() {
            return;
        }
        let target = self.find.chosen(Some(index));
        self.close_find_popup(ui);
        if let Some((space, item)) = target {
            if shift {
                self.reveal_find_match(ui, space, item);
            } else {
                self.open_item(ui, item);
            }
        }
    }

    fn finish_find_close(&mut self, ui: &mut Ui) {
        ui.hide_find_popup();
        let still_editing = self.captures_text_input();
        ui.capture_text_input(still_editing);
        if !still_editing {
            Self::clear_timer(ui, Timer::Caret);
        }
        self.sync_outside_watch(ui);
    }

    /// Reveals `space` (clearing quick-hide/hidden state, switching tabs if
    /// inactive, unfolding if folded, clearing any hiding filter), scrolls
    /// `item` into view, selects it, and refreshes the space.
    pub(super) fn reveal_find_match(&mut self, ui: &mut Ui, space: SpaceId, item: ItemId) {
        let Some(entry) = self.config.desktop.space(space) else {
            return;
        };
        if entry.item(item).is_none() {
            return;
        }
        if self.presenting_hidden {
            self.presenting_hidden = false;
            self.apply_space_visibility(ui, plinth_platform::Way::In);
        }
        if self.is_quick_hidden() {
            self.toggle_quick_hide(ui);
        }
        if !self.spaces_visible() {
            self.set_visible(ui, true);
        }
        if !self.config.desktop.is_space_on_active_page(space)
            && let Some(page) = self.config.desktop.effective_page_of(space)
        {
            self.switch_page(ui, page);
        }
        let is_inactive_tab = self
            .config
            .desktop
            .space(space)
            .and_then(plinth_core::Space::tab)
            .is_some_and(|tab| !tab.active);
        if is_inactive_tab {
            let near = self.space_center(space);
            self.commit(ui, Command::SelectTab { id: space }, near);
        }
        let is_folded = self
            .config
            .desktop
            .space(space)
            .is_some_and(plinth_core::Space::folded);
        if is_folded {
            self.set_folded_persisted(ui, space, false);
        }
        if self.filter.has_active_filter(space) {
            self.filter.remove(space);
        }
        self.view_cache.unfold_all_groups(space);
        let target_page = self.space_page_for_item(space, item);
        if let Some(page) = target_page {
            self.set_space_page(ui, space, page);
        }
        let previous = self.selection.enter(Surface::Space(space));
        self.selection.select_only(Surface::Space(space), item);
        self.scroll_item_into_view(space, item);
        self.sync_outside_watch(ui);
        if let Some(prev) = previous {
            self.refresh_surface(ui, prev);
        }
        self.refresh_space(ui, space);
    }

    fn space_page_for_item(&self, space_id: SpaceId, item: ItemId) -> Option<usize> {
        let info = self.space_page_info(space_id)?;
        let pos = self
            .config
            .desktop
            .space(space_id)?
            .items()
            .iter()
            .position(|entry| entry.id == item)?;
        let page = info.page_containing(pos)?;
        (page != info.current_page).then_some(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plinth_core::{Desktop, Rect};

    fn sample_state() -> (FindState, SpaceId, ItemId, ItemId) {
        let mut desktop = Desktop::new();
        let s = crate::fixtures::create_space(&mut desktop, "Apps", Rect::new(0, 0, 240, 200));
        let alpha = crate::fixtures::add_item(&mut desktop, s, "C:/alpha.lnk");
        let beta = crate::fixtures::add_item(&mut desktop, s, "C:/beta.lnk");
        let mut state = FindState::default();
        state.open_with(GlobalSearchIndex::from_desktop(&desktop));
        (state, s, alpha, beta)
    }

    #[test]
    fn typing_navigation_commit_shift_and_escape_work() {
        let (mut state, space, alpha, beta) = sample_state();
        assert_eq!(state.matches.len(), 2);

        // Down wraps to Beta, then Up returns to Alpha.
        assert_eq!(state.apply_key(EditKey::MoveDown), FindKeyAction::Redraw);
        assert_eq!(state.selected, 1);
        assert_eq!(state.apply_key(EditKey::MoveDown), FindKeyAction::Redraw);
        assert_eq!(state.selected, 0);
        assert_eq!(state.apply_key(EditKey::MoveUp), FindKeyAction::Redraw);
        assert_eq!(state.selected, 1);

        // Typing filters to Beta.
        assert_eq!(state.apply_key(EditKey::Char('b')), FindKeyAction::Redraw);
        assert_eq!(state.matches.len(), 1);
        assert_eq!(state.matches[0].entry.item_id, beta);

        // Shift+Enter reveals; Enter opens; Escape closes.
        assert_eq!(
            state.apply_key(EditKey::CommitShift),
            FindKeyAction::Reveal { space, item: beta }
        );
        assert!(!state.is_open());

        let (mut state2, space2, alpha2, _) = sample_state();
        assert_eq!(
            state2.apply_key(EditKey::Commit),
            FindKeyAction::Open {
                space: space2,
                item: alpha2
            }
        );
        assert!(!state2.is_open());

        let (mut state3, _, _, _) = sample_state();
        assert_eq!(state3.apply_key(EditKey::Cancel), FindKeyAction::Close);
        assert!(!state3.is_open());
        let _ = alpha;
    }

    #[test]
    fn find_state_open_pauses_auto_hide_and_missing_item_is_ignored() {
        let store = plinth_config::ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(plinth_config::Config::new(), store, false);
        let space = crate::fixtures::create_space(
            &mut app.config.desktop,
            "Work",
            plinth_core::Rect::new(0, 0, 240, 200),
        );
        assert!(
            app.config
                .desktop
                .space(space)
                .unwrap()
                .item(ItemId(999))
                .is_none()
        );
        app.find
            .open_with(GlobalSearchIndex::from_desktop(&app.config.desktop));
        assert!(app.find.is_open());
        assert!(app.auto_hide_paused());
    }
}
