//! Cross-space keyboard navigation and Focus hotkey routing (ROADMAP F-23, D66).

use plinth_core::{
    CardinalDir, Rect, Space, SpaceId, SurfaceTarget, next_surface_cycle, next_surface_in_dir,
    reading_order_spaces,
};
use plinth_platform::{NavDir, Ui};

use super::{App, Surface};

/// What one press of `Esc` clears in the two-step escape sequence (D66).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum EscapeStep {
    /// Step 1: cleared selected items and/or selected spaces while keeping
    /// focus on the current surface so navigation keys stay armed.
    ClearedItems {
        surface: Option<Surface>,
        spaces: Vec<SpaceId>,
    },
    /// Step 2: no items or spaces were selected; release surface focus and
    /// disarm the keyboard watch.
    ClearSurface,
}

fn to_surface_target(surface: Surface) -> SurfaceTarget {
    match surface {
        Surface::Space(id) => SurfaceTarget::Space(id),
        Surface::Desktop => SurfaceTarget::Desktop,
    }
}

fn from_surface_target(target: SurfaceTarget) -> Surface {
    match target {
        SurfaceTarget::Space(id) => Surface::Space(id),
        SurfaceTarget::Desktop => Surface::Desktop,
    }
}

fn to_cardinal(dir: NavDir) -> CardinalDir {
    match dir {
        NavDir::Left => CardinalDir::Left,
        NavDir::Right => CardinalDir::Right,
        NavDir::Up => CardinalDir::Up,
        NavDir::Down => CardinalDir::Down,
    }
}

impl App {
    /// Visible active-page spaces eligible for keyboard navigation, paired
    /// with their current on-screen rects (accounting for compact folded pills).
    pub(super) fn navigable_spaces(&self) -> Vec<(SpaceId, Rect)> {
        self.config
            .desktop
            .spaces()
            .iter()
            .filter(|space| self.space_visible_for_nav(space))
            .map(|space| (space.id, self.effective_visible_rect(space)))
            .collect()
    }

    fn space_visible_for_nav(&self, space: &Space) -> bool {
        if space.is_hidden_tab() || !self.config.desktop.is_space_on_active_page(space.id) {
            return false;
        }
        self.spaces_visible()
            || self.peek.is_active()
            || (self.is_quick_hidden() && space.never_hide())
    }

    /// Picks the surface the **Focus desktop spaces** global hotkey enters:
    /// the current visible surface, else the most recently focused visible
    /// space, else the first visible space in reading order, else the
    /// taken-over desktop layer.
    pub(super) fn focus_hotkey_target(&self) -> Option<Surface> {
        let spaces = self.navigable_spaces();
        if let Some(current) = self.selection.surface {
            let valid = match current {
                Surface::Space(id) => spaces.iter().any(|(space_id, _)| *space_id == id),
                Surface::Desktop => self.layer_active(),
            };
            if valid {
                return Some(current);
            }
        }
        if let Some(last) = self.selection.last_space
            && spaces.iter().any(|(space_id, _)| *space_id == last)
        {
            return Some(Surface::Space(last));
        }
        if let Some(first) = reading_order_spaces(&spaces).into_iter().next() {
            return Some(Surface::Space(first));
        }
        self.layer_active().then_some(Surface::Desktop)
    }

    /// Computes the next or previous surface for `F6` / `Shift+F6`.
    pub(super) fn cycle_surface_target(&self, forward: bool) -> Option<Surface> {
        let spaces = self.navigable_spaces();
        let current = self.selection.surface.map(to_surface_target);
        next_surface_cycle(&spaces, current, forward, self.layer_active()).map(from_surface_target)
    }

    /// Computes the spatially nearest space in `dir` for `Ctrl+Shift+Arrows`.
    pub(super) fn jump_surface_target(&self, dir: NavDir) -> Option<SpaceId> {
        let spaces = self.navigable_spaces();
        let current = match self.selection.surface {
            Some(Surface::Space(id)) => Some(id),
            _ => None,
        };
        next_surface_in_dir(&spaces, current, to_cardinal(dir))
    }

    /// Next or previous tab member when `id` belongs to a multi-tab group.
    pub(super) fn next_tab_member(&self, id: SpaceId, forward: bool) -> Option<SpaceId> {
        let group = self.config.desktop.space(id)?.tab()?.group;
        let members = self.config.desktop.tab_members(group);
        if members.len() <= 1 {
            return None;
        }
        let pos = members.iter().position(|&member| member == id)?;
        let next = if forward {
            (pos + 1) % members.len()
        } else {
            (pos + members.len() - 1) % members.len()
        };
        Some(members[next])
    }

    /// Next or previous paginated tab page when `id` has multiple pages.
    pub(super) fn next_paginated_page(&self, id: SpaceId, forward: bool) -> Option<usize> {
        let info = self.space_page_info(id)?;
        if info.page_count <= 1 {
            return None;
        }
        let next = if forward {
            (info.current_page + 1) % info.page_count
        } else {
            (info.current_page + info.page_count - 1) % info.page_count
        };
        Some(next)
    }

    /// Pure state transition for one `Esc` press (two-step: items -> surface).
    pub(super) fn escape_selection_step(&mut self) -> EscapeStep {
        let had_items = !self.selection.items.is_empty();
        let had_spaces = !self.selection.spaces.is_empty();
        if had_items || had_spaces {
            let surface = if had_items {
                self.selection.clear_items();
                self.selection.checked.clear();
                self.selection.surface
            } else {
                None
            };
            let spaces = self.selection.clear_spaces();
            return EscapeStep::ClearedItems { surface, spaces };
        }
        EscapeStep::ClearSurface
    }

    /// Enters `target` with active keyboard focus, refreshing the replaced
    /// surface and revealing Privacy-masked spaces.
    pub(super) fn focus_surface_keyboard(&mut self, ui: &mut Ui, target: Surface) {
        self.unfocus_filter_bar(ui);
        self.clear_selected_spaces(ui);
        let previous = self.selection.enter_keyboard(target);
        if let Some(prev) = previous {
            self.refresh_surface(ui, prev);
        }
        self.refresh_surface(ui, target);
        self.on_space_keys(ui);
    }

    /// Global hotkey handler for **Focus desktop spaces** (D66). Reveals
    /// hidden spaces if needed, gives the desktop shell foreground focus so
    /// the keyboard watch activates immediately, and enters the target surface.
    pub(super) fn focus_desktop_spaces(&mut self, ui: &mut Ui) {
        if !self.spaces_visible() && !self.peek.is_active() {
            self.set_visible(ui, true);
        }
        let Some(target) = self.focus_hotkey_target() else {
            return;
        };
        ui.on_desktop_click();
        self.focus_surface_keyboard(ui, target);
    }

    /// Cycles keyboard focus across visible active-page spaces and the
    /// taken-over desktop layer (`F6` / `Shift+F6`).
    pub(super) fn cycle_surface(&mut self, ui: &mut Ui, forward: bool) {
        let Some(target) = self.cycle_surface_target(forward) else {
            return;
        };
        self.focus_surface_keyboard(ui, target);
    }

    /// Jumps keyboard focus spatially to the nearest space in `dir`
    /// (`Ctrl+Shift+Arrows`).
    pub(super) fn jump_surface(&mut self, ui: &mut Ui, dir: NavDir) {
        let Some(target) = self.jump_surface_target(dir) else {
            return;
        };
        self.focus_surface_keyboard(ui, Surface::Space(target));
    }

    /// Switches to the next/previous tab in a grouped or paginated space, or
    /// falls back to cycling spaces when ungrouped (`Ctrl+Tab` / `Ctrl+Shift+Tab`).
    pub(super) fn cycle_tab_or_surface(&mut self, ui: &mut Ui, forward: bool) {
        if let Some(Surface::Space(id)) = self.selection.surface {
            if let Some(next_member) = self.next_tab_member(id, forward) {
                self.select_tab(ui, next_member);
                self.focus_surface_keyboard(ui, Surface::Space(next_member));
                return;
            }
            if let Some(next_page) = self.next_paginated_page(id, forward) {
                self.selection.keyboard_focus = true;
                self.set_space_page(ui, id, next_page);
                self.refresh_space(ui, id);
                return;
            }
        }
        self.cycle_surface(ui, forward);
    }

    /// Handles `SelectionKey::Clear` (`Esc`) in two steps: first clears
    /// selected items/spaces while keeping space focus; a second `Esc`
    /// releases surface focus and disarms the watch.
    pub(super) fn escape_selection(&mut self, ui: &mut Ui) {
        match self.escape_selection_step() {
            EscapeStep::ClearedItems { surface, spaces } => {
                if let Some(surface) = surface {
                    self.refresh_surface(ui, surface);
                }
                for id in spaces {
                    self.refresh_space(ui, id);
                }
            }
            EscapeStep::ClearSurface => self.clear_selection(ui),
        }
    }
}

#[cfg(test)]
mod tests {
    use plinth_config::{Config, ConfigStore};
    use plinth_core::{Command, Rect, TabOrientation, TabSettings};

    use super::*;
    use crate::fixtures::{add_item, apply, create_space};

    fn test_app() -> App {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        App::new(Config::new(), store, false)
    }

    #[test]
    fn f6_cycles_active_page_visible_spaces_and_desktop_layer_skipping_hidden_tabs() {
        let mut app = test_app();
        let right = create_space(
            &mut app.config.desktop,
            "Right",
            Rect::new(400, 40, 200, 200),
        );
        let left = create_space(&mut app.config.desktop, "Left", Rect::new(40, 40, 200, 200));
        let hidden_tab = create_space(&mut app.config.desktop, "Tab2", Rect::new(40, 40, 200, 200));
        apply(
            &mut app.config.desktop,
            Command::MergeSpaces {
                source: hidden_tab,
                target: left,
                index: 1,
            },
        );
        // Merging makes `hidden_tab` active; select `left` so `hidden_tab` is hidden.
        apply(&mut app.config.desktop, Command::SelectTab { id: left });

        assert_eq!(app.cycle_surface_target(true), Some(Surface::Space(left)));
        app.selection.enter_keyboard(Surface::Space(left));
        assert_eq!(app.cycle_surface_target(true), Some(Surface::Space(right)));
        app.selection.enter_keyboard(Surface::Space(right));
        assert_eq!(app.cycle_surface_target(true), Some(Surface::Desktop));
        app.selection.enter_keyboard(Surface::Desktop);
        assert_eq!(app.cycle_surface_target(true), Some(Surface::Space(left)));

        // Backward from left goes to Desktop when takeover is on, or right when off.
        app.selection.enter_keyboard(Surface::Space(left));
        assert_eq!(app.cycle_surface_target(false), Some(Surface::Desktop));
        app.config.window.take_over_desktop = false;
        assert_eq!(app.cycle_surface_target(false), Some(Surface::Space(right)));
    }

    #[test]
    fn f6_skips_spaces_on_inactive_desktop_pages() {
        let mut app = test_app();
        let s1 = create_space(&mut app.config.desktop, "Work", Rect::new(40, 40, 200, 200));
        let s2 = create_space(
            &mut app.config.desktop,
            "Play",
            Rect::new(300, 40, 200, 200),
        );
        apply(
            &mut app.config.desktop,
            Command::CreatePage {
                monitor: None,
                name: "Default".into(),
            },
        );
        apply(
            &mut app.config.desktop,
            Command::CreatePage {
                monitor: None,
                name: "Gaming".into(),
            },
        );
        let gaming = app.config.desktop.pages()[1].id;
        apply(
            &mut app.config.desktop,
            Command::MoveSpaceToPage {
                id: s2,
                page: gaming,
            },
        );

        let nav = app.navigable_spaces();
        assert_eq!(nav.len(), 1);
        assert_eq!(nav[0].0, s1);
    }

    #[test]
    fn spatial_jump_moves_across_monitors_and_from_desktop() {
        let mut app = test_app();
        let mon1 = create_space(&mut app.config.desktop, "Mon1", Rect::new(40, 40, 200, 200));
        let mon2 = create_space(
            &mut app.config.desktop,
            "Mon2",
            Rect::new(2000, 40, 200, 200),
        );
        let below = create_space(
            &mut app.config.desktop,
            "Below",
            Rect::new(40, 320, 200, 200),
        );

        app.selection.enter_keyboard(Surface::Space(mon1));
        assert_eq!(app.jump_surface_target(NavDir::Right), Some(mon2));
        assert_eq!(app.jump_surface_target(NavDir::Down), Some(below));
        assert_eq!(app.jump_surface_target(NavDir::Left), None);

        app.selection.enter_keyboard(Surface::Desktop);
        assert_eq!(app.jump_surface_target(NavDir::Right), Some(mon1));
        assert_eq!(app.jump_surface_target(NavDir::Left), Some(mon2));
    }

    #[test]
    fn ctrl_tab_cycles_grouped_tabs_and_paginated_pages_with_wrapping() {
        let mut app = test_app();
        let a = create_space(&mut app.config.desktop, "A", Rect::new(0, 0, 260, 260));
        let b = create_space(&mut app.config.desktop, "B", Rect::new(0, 0, 260, 260));
        apply(
            &mut app.config.desktop,
            Command::MergeSpaces {
                source: b,
                target: a,
                index: 1,
            },
        );
        apply(&mut app.config.desktop, Command::SelectTab { id: a });
        assert_eq!(app.next_tab_member(a, true), Some(b));
        assert_eq!(app.next_tab_member(a, false), Some(b));
        assert_eq!(app.next_tab_member(b, true), Some(a));

        // Paginated ungrouped space wraps across pages.
        let paged = create_space(
            &mut app.config.desktop,
            "Paged",
            Rect::new(300, 0, 240, 220),
        );
        apply(&mut app.config.desktop, Command::KeepSize { id: paged });
        for i in 0..16 {
            add_item(
                &mut app.config.desktop,
                paged,
                &format!("C:/missing/item{i}.txt"),
            );
        }
        apply(
            &mut app.config.desktop,
            Command::SetSpaceTabs {
                id: paged,
                tabs: TabSettings {
                    enabled: true,
                    size: 28,
                    orientation: TabOrientation::Top,
                    ..TabSettings::default()
                },
            },
        );
        let page_count = app.space_page_info(paged).unwrap().page_count;
        assert!(page_count > 1);
        assert_eq!(app.next_paginated_page(paged, true), Some(1));
        assert_eq!(app.next_paginated_page(paged, false), Some(page_count - 1));
    }

    #[test]
    fn focus_hotkey_returns_to_last_space_or_first_reading_order_space() {
        let mut app = test_app();
        let second = create_space(&mut app.config.desktop, "B", Rect::new(400, 40, 200, 200));
        let first = create_space(&mut app.config.desktop, "A", Rect::new(40, 40, 200, 200));

        assert_eq!(app.focus_hotkey_target(), Some(Surface::Space(first)));
        app.selection.enter_keyboard(Surface::Space(second));
        app.selection.clear();
        assert_eq!(
            app.focus_hotkey_target(),
            Some(Surface::Space(second)),
            "returns to last focused visible space"
        );
        app.selection.forget_space(second);
        assert_eq!(app.focus_hotkey_target(), Some(Surface::Space(first)));
    }

    #[test]
    fn escape_clears_items_first_then_releases_space_focus_and_focus_ring() {
        let mut app = test_app();
        let id = create_space(&mut app.config.desktop, "Work", Rect::new(40, 40, 240, 200));
        let item = add_item(&mut app.config.desktop, id, "C:/missing/a.txt");

        app.selection.enter_keyboard(Surface::Space(id));
        app.selection.select_only(Surface::Space(id), item);
        assert!(app.view_for(Surface::Space(id)).keyboard_focused);

        // First Escape clears selected items while keeping keyboard focus on the space.
        assert_eq!(
            app.escape_selection_step(),
            EscapeStep::ClearedItems {
                surface: Some(Surface::Space(id)),
                spaces: Vec::new(),
            }
        );
        assert!(app.selection.items.is_empty());
        assert_eq!(app.selection.surface, Some(Surface::Space(id)));
        assert!(app.selection.keyboard_focus);
        assert!(app.view_for(Surface::Space(id)).keyboard_focused);

        // Second Escape releases surface focus and clears the focus ring.
        assert_eq!(app.escape_selection_step(), EscapeStep::ClearSurface);
        assert_eq!(app.selection.take(), Some(Surface::Space(id)));
        assert_eq!(app.selection.surface, None);
        assert!(!app.selection.keyboard_focus);
        assert!(!app.view_for(Surface::Space(id)).keyboard_focused);
    }

    #[test]
    fn pointer_enter_clears_keyboard_focus_and_privacy_reveals_on_keyboard_focus() {
        let mut app = test_app();
        let id = create_space(
            &mut app.config.desktop,
            "Secret",
            Rect::new(40, 40, 240, 200),
        );
        apply(
            &mut app.config.desktop,
            Command::SetSpacePrivacy { id, on: true },
        );
        app.selection.enter_keyboard(Surface::Space(id));
        assert!(app.view_for(Surface::Space(id)).keyboard_focused);

        // Pointer click on the same space removes the keyboard focus ring.
        assert_eq!(
            app.selection.enter(Surface::Space(id)),
            Some(Surface::Space(id))
        );
        assert!(!app.view_for(Surface::Space(id)).keyboard_focused);
    }
}
