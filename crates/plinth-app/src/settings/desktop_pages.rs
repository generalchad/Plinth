//! The Pages settings page (ROADMAP F-12, D40): create, rename, switch, and
//! delete named desktop pages per monitor. Actions take effect immediately and
//! are undoable (except switching pages).

use plinth_config::PageTransition;
use plinth_core::{
    DEFAULT_PAGE_NAME, MAX_PAGES_PER_MONITOR, MonitorId, MonitorInfo, Page, PageId, clamp_page_name,
};

use super::ids::field;
use super::setting::{Control, Env, Setting};
use super::*;

const PAGE_TRANSITIONS: [(PageTransition, &str); 3] = [
    (PageTransition::Instant, "Instant"),
    (PageTransition::Fade, "Fade"),
    (PageTransition::Fly, "Fly"),
];

pub(super) const PAGE_SWITCHING_SETTINGS: &[Setting<Config>] = &[
    Setting {
        id: field::PAGE_TRANSITION,
        label: "Page transition",
        effect: FieldEffect::Pending,
        enabled: |_, _| true,
        control: Control::Choice {
            options: || labels(&PAGE_TRANSITIONS),
            get: |config, _| index_of(&PAGE_TRANSITIONS, config.window.page_transition),
            set: |config, index, _| config.window.page_transition = PAGE_TRANSITIONS[index].0,
        },
    },
    Setting {
        id: field::PAGE_SWIPE_GESTURE,
        label: "Switch pages with empty-desktop swipe or tilt",
        effect: FieldEffect::Pending,
        enabled: |_, _| true,
        control: Control::Toggle {
            get: |config, _| config.window.page_swipe_gesture,
            set: |config, on, _| config.window.page_swipe_gesture = on,
        },
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageButton {
    Save,
    Switch,
    Delete,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct PageEditor {
    monitor: Option<MonitorId>,
    selected: Option<PageId>,
    name: String,
}

impl PageEditor {
    fn monitor_buckets(
        config: &Config,
        monitors: &[MonitorInfo],
    ) -> Vec<(Option<MonitorId>, String)> {
        let mut buckets: Vec<(Option<MonitorId>, String)> = monitors
            .iter()
            .enumerate()
            .map(|(index, monitor)| (Some(monitor.id.clone()), monitor.display_label(index)))
            .collect();
        for page in config.desktop.pages() {
            if !buckets.iter().any(|(mon, _)| mon == &page.monitor) {
                let label = match page.monitor {
                    Some(_) => "Disconnected monitor".to_owned(),
                    None => "Default".to_owned(),
                };
                buckets.push((page.monitor.clone(), label));
            }
        }
        if buckets.is_empty() {
            buckets.push((None, "Default".to_owned()));
        }
        buckets
    }

    fn resolved_monitor(&self, config: &Config, monitors: &[MonitorInfo]) -> Option<MonitorId> {
        let buckets = Self::monitor_buckets(config, monitors);
        if buckets.iter().any(|(mon, _)| mon == &self.monitor) {
            return self.monitor.clone();
        }
        buckets.into_iter().next().and_then(|(mon, _)| mon)
    }

    fn selected_page<'a>(
        &self,
        config: &'a Config,
        monitor: Option<&MonitorId>,
    ) -> Option<&'a Page> {
        let id = self.selected?;
        config
            .desktop
            .pages_for_monitor(monitor)
            .into_iter()
            .find(|page| page.id == id)
    }

    pub(super) fn edit(
        &mut self,
        config: &Config,
        monitors: &[MonitorInfo],
        id: u32,
        value: &FieldValue,
    ) -> bool {
        match (id, value) {
            (field::PAGES_MONITOR, FieldValue::Choice(index)) => {
                let buckets = Self::monitor_buckets(config, monitors);
                if let Some((monitor, _)) = buckets.get(*index) {
                    self.monitor = monitor.clone();
                    self.selected = None;
                    self.name.clear();
                }
            }
            (field::PAGES_LIST, FieldValue::Choice(0)) => {
                self.selected = None;
                self.name.clear();
            }
            (field::PAGES_LIST, FieldValue::Choice(row)) => {
                let monitor = self.resolved_monitor(config, monitors);
                let pages = config.desktop.pages_for_monitor(monitor.as_ref());
                if let Some(page) = pages.get(row - 1) {
                    self.monitor = monitor;
                    self.selected = Some(page.id);
                    self.name = page.name.clone();
                }
            }
            (field::PAGES_NAME, FieldValue::Text(text)) => self.name.clone_from(text),
            _ => return false,
        }
        true
    }

    pub(super) fn select_page(&mut self, config: &Config, id: PageId) {
        if let Some(page) = config.desktop.page(id) {
            self.monitor = page.monitor.clone();
            self.selected = Some(page.id);
            self.name = page.name.clone();
        }
    }

    pub(super) fn clear_selection(&mut self) {
        self.selected = None;
        self.name.clear();
    }

    pub(super) fn target(
        &self,
        config: &Config,
        monitors: &[MonitorInfo],
    ) -> (Option<MonitorId>, Option<PageId>, String) {
        let monitor = self.resolved_monitor(config, monitors);
        let selected = self
            .selected_page(config, monitor.as_ref())
            .map(|page| page.id);
        (monitor, selected, self.name.clone())
    }
}

pub(super) fn page(config: &Config, session: &Session, env: &Env) -> SettingsPage {
    let edit = &session.page_editor;
    let buckets = PageEditor::monitor_buckets(config, &session.monitors);
    let monitor = edit.resolved_monitor(config, &session.monitors);
    let monitor_index = buckets
        .iter()
        .position(|(mon, _)| mon == &monitor)
        .unwrap_or(0);
    let monitor_labels: Vec<&str> = buckets.iter().map(|(_, label)| label.as_str()).collect();

    let pages = config.desktop.pages_for_monitor(monitor.as_ref());
    let selected_page = edit.selected_page(config, monitor.as_ref());
    let selected_row = selected_page
        .and_then(|sel| pages.iter().position(|page| page.id == sel.id))
        .map_or(0, |index| index + 1);

    let mut list = vec!["Add a new page".to_owned()];
    list.extend(pages.iter().map(|page| {
        if page.active {
            format!("{} (Active)", page.name)
        } else {
            page.name.clone()
        }
    }));
    let list_refs: Vec<&str> = list.iter().map(String::as_str).collect();

    let valid_name = clamp_page_name(&edit.name);
    let can_add = pages.len() < MAX_PAGES_PER_MONITOR
        && (!pages.is_empty() || pages.len() + 1 < MAX_PAGES_PER_MONITOR);
    let save_enabled = !env.desktop_locked
        && match selected_page {
            Some(page) => valid_name.as_deref().is_some_and(|name| name != page.name),
            None => valid_name.is_some() && can_add,
        };
    let switch_enabled = selected_page.is_some_and(|page| !page.active);
    let delete_enabled = !env.desktop_locked && selected_page.is_some() && pages.len() > 1;
    let save_label = if selected_page.is_some() {
        "Rename page"
    } else {
        "Add page"
    };
    let note = if pages.is_empty() {
        format!(
            "Adding your first named page creates \u{201C}{DEFAULT_PAGE_NAME}\u{201D} for existing spaces and takes effect right away."
        )
    } else if selected_page.is_some() && pages.len() <= 1 {
        "A monitor must keep at least one page. Changes take effect right away.".to_owned()
    } else {
        "Pages are per monitor. Creating, renaming, switching, and deleting take effect right away."
            .to_owned()
    };

    let mut fields = vec![
        Field::heading(field::PAGES_HEADING, "Desktop pages"),
        Field::choice(
            field::PAGES_MONITOR,
            "Monitor",
            &monitor_labels,
            monitor_index,
        )
        .enabled(buckets.len() > 1),
        Field::choice(field::PAGES_LIST, "Page", &list_refs, selected_row),
        Field::text(field::PAGES_NAME, "Name", &edit.name).enabled(!env.desktop_locked),
        Field::button(field::PAGES_SAVE, "", save_label).enabled(save_enabled),
        Field::button(field::PAGES_SWITCH, "", "Switch to page").enabled(switch_enabled),
        Field::button(field::PAGES_DELETE, "", "Delete page").enabled(delete_enabled),
        Field::note(field::PAGES_NOTE, note),
        Field::heading(field::PAGES_SWITCHING_HEADING, "Switching"),
    ];
    fields.extend(
        PAGE_SWITCHING_SETTINGS
            .iter()
            .map(|row| row.field(config, env)),
    );
    fields.push(Field::note(
        field::PAGES_SWITCHING_NOTE,
        "Fade and Fly follow Windows\u{2019} \u{201C}Animation effects\u{201D} setting. Swipe uses middle-drag or Alt+drag on empty space, and tilt uses the horizontal wheel.",
    ));
    SettingsPage {
        title: "Pages".into(),
        fields,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use plinth_core::Rect;

    fn monitor(id: &str, name: &str, x: i32, primary: bool) -> MonitorInfo {
        MonitorInfo {
            id: MonitorId::new(id),
            name: name.into(),
            device_name: format!(r"\\.\DISPLAY-{id}"),
            rect: Rect::new(x, 0, 1920, 1080),
            work: Rect::new(x, 0, 1920, 1040),
            dpi: 96,
            primary,
        }
    }

    fn field_enabled(built: &SettingsPage, id: u32) -> bool {
        built
            .fields
            .iter()
            .find(|field| field.id == id)
            .expect("field present")
            .enabled
    }

    #[test]
    fn page_editor_tracks_monitor_selection_and_button_enablement() {
        let mut config = Config::new();
        let monitors = vec![
            monitor("mon-a", "Primary", 0, true),
            monitor("mon-b", "Side", 1920, false),
        ];
        fixtures::apply(
            &mut config.desktop,
            Command::CreatePage {
                monitor: Some(monitors[0].id.clone()),
                name: "Work".into(),
            },
        );
        fixtures::apply(
            &mut config.desktop,
            Command::CreatePage {
                monitor: Some(monitors[0].id.clone()),
                name: "Gaming".into(),
            },
        );
        let gaming = config.desktop.pages()[1].id;

        let mut session = Session::new(&config);
        session.monitors = monitors.clone();
        let env = Env::default();

        // New-page mode requires a non-empty name.
        let built = page(&config, &session, &env);
        assert!(!field_enabled(&built, field::PAGES_SAVE));
        assert!(!field_enabled(&built, field::PAGES_SWITCH));
        assert!(!field_enabled(&built, field::PAGES_DELETE));
        assert!(field_enabled(&built, field::PAGES_MONITOR));

        assert!(session.page_editor.edit(
            &config,
            &monitors,
            field::PAGES_NAME,
            &FieldValue::Text("Media".into())
        ));
        let built = page(&config, &session, &env);
        assert!(field_enabled(&built, field::PAGES_SAVE));

        // Selecting the inactive page enables Switch and Delete; Rename waits for a change.
        assert!(session.page_editor.edit(
            &config,
            &monitors,
            field::PAGES_LIST,
            &FieldValue::Choice(2)
        ));
        assert_eq!(
            session.page_editor.target(&config, &monitors),
            (
                Some(monitors[0].id.clone()),
                Some(gaming),
                "Gaming".to_owned()
            )
        );
        let built = page(&config, &session, &env);
        assert!(!field_enabled(&built, field::PAGES_SAVE));
        assert!(field_enabled(&built, field::PAGES_SWITCH));
        assert!(field_enabled(&built, field::PAGES_DELETE));

        // Desktop lock disables mutating controls while leaving Switch enabled.
        let locked = Env {
            desktop_locked: true,
            ..Env::default()
        };
        let built = page(&config, &session, &locked);
        assert!(!field_enabled(&built, field::PAGES_NAME));
        assert!(!field_enabled(&built, field::PAGES_SAVE));
        assert!(!field_enabled(&built, field::PAGES_DELETE));
        assert!(field_enabled(&built, field::PAGES_SWITCH));

        // Switching monitor clears the selected page and draft name.
        assert!(session.page_editor.edit(
            &config,
            &monitors,
            field::PAGES_MONITOR,
            &FieldValue::Choice(1)
        ));
        assert_eq!(
            session.page_editor.target(&config, &monitors),
            (Some(monitors[1].id.clone()), None, String::new())
        );
    }

    #[test]
    fn switching_rows_show_back_what_they_apply() {
        crate::settings::setting::check_rows_show_back_what_they_apply(
            PAGE_SWITCHING_SETTINGS,
            Config::new,
            &Env::default(),
        );
    }
}
