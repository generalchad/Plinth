//! Commands that create, rename, delete, and switch named desktop pages and
//! assign or pin spaces (ROADMAP F-12, D40).

use super::CommandOutcome;
use crate::desktop::Desktop;
use crate::id::{PageId, SpaceId};
use crate::monitor::MonitorId;
use crate::page::{MAX_PAGES_PER_MONITOR, Page, clamp_page_name};

impl Desktop {
    pub(super) fn apply_create_page(
        &mut self,
        monitor: Option<MonitorId>,
        name: String,
    ) -> CommandOutcome {
        let Some(name) = clamp_page_name(&name) else {
            return CommandOutcome::Rejected;
        };
        let monitor = match monitor {
            Some(raw) => match raw.clamped() {
                Some(clamped) => Some(clamped),
                None => return CommandOutcome::Rejected,
            },
            None => None,
        };
        let existing = self.pages_for_monitor(monitor.as_ref());
        if existing.len() >= MAX_PAGES_PER_MONITOR {
            return CommandOutcome::Rejected;
        }
        let active = existing.is_empty();
        let id = self.take_page_id();
        self.pages.push(Page {
            id,
            name,
            monitor,
            active,
        });
        CommandOutcome::Applied
    }

    pub(super) fn apply_rename_page(&mut self, id: PageId, name: String) -> CommandOutcome {
        let Some(position) = self.pages.iter().position(|page| page.id == id) else {
            return CommandOutcome::NotFound;
        };
        let Some(name) = clamp_page_name(&name) else {
            return CommandOutcome::Rejected;
        };
        self.pages[position].name = name;
        CommandOutcome::Applied
    }

    pub(super) fn apply_delete_page(&mut self, id: PageId) -> CommandOutcome {
        let Some(remove_idx) = self.pages.iter().position(|page| page.id == id) else {
            return CommandOutcome::NotFound;
        };
        let monitor = self.pages[remove_idx].monitor.clone();
        let was_active = self.pages[remove_idx].active;
        let same_monitor: Vec<PageId> = self
            .pages
            .iter()
            .filter(|page| page.monitor == monitor)
            .map(|page| page.id)
            .collect();
        if same_monitor.len() <= 1 {
            return CommandOutcome::Rejected;
        }
        let pos_in_monitor = same_monitor
            .iter()
            .position(|&pid| pid == id)
            .expect("page is in its own monitor list");
        let fallback_id = same_monitor
            .get(pos_in_monitor + 1)
            .or_else(|| {
                pos_in_monitor
                    .checked_sub(1)
                    .and_then(|before| same_monitor.get(before))
            })
            .copied()
            .expect("monitor has at least two pages");

        self.pages.remove(remove_idx);
        if was_active {
            for page in &mut self.pages {
                if page.monitor == monitor {
                    page.active = page.id == fallback_id;
                }
            }
        }
        for space in &mut self.spaces {
            if space.page == Some(id) {
                space.page = Some(fallback_id);
            }
        }
        CommandOutcome::Applied
    }

    pub(super) fn apply_switch_page(&mut self, id: PageId) -> CommandOutcome {
        let Some(monitor) = self.page(id).map(|page| page.monitor.clone()) else {
            return CommandOutcome::NotFound;
        };
        for page in &mut self.pages {
            if page.monitor == monitor {
                page.active = page.id == id;
            }
        }
        CommandOutcome::Applied
    }

    pub(super) fn apply_move_space_to_page(
        &mut self,
        id: SpaceId,
        page_id: PageId,
    ) -> CommandOutcome {
        let Some(target_page) = self.page(page_id) else {
            return CommandOutcome::NotFound;
        };
        let target_monitor = target_page.monitor.clone();
        self.with_space(id, |space| {
            if space.locked || space.monitor != target_monitor {
                return CommandOutcome::Rejected;
            }
            space.page = Some(page_id);
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_set_space_pinned(&mut self, id: SpaceId, pinned: bool) -> CommandOutcome {
        self.with_space(id, |space| {
            space.pinned = pinned;
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_restore_pages(&mut self, pages: Vec<Page>) -> CommandOutcome {
        for page in &pages {
            self.page_high_water.0 = self.page_high_water.0.max(page.id.0);
        }
        self.pages = pages;
        self.repair_pages();
        CommandOutcome::Applied
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Command;
    use crate::geometry::{Point, Rect, Size};
    use crate::icon::SpaceIcon;
    use crate::monitor::MonitorInfo;
    use crate::view::SpaceView;

    fn bounds() -> Rect {
        Rect::new(0, 0, 1920, 1080)
    }

    fn monitor(id: &str, x: i32, primary: bool) -> MonitorInfo {
        MonitorInfo {
            id: MonitorId::new(id),
            name: id.into(),
            device_name: format!(r"\\.\DISPLAY-{id}"),
            rect: Rect::new(x, 0, 1920, 1080),
            work: Rect::new(x, 0, 1920, 1040),
            dpi: 96,
            primary,
        }
    }

    #[test]
    fn create_page_activates_first_validates_name_and_monitor_and_enforces_cap() {
        let mut desktop = Desktop::new();
        let mon = MonitorId::new("mon-a");

        assert_eq!(
            desktop.apply(
                Command::CreatePage {
                    monitor: Some(mon.clone()),
                    name: "  \n\t ".into(),
                },
                bounds()
            ),
            CommandOutcome::Rejected
        );
        assert_eq!(
            desktop.apply(
                Command::CreatePage {
                    monitor: Some(MonitorId::new("   ")),
                    name: "Bad".into(),
                },
                bounds()
            ),
            CommandOutcome::Rejected
        );

        assert_eq!(
            desktop.apply(
                Command::CreatePage {
                    monitor: Some(mon.clone()),
                    name: "Work".into(),
                },
                bounds()
            ),
            CommandOutcome::Applied
        );
        assert_eq!(
            desktop.apply(
                Command::CreatePage {
                    monitor: Some(mon.clone()),
                    name: "Gaming".into(),
                },
                bounds()
            ),
            CommandOutcome::Applied
        );
        assert_eq!(desktop.pages_for_monitor(Some(&mon)).len(), 2);
        assert_eq!(desktop.active_page_for(Some(&mon)), Some(PageId(1)));
        assert!(desktop.page(PageId(1)).unwrap().active);
        assert!(!desktop.page(PageId(2)).unwrap().active);

        for i in 2..MAX_PAGES_PER_MONITOR {
            assert_eq!(
                desktop.apply(
                    Command::CreatePage {
                        monitor: Some(mon.clone()),
                        name: format!("Page {i}"),
                    },
                    bounds()
                ),
                CommandOutcome::Applied
            );
        }
        assert_eq!(
            desktop.apply(
                Command::CreatePage {
                    monitor: Some(mon.clone()),
                    name: "Overflow".into(),
                },
                bounds()
            ),
            CommandOutcome::Rejected
        );
    }

    #[test]
    fn rename_page_handles_applied_not_found_and_rejected() {
        let mut desktop = Desktop::new();
        desktop.apply(
            Command::CreatePage {
                monitor: None,
                name: "Work".into(),
            },
            bounds(),
        );
        assert_eq!(
            desktop.apply(
                Command::RenamePage {
                    id: PageId(99),
                    name: "Other".into(),
                },
                bounds()
            ),
            CommandOutcome::NotFound
        );
        assert_eq!(
            desktop.apply(
                Command::RenamePage {
                    id: PageId(1),
                    name: "   ".into(),
                },
                bounds()
            ),
            CommandOutcome::Rejected
        );
        assert_eq!(
            desktop.apply(
                Command::RenamePage {
                    id: PageId(1),
                    name: "  Deep Work \x07".into(),
                },
                bounds()
            ),
            CommandOutcome::Applied
        );
        assert_eq!(desktop.page(PageId(1)).unwrap().name, "Deep Work");
    }

    #[test]
    fn delete_page_rejects_sole_page_and_reassigns_spaces_and_active_flag() {
        let mut desktop = Desktop::new();
        for name in ["Work", "Gaming", "Media"] {
            desktop.apply(
                Command::CreatePage {
                    monitor: None,
                    name: name.into(),
                },
                bounds(),
            );
        }
        assert_eq!(
            desktop.apply(Command::DeletePage { id: PageId(99) }, bounds()),
            CommandOutcome::NotFound
        );

        let s = desktop.add_space("Game", Rect::new(0, 0, 200, 150));
        desktop.space_mut(s).unwrap().page = Some(PageId(2));
        desktop.apply(Command::SwitchPage { id: PageId(2) }, bounds());

        // Deleting active middle page switches to the next page (Media, id 3).
        assert_eq!(
            desktop.apply(Command::DeletePage { id: PageId(2) }, bounds()),
            CommandOutcome::Applied
        );
        assert_eq!(desktop.active_page_for(None), Some(PageId(3)));
        assert_eq!(desktop.space(s).unwrap().page(), Some(PageId(3)));

        // Deleting active last page switches to the previous page (Work, id 1).
        assert_eq!(
            desktop.apply(Command::DeletePage { id: PageId(3) }, bounds()),
            CommandOutcome::Applied
        );
        assert_eq!(desktop.active_page_for(None), Some(PageId(1)));
        assert_eq!(desktop.space(s).unwrap().page(), Some(PageId(1)));

        // Deleting the sole remaining page is rejected.
        assert_eq!(
            desktop.apply(Command::DeletePage { id: PageId(1) }, bounds()),
            CommandOutcome::Rejected
        );
    }

    #[test]
    fn switch_page_works_per_monitor_and_under_desktop_lock() {
        let mut desktop = Desktop::new();
        let a = MonitorId::new("mon-a");
        let b = MonitorId::new("mon-b");
        desktop.apply(
            Command::CreatePage {
                monitor: Some(a.clone()),
                name: "A1".into(),
            },
            bounds(),
        );
        desktop.apply(
            Command::CreatePage {
                monitor: Some(a.clone()),
                name: "A2".into(),
            },
            bounds(),
        );
        desktop.apply(
            Command::CreatePage {
                monitor: Some(b.clone()),
                name: "B1".into(),
            },
            bounds(),
        );
        desktop.apply(Command::SetDesktopLocked { on: true }, bounds());

        assert_eq!(
            desktop.apply(Command::SwitchPage { id: PageId(2) }, bounds()),
            CommandOutcome::Applied
        );
        assert_eq!(desktop.active_page_for(Some(&a)), Some(PageId(2)));
        assert_eq!(desktop.active_page_for(Some(&b)), Some(PageId(3)));
        assert_eq!(
            desktop.apply(Command::SwitchPage { id: PageId(99) }, bounds()),
            CommandOutcome::NotFound
        );

        // Mutating page commands are refused while the desktop is locked.
        assert_eq!(
            desktop.apply(
                Command::CreatePage {
                    monitor: Some(a.clone()),
                    name: "Blocked".into(),
                },
                bounds()
            ),
            CommandOutcome::Rejected
        );
        assert_eq!(
            desktop.apply(
                Command::RenamePage {
                    id: PageId(1),
                    name: "Blocked".into(),
                },
                bounds()
            ),
            CommandOutcome::Rejected
        );
        assert_eq!(
            desktop.apply(Command::DeletePage { id: PageId(1) }, bounds()),
            CommandOutcome::Rejected
        );
    }

    #[test]
    fn move_space_to_page_and_pin_respect_locks_monitors_and_tab_groups() {
        let mut desktop = Desktop::new();
        let a = MonitorId::new("mon-a");
        let b = MonitorId::new("mon-b");
        desktop.apply(
            Command::CreatePage {
                monitor: Some(a.clone()),
                name: "Work".into(),
            },
            bounds(),
        );
        desktop.apply(
            Command::CreatePage {
                monitor: Some(a.clone()),
                name: "Gaming".into(),
            },
            bounds(),
        );
        desktop.apply(
            Command::CreatePage {
                monitor: Some(b.clone()),
                name: "Other".into(),
            },
            bounds(),
        );

        let s1 = desktop.add_space("One", Rect::new(0, 0, 200, 150));
        let s2 = desktop.add_space("Two", Rect::new(300, 0, 200, 150));
        desktop.space_mut(s1).unwrap().monitor = Some(a.clone());
        desktop.space_mut(s2).unwrap().monitor = Some(a.clone());
        desktop.apply(
            Command::MergeSpaces {
                source: s2,
                target: s1,
                index: 1,
            },
            bounds(),
        );

        assert_eq!(
            desktop.apply(
                Command::MoveSpaceToPage {
                    id: s1,
                    page: PageId(99),
                },
                bounds()
            ),
            CommandOutcome::NotFound
        );
        assert_eq!(
            desktop.apply(
                Command::MoveSpaceToPage {
                    id: SpaceId(99),
                    page: PageId(2),
                },
                bounds()
            ),
            CommandOutcome::NotFound
        );
        assert_eq!(
            desktop.apply(
                Command::MoveSpaceToPage {
                    id: s1,
                    page: PageId(3),
                },
                bounds()
            ),
            CommandOutcome::Rejected
        );
        assert_eq!(
            desktop.apply(
                Command::MoveSpaceToPage {
                    id: s1,
                    page: PageId(2),
                },
                bounds()
            ),
            CommandOutcome::Applied
        );
        assert_eq!(desktop.space(s1).unwrap().page(), Some(PageId(2)));
        assert_eq!(desktop.space(s2).unwrap().page(), Some(PageId(2)));

        assert_eq!(
            desktop.apply(
                Command::SetSpacePinned {
                    id: s1,
                    pinned: true,
                },
                bounds()
            ),
            CommandOutcome::Applied
        );
        assert!(desktop.space(s1).unwrap().pinned());
        assert!(desktop.space(s2).unwrap().pinned());
        assert!(desktop.is_space_on_active_page(s1));

        desktop.apply(Command::ToggleLock { id: s1 }, bounds());
        assert_eq!(
            desktop.apply(
                Command::MoveSpaceToPage {
                    id: s1,
                    page: PageId(1),
                },
                bounds()
            ),
            CommandOutcome::Rejected
        );
    }

    #[test]
    fn space_at_and_snap_all_ignore_inactive_page_spaces_and_keep_pinned() {
        let mut desktop = Desktop::new();
        desktop.apply(
            Command::CreatePage {
                monitor: None,
                name: "Work".into(),
            },
            bounds(),
        );
        desktop.apply(
            Command::CreatePage {
                monitor: None,
                name: "Gaming".into(),
            },
            bounds(),
        );
        let work_rect = Rect::new(100, 100, 240, 160);
        let work = desktop.add_space("WorkSpace", work_rect);
        let game = desktop.add_space("GameSpace", work_rect);
        let pinned = desktop.add_space("Pinned", Rect::new(500, 100, 240, 160));
        desktop.space_mut(work).unwrap().page = Some(PageId(1));
        desktop.space_mut(game).unwrap().page = Some(PageId(2));
        desktop.space_mut(pinned).unwrap().page = Some(PageId(2));
        desktop.space_mut(pinned).unwrap().pinned = true;

        assert_eq!(desktop.space_at(work_rect.center()), Some(work));
        desktop.apply(Command::SwitchPage { id: PageId(2) }, bounds());
        assert_eq!(desktop.space_at(work_rect.center()), Some(game));
        assert_eq!(
            desktop.space_at(Rect::new(500, 100, 240, 160).center()),
            Some(pinned)
        );

        // SnapAll does not move the inactive-page space even though its rect overlaps.
        let inactive_before = desktop.space(work).unwrap().rect();
        let expected_game = crate::layout::snap_rect(work_rect, desktop.layout.snap);
        desktop.apply(Command::SwitchPage { id: PageId(2) }, bounds());
        desktop.apply(Command::SnapAll, bounds());
        assert_eq!(desktop.space(work).unwrap().rect(), inactive_before);
        assert_eq!(desktop.space(game).unwrap().rect(), expected_game);
    }

    #[test]
    fn create_space_and_set_space_monitor_follow_active_page() {
        let mut desktop = Desktop::new();
        let monitors = vec![monitor("mon-a", 0, true), monitor("mon-b", 1920, false)];
        desktop.apply(
            Command::CreatePage {
                monitor: None,
                name: "Unassigned".into(),
            },
            bounds(),
        );
        desktop.apply(
            Command::CreatePage {
                monitor: Some(monitors[1].id.clone()),
                name: "B1".into(),
            },
            bounds(),
        );
        desktop.apply(
            Command::CreatePage {
                monitor: Some(monitors[1].id.clone()),
                name: "B2".into(),
            },
            bounds(),
        );
        desktop.apply(Command::SwitchPage { id: PageId(3) }, bounds());

        desktop.apply(
            Command::CreateSpace {
                title: "New".into(),
                at: Point::new(100, 100),
                size: Size::new(240, 120),
                locked: false,
                icon: SpaceIcon::None,
                view: SpaceView::default(),
            },
            bounds(),
        );
        let id = desktop.spaces()[0].id;
        assert_eq!(desktop.space(id).unwrap().page(), Some(PageId(1)));

        assert_eq!(
            desktop.apply(
                Command::SetSpaceMonitor {
                    id,
                    monitor: Some(monitors[1].id.clone()),
                    monitors: monitors.clone(),
                },
                Rect::new(0, 0, 3840, 1080),
            ),
            CommandOutcome::Applied
        );
        assert_eq!(desktop.space(id).unwrap().page(), Some(PageId(3)));
    }

    #[test]
    fn restore_pages_preserves_high_water_and_repairs_invalid_references() {
        let mut desktop = Desktop::new();
        let mon = MonitorId::new("mon-a");
        desktop.apply(
            Command::CreateSpace {
                title: "Work".into(),
                at: Point::new(100, 100),
                size: Size::new(240, 120),
                locked: false,
                icon: SpaceIcon::None,
                view: SpaceView::default(),
            },
            bounds(),
        );
        let space = desktop.spaces()[0].id;
        desktop.space_mut(space).unwrap().monitor = Some(mon.clone());
        desktop.space_mut(space).unwrap().page = Some(PageId(99));

        assert_eq!(
            desktop.apply(
                Command::RestorePages {
                    pages: vec![
                        Page {
                            id: PageId(10),
                            name: "  Work  ".into(),
                            monitor: Some(mon.clone()),
                            active: false,
                        },
                        Page {
                            id: PageId(12),
                            name: "Gaming".into(),
                            monitor: Some(mon.clone()),
                            active: true,
                        },
                        Page {
                            id: PageId(10),
                            name: "Dup".into(),
                            monitor: Some(mon.clone()),
                            active: false,
                        },
                        Page {
                            id: PageId(0),
                            name: "Zero".into(),
                            monitor: Some(mon.clone()),
                            active: false,
                        },
                    ],
                },
                bounds()
            ),
            CommandOutcome::Applied
        );
        assert_eq!(desktop.pages().len(), 2);
        assert_eq!(desktop.pages()[0].name, "Work");
        assert_eq!(desktop.active_page_for(Some(&mon)), Some(PageId(12)));
        assert_eq!(desktop.next_page_id(), PageId(13));
        assert_eq!(desktop.space(space).unwrap().page(), None);
        assert_eq!(desktop.effective_page_of(space), Some(PageId(10)));
    }
}
