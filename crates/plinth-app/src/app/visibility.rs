//! `App` visibility: showing and hiding spaces, the desktop entry, and
//! start-with-Windows.

use std::time::{Duration, Instant};

use plinth_core::animation::Kind;
use plinth_core::geometry::Point;
use plinth_core::{Command, Desktop, Space, SpaceId};
use plinth_platform::{
    DesktopVerb, Event, MenuEntry, SpaceEvent, Ui, Way, set_desktop_verbs, set_start_with_windows,
};

use super::effect::Effect;
use super::menus::menu_item;
use super::{App, MenuId, Surface};

pub(super) fn is_desktop_activity(event: &Event) -> bool {
    match event {
        Event::Space { event, .. } => !matches!(
            event,
            SpaceEvent::MouseLeave | SpaceEvent::CaptureLost | SpaceEvent::DpiChanged { .. }
        ),
        Event::DesktopActivity
        | Event::DesktopDoubleClicked
        | Event::DesktopLasso { .. }
        | Event::PointerDownOutside { on_desktop: true }
        | Event::EditKey(_)
        | Event::DeleteSelection
        | Event::Clipboard(_)
        | Event::RenameSelection
        | Event::ShowProperties
        | Event::SelectionKey(_)
        | Event::SelectAll
        | Event::Typed(_)
        | Event::Navigate(_)
        | Event::Zoom(_)
        | Event::PageBar(_)
        | Event::Overview(_)
        | Event::DesktopPageTilt { .. } => true,
        _ => false,
    }
}

pub(crate) fn tray_tooltip(desktop: &Desktop) -> String {
    let spaces = desktop.spaces().len();
    let items = desktop.space_item_count();
    let space_word = if spaces == 1 { "space" } else { "spaces" };
    let item_word = if items == 1 { "item" } else { "items" };
    format!("Plinth \u{2014} {spaces} {space_word}, {items} {item_word}")
}

/// How Plinth is hiding surfaces (ROADMAP D9, D35).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum HideMode {
    #[default]
    None,
    /// "Hide spaces" (D9): hides every space; desktop icons stay visible.
    SpacesOnly,
    /// Quick-hide (D35): hides spaces without `never_hide`, and hides loose
    /// desktop icons unless `keep_loose_icons_visible` is set.
    QuickHide,
}

/// What spaces and loose desktop icons should be visible now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct VisibilityPlan {
    pub(super) spaces_visible: bool,
    pub(super) keep_never_hide: bool,
    pub(super) hide_loose_icons: bool,
}

/// How often Plinth checks `user_is_presenting` while step-aside is enabled.
const PRESENTATION_POLL_MS: u32 = 2_000;
const AUTO_HIDE_TIMER_MIN_MS: u32 = 16;

fn duration_to_timer_ms(duration: Duration) -> u32 {
    duration
        .as_millis()
        .clamp(u128::from(AUTO_HIDE_TIMER_MIN_MS), u128::from(u32::MAX)) as u32
}

/// What the idle auto-hide scheduler should do next (ROADMAP F-11, D35).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AutoHideAction {
    /// Disabled or already hidden; clear any armed timer.
    Idle,
    /// Wait this many milliseconds before checking again.
    WaitMs(u32),
    /// Idle timeout elapsed; enter Quick-hide.
    Hide,
}

/// Pure session state for auto-hiding spaces and desktop icons after idle.
#[derive(Debug, Default)]
pub(super) struct AutoHideState {
    last_activity: Option<Instant>,
    auto_hidden: bool,
    menu_open: bool,
}

impl AutoHideState {
    pub(super) fn is_auto_hidden(&self) -> bool {
        self.auto_hidden
    }

    pub(super) fn mark_auto_hidden(&mut self) {
        self.auto_hidden = true;
    }

    pub(super) fn clear_auto_hidden(&mut self) {
        self.auto_hidden = false;
    }

    pub(super) fn set_menu_open(&mut self, open: bool) {
        self.menu_open = open;
    }

    pub(super) fn is_menu_open(&self) -> bool {
        self.menu_open
    }

    pub(super) fn touch(&mut self, now: Instant) {
        self.last_activity = Some(now);
    }

    pub(super) fn evaluate(
        &mut self,
        idle_secs: u16,
        hide_mode: HideMode,
        presenting_hidden: bool,
        paused: bool,
        now: Instant,
    ) -> AutoHideAction {
        if idle_secs == 0 || hide_mode != HideMode::None || presenting_hidden {
            return AutoHideAction::Idle;
        }
        let timeout = Duration::from_secs(u64::from(idle_secs));
        if paused {
            self.last_activity = Some(now);
            return AutoHideAction::WaitMs(duration_to_timer_ms(timeout));
        }
        let last = *self.last_activity.get_or_insert(now);
        let deadline = last + timeout;
        if now >= deadline {
            AutoHideAction::Hide
        } else {
            AutoHideAction::WaitMs(duration_to_timer_ms(
                deadline.saturating_duration_since(now),
            ))
        }
    }
}

/// Pure visibility plan from `hide_mode`, active `peeking`,
/// `presenting_hidden` (ROADMAP F-89), and the user's
/// `keep_loose_icons_visible` setting. Peek reveals spaces temporarily without
/// restoring desktop icons hidden by Quick-hide (D32, D35).
pub(super) fn visibility_plan(
    hide_mode: HideMode,
    peeking: bool,
    presenting_hidden: bool,
    keep_loose_icons_visible: bool,
) -> VisibilityPlan {
    let hide_loose_icons = hide_mode == HideMode::QuickHide && !keep_loose_icons_visible;
    if presenting_hidden && !peeking {
        return VisibilityPlan {
            spaces_visible: false,
            keep_never_hide: false,
            hide_loose_icons,
        };
    }
    VisibilityPlan {
        spaces_visible: peeking || hide_mode == HideMode::None,
        keep_never_hide: !peeking && hide_mode == HideMode::QuickHide,
        hide_loose_icons,
    }
}

/// Pure transition for presentation auto-hide (ROADMAP F-89).
pub(super) fn presentation_transition(
    enabled: bool,
    presenting: bool,
    was_hidden: bool,
) -> (bool, Option<Way>) {
    let now_hidden = enabled && presenting;
    if now_hidden == was_hidden {
        (now_hidden, None)
    } else if now_hidden {
        (true, Some(Way::Out))
    } else {
        (false, Some(Way::In))
    }
}

/// Next hide mode when Quick-hide is toggled (D35).
pub(super) fn toggle_quick_hide_mode(current: HideMode) -> HideMode {
    match current {
        HideMode::QuickHide => HideMode::None,
        HideMode::None | HideMode::SpacesOnly => HideMode::QuickHide,
    }
}

/// Why an active Peek session ended (D32).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PeekDismiss {
    Hotkey,
    Escape,
    OutsideClick,
    ItemOpen,
    DragOut,
    VisibilityChange,
    Shutdown,
}

/// What entering or leaving Peek asks the platform to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct PeekTransition {
    pub(super) animate_spaces: Option<Way>,
    pub(super) set_peek_zorder: Option<bool>,
}

/// Pure session state for the Peek overlay (D32).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct PeekState {
    active: bool,
    was_hidden: bool,
    promoted_zorder: bool,
}

impl PeekState {
    pub(super) fn is_active(&self) -> bool {
        self.active
    }

    pub(super) fn toggle(&mut self, hide_mode: HideMode, on_top: bool) -> PeekTransition {
        if self.active {
            return self.dismiss(PeekDismiss::Hotkey).unwrap_or_default();
        }
        let was_hidden = hide_mode != HideMode::None;
        self.active = true;
        self.was_hidden = was_hidden;
        self.promoted_zorder = !on_top;
        PeekTransition {
            animate_spaces: was_hidden.then_some(Way::In),
            set_peek_zorder: (!on_top).then_some(true),
        }
    }

    pub(super) fn dismiss(&mut self, reason: PeekDismiss) -> Option<PeekTransition> {
        if !self.active {
            return None;
        }
        let was_hidden = self.was_hidden;
        let promoted_zorder = self.promoted_zorder;
        *self = Self::default();
        Some(PeekTransition {
            animate_spaces: (was_hidden && reason != PeekDismiss::VisibilityChange)
                .then_some(Way::Out),
            set_peek_zorder: promoted_zorder.then_some(false),
        })
    }
}

impl App {
    pub(super) fn spaces_visible(&self) -> bool {
        self.hide_mode == HideMode::None
    }

    pub(super) fn is_quick_hidden(&self) -> bool {
        self.hide_mode == HideMode::QuickHide
    }

    pub(super) fn visibility_plan(&self) -> VisibilityPlan {
        visibility_plan(
            self.hide_mode,
            self.peek.is_active(),
            self.presenting_hidden,
            self.committed_window().keep_loose_icons_visible,
        )
    }

    /// Starts or stops the presentation-mode poll timer to match the saved
    /// `step_aside_while_presenting` setting (ROADMAP F-89).
    pub(super) fn sync_presentation_watch(&mut self, ui: &mut Ui) {
        if self.committed_window().step_aside_while_presenting {
            Self::set_timer(ui, super::Timer::PresentationCheck, PRESENTATION_POLL_MS);
            self.update_presentation_state(ui, plinth_platform::user_is_presenting());
        } else {
            Self::clear_timer(ui, super::Timer::PresentationCheck);
            self.update_presentation_state(ui, false);
        }
    }

    pub(super) fn on_presentation_timer(&mut self, ui: &mut Ui) {
        self.update_presentation_state(ui, plinth_platform::user_is_presenting());
    }

    fn update_presentation_state(&mut self, ui: &mut Ui, presenting: bool) {
        let (next, way) = presentation_transition(
            self.committed_window().step_aside_while_presenting,
            presenting,
            self.presenting_hidden,
        );
        let changed = self.presenting_hidden != next;
        let before = self.visibility_plan();
        self.presenting_hidden = next;
        let after = self.visibility_plan();
        if let Some(way) = way
            && (before.spaces_visible, before.keep_never_hide)
                != (after.spaces_visible, after.keep_never_hide)
        {
            if way == Way::Out {
                self.dismiss_info_tip(ui);
                self.clear_hidden_interaction(ui);
            }
            self.apply_space_visibility(ui, way);
            tracing::info!(
                presenting = next,
                "stepped spaces aside for presentation state"
            );
        }
        if changed {
            let now = Instant::now();
            if !next {
                self.auto_hide.touch(now);
            }
            self.arm_auto_hide_timer(ui, now);
        }
    }

    pub(super) fn auto_hide_paused(&self) -> bool {
        self.auto_hide.is_menu_open()
            || self.edit.is_active()
            || self.filter.is_focused()
            || self.find.is_open()
            || !matches!(self.pointer.drag, super::drag::Drag::None)
            || self.pointer.right_press.is_some()
            || self.settings_ui.is_open()
            || self.peek.is_active()
    }

    pub(super) fn note_desktop_activity(&mut self, now: Instant) {
        self.auto_hide.touch(now);
    }

    /// Starts, restarts, or clears the idle auto-hide timer to match the
    /// committed `auto_hide_idle_secs` setting (ROADMAP F-11, D35).
    pub(super) fn sync_auto_hide_watch(&mut self, ui: &mut Ui) {
        let secs = self.committed_window().auto_hide_idle_secs;
        if secs == 0 && self.auto_hide.is_auto_hidden() && self.is_quick_hidden() {
            self.set_hide_mode(ui, HideMode::None);
            return;
        }
        let now = Instant::now();
        self.auto_hide.touch(now);
        self.arm_auto_hide_timer(ui, now);
    }

    pub(super) fn arm_auto_hide_timer(&mut self, ui: &mut Ui, now: Instant) {
        match self.auto_hide.evaluate(
            self.committed_window().auto_hide_idle_secs,
            self.hide_mode,
            self.presenting_hidden,
            self.auto_hide_paused(),
            now,
        ) {
            AutoHideAction::Idle => Self::clear_timer(ui, super::Timer::AutoHideIdle),
            AutoHideAction::WaitMs(ms) => Self::set_timer(ui, super::Timer::AutoHideIdle, ms),
            AutoHideAction::Hide => self.enter_auto_hide(ui),
        }
    }

    pub(super) fn on_auto_hide_timer(&mut self, ui: &mut Ui, now: Instant) {
        self.arm_auto_hide_timer(ui, now);
    }

    fn enter_auto_hide(&mut self, ui: &mut Ui) {
        self.set_hide_mode(ui, HideMode::QuickHide);
        self.auto_hide.mark_auto_hidden();
        tracing::info!(
            idle_secs = self.committed_window().auto_hide_idle_secs,
            "auto-hid spaces after idle"
        );
    }

    /// Whether `space` should be on screen now (visible, not a hidden tab,
    /// and kept when Quick-hidden if `never_hide`).
    pub(super) fn space_is_shown(&self, space: &Space) -> bool {
        if space.is_hidden_tab() || !self.config.desktop.is_space_on_active_page(space.id) {
            return false;
        }
        let plan = self.visibility_plan();
        plan.spaces_visible || (plan.keep_never_hide && space.never_hide())
    }

    fn keep_visible_ids(&self, plan: VisibilityPlan) -> Vec<u64> {
        if !plan.keep_never_hide {
            return Vec::new();
        }
        self.config
            .desktop
            .spaces()
            .iter()
            .filter(|space| space.never_hide())
            .map(|space| space.id.0)
            .collect()
    }

    pub(super) fn apply_space_visibility(&mut self, ui: &mut Ui, way: Way) {
        if self.startup.take().is_some() {
            Self::clear_timer(ui, super::Timer::StartupIcons);
        }
        let plan = self.visibility_plan();
        let keep = self.keep_visible_ids(plan);
        ui.set_spaces_visible(plan.spaces_visible, &keep, |id| {
            self.space_play(SpaceId(id), Kind::Startup, way)
        });
    }

    fn is_surface_hidden(&self, surface: Surface) -> bool {
        match surface {
            Surface::Space(id) => self
                .config
                .desktop
                .space(id)
                .is_some_and(|space| !self.space_is_shown(space)),
            Surface::Desktop => self.visibility_plan().hide_loose_icons,
        }
    }

    pub(super) fn focused_filter_is_hidden(&self) -> bool {
        self.filter
            .focused_space()
            .is_some_and(|id| self.is_surface_hidden(Surface::Space(id)))
    }

    fn clear_hidden_interaction(&mut self, ui: &mut Ui) {
        // The selection may already be clear while the bar still owns the keys.
        if self.focused_filter_is_hidden() {
            self.unfocus_filter_bar(ui);
        }
        if self
            .selection
            .surface
            .is_some_and(|surface| self.is_surface_hidden(surface))
        {
            self.clear_selection(ui);
        }
        if self
            .edit
            .surface()
            .is_some_and(|surface| self.is_surface_hidden(surface))
        {
            self.cancel_edit(ui);
        }
    }

    pub(super) fn toggle_peek(&mut self, ui: &mut Ui) {
        let transition = self.peek.toggle(self.hide_mode, ui.is_on_top());
        self.apply_peek_transition(ui, transition);
        tracing::debug!(active = self.peek.is_active(), "toggled peek");
    }

    pub(super) fn dismiss_peek(&mut self, ui: &mut Ui, reason: PeekDismiss) -> bool {
        let Some(transition) = self.peek.dismiss(reason) else {
            return false;
        };
        self.apply_peek_transition(ui, transition);
        tracing::debug!(?reason, "dismissed peek");
        true
    }

    fn apply_peek_transition(&mut self, ui: &mut Ui, transition: PeekTransition) {
        if transition.animate_spaces == Some(Way::In) {
            self.apply_space_visibility(ui, Way::In);
        }
        if let Some(active) = transition.set_peek_zorder {
            ui.set_peek(active);
        }
        if transition.animate_spaces == Some(Way::Out) {
            self.clear_hidden_interaction(ui);
            self.apply_space_visibility(ui, Way::Out);
        }
    }

    pub(super) fn peek_entry(&self) -> MenuEntry {
        let label = if self.peek.is_active() {
            "Dismiss peek"
        } else {
            "Peek spaces"
        };
        menu_item(MenuId::Peek, label)
    }

    pub(super) fn set_visible(&mut self, ui: &mut Ui, visible: bool) {
        let mode = if visible {
            HideMode::None
        } else {
            HideMode::SpacesOnly
        };
        self.set_hide_mode(ui, mode);
    }

    pub(super) fn toggle_quick_hide(&mut self, ui: &mut Ui) {
        self.set_hide_mode(ui, toggle_quick_hide_mode(self.hide_mode));
    }

    pub(super) fn set_hide_mode(&mut self, ui: &mut Ui, mode: HideMode) {
        self.auto_hide.clear_auto_hidden();
        self.dismiss_peek(ui, PeekDismiss::VisibilityChange);
        self.dismiss_info_tip(ui);
        self.hide_mode = mode;
        self.clear_hidden_interaction(ui);
        let way = if mode == HideMode::None {
            Way::In
        } else {
            Way::Out
        };
        self.apply_space_visibility(ui, way);
        self.sync_desktop_icons_visibility(ui);
        self.sync_desktop_verbs();
        if mode == HideMode::None {
            let now = Instant::now();
            self.auto_hide.touch(now);
            self.arm_auto_hide_timer(ui, now);
        } else {
            Self::clear_timer(ui, super::Timer::AutoHideIdle);
        }
        tracing::info!(?mode, "updated space visibility");
    }

    /// Refreshes which spaces are shown when a space's `never_hide` flag
    /// changes while Quick-hide is active.
    pub(super) fn sync_quick_hide_visibility(&mut self, ui: &mut Ui) {
        if !self.is_quick_hidden() || self.peek.is_active() {
            return;
        }
        self.clear_hidden_interaction(ui);
        self.apply_space_visibility(ui, Way::Out);
    }

    /// Toggles whether Quick-hide leaves space `id` visible, as one undo
    /// step.
    pub(super) fn toggle_space_never_hide(&mut self, id: SpaceId, at: Point) -> Vec<Effect> {
        let Some(on) = self
            .config
            .desktop
            .space(id)
            .map(|space| !space.never_hide())
        else {
            return Vec::new();
        };
        let label = if on {
            "Keep visible during quick-hide"
        } else {
            "Allow quick-hide to hide"
        };
        let (applied, mut effects) =
            self.record_outcome(label, Command::SetSpaceNeverHide { id, on }, at, Vec::new());
        if applied {
            effects.extend([Effect::SyncQuickHide, Effect::RefreshSettings]);
        }
        effects
    }

    /// Writes the desktop background verbs: New space and Plinth Settings
    /// always, and Show Plinth spaces only while the spaces are hidden, so
    /// each entry is there exactly when it can do something.
    pub(super) fn sync_desktop_verbs(&self) {
        if !self.shell_entries {
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let exe = exe.to_string_lossy();
        let verbs = desktop_verbs(&exe, !self.spaces_visible());
        if let Err(error) = set_desktop_verbs(&verbs) {
            tracing::warn!(%error, "could not update the desktop menu entries");
        }
    }

    /// Removes every desktop background verb, so a clean exit does not leave
    /// menu items that can only start a fresh instance.
    pub(super) fn remove_desktop_verbs(&self) {
        if !self.shell_entries {
            return;
        }
        if let Err(error) = set_desktop_verbs(&[]) {
            tracing::warn!(%error, "could not remove the desktop menu entries");
        }
    }

    /// Writes or clears the per-user `Run` value that starts Plinth at
    /// sign-in. Rewriting it on every start keeps the stored path current.
    pub(super) fn sync_start_with_windows(&self, enabled: bool) {
        if !self.shell_entries {
            return;
        }
        if let Err(error) = set_start_with_windows(enabled) {
            tracing::warn!(%error, "could not update the start-with-Windows entry");
        }
    }

    pub(super) fn visibility_entry(&self) -> MenuEntry {
        let label = if self.spaces_visible() {
            "Hide spaces"
        } else {
            "Show spaces"
        };
        menu_item(MenuId::ToggleVisible, label)
    }

    pub(super) fn quick_hide_entry(&self) -> MenuEntry {
        menu_item(MenuId::QuickHide, "Quick-hide").checked(self.is_quick_hidden())
    }
}

/// The desktop verbs for the executable at `exe`: New space and Plinth
/// Settings always, and Show Plinth spaces only while `hidden`. Pure, so
/// the set is tested without the registry.
fn desktop_verbs(exe: &str, hidden: bool) -> Vec<DesktopVerb> {
    let icon = format!("\"{exe}\",0");
    let command = |flag: &str| format!("\"{exe}\" {flag}");
    let mut verbs = vec![
        DesktopVerb {
            key: "NewSpace",
            label: "New space",
            command: command("--new-space"),
            icon: icon.clone(),
        },
        DesktopVerb {
            key: "Settings",
            label: "Plinth Settings",
            command: command("--settings"),
            icon: icon.clone(),
        },
    ];
    if hidden {
        verbs.push(DesktopVerb {
            key: "ShowSpaces",
            label: "Show Plinth spaces",
            command: command("--show"),
            icon,
        });
    }
    verbs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_verbs_offer_new_space_settings_and_show_only_when_hidden() {
        let shown = desktop_verbs(r"C:\Apps\plinth.exe", false);
        assert_eq!(
            shown.iter().map(|verb| verb.key).collect::<Vec<_>>(),
            ["NewSpace", "Settings"]
        );
        assert_eq!(shown[0].label, "New space");
        assert_eq!(shown[0].command, r#""C:\Apps\plinth.exe" --new-space"#);
        assert_eq!(shown[0].icon, r#""C:\Apps\plinth.exe",0"#);
        assert_eq!(shown[1].command, r#""C:\Apps\plinth.exe" --settings"#);

        let hidden = desktop_verbs(r"C:\Apps\plinth.exe", true);
        assert_eq!(hidden.last().map(|verb| verb.key), Some("ShowSpaces"));
        assert_eq!(
            hidden.last().unwrap().command,
            r#""C:\Apps\plinth.exe" --show"#
        );
    }

    #[test]
    fn peek_state_toggles_and_restores_hidden_spaces() {
        let mut peek = PeekState::default();
        assert!(!peek.is_active());
        assert_eq!(peek.dismiss(PeekDismiss::Hotkey), None);

        // Visible spaces, not on-top: promotes z-order without showing/hiding.
        assert_eq!(
            peek.toggle(HideMode::None, false),
            PeekTransition {
                animate_spaces: None,
                set_peek_zorder: Some(true),
            }
        );
        assert!(peek.is_active());

        // Toggle off with hotkey: demotes z-order, leaves spaces visible.
        assert_eq!(
            peek.toggle(HideMode::None, false),
            PeekTransition {
                animate_spaces: None,
                set_peek_zorder: Some(false),
            }
        );
        assert!(!peek.is_active());

        // Hidden spaces (SpacesOnly or QuickHide): temporarily show on enter, re-hide on dismiss.
        for hidden_mode in [HideMode::SpacesOnly, HideMode::QuickHide] {
            assert_eq!(
                peek.toggle(hidden_mode, false),
                PeekTransition {
                    animate_spaces: Some(Way::In),
                    set_peek_zorder: Some(true),
                }
            );
            assert!(peek.dismiss(PeekDismiss::Hotkey).is_some());
            for reason in [
                PeekDismiss::Hotkey,
                PeekDismiss::Escape,
                PeekDismiss::OutsideClick,
                PeekDismiss::ItemOpen,
                PeekDismiss::DragOut,
                PeekDismiss::Shutdown,
            ] {
                let mut p = PeekState::default();
                p.toggle(hidden_mode, false);
                assert_eq!(
                    p.dismiss(reason),
                    Some(PeekTransition {
                        animate_spaces: Some(Way::Out),
                        set_peek_zorder: Some(false),
                    }),
                    "{hidden_mode:?} {reason:?}"
                );
                assert!(!p.is_active());
            }
        }

        // VisibilityChange already hid spaces, so it does not re-hide again.
        let mut p = PeekState::default();
        p.toggle(HideMode::QuickHide, false);
        assert_eq!(
            p.dismiss(PeekDismiss::VisibilityChange),
            Some(PeekTransition {
                animate_spaces: None,
                set_peek_zorder: Some(false),
            })
        );
    }

    #[test]
    fn peek_state_leaves_on_top_zorder_untouched() {
        let mut peek = PeekState::default();
        assert_eq!(
            peek.toggle(HideMode::None, true),
            PeekTransition {
                animate_spaces: None,
                set_peek_zorder: None,
            }
        );
        assert_eq!(
            peek.dismiss(PeekDismiss::Hotkey),
            Some(PeekTransition {
                animate_spaces: None,
                set_peek_zorder: None,
            })
        );

        // Hidden + on_top still temporarily shows and re-hides without changing z-order.
        assert_eq!(
            peek.toggle(HideMode::QuickHide, true),
            PeekTransition {
                animate_spaces: Some(Way::In),
                set_peek_zorder: None,
            }
        );
        assert_eq!(
            peek.dismiss(PeekDismiss::Hotkey),
            Some(PeekTransition {
                animate_spaces: Some(Way::Out),
                set_peek_zorder: None,
            })
        );
    }

    #[test]
    fn visibility_plan_and_quick_hide_toggle_follow_d35() {
        assert_eq!(toggle_quick_hide_mode(HideMode::None), HideMode::QuickHide);
        assert_eq!(
            toggle_quick_hide_mode(HideMode::SpacesOnly),
            HideMode::QuickHide
        );
        assert_eq!(toggle_quick_hide_mode(HideMode::QuickHide), HideMode::None);

        assert_eq!(
            visibility_plan(HideMode::None, false, false, false),
            VisibilityPlan {
                spaces_visible: true,
                keep_never_hide: false,
                hide_loose_icons: false,
            }
        );
        assert_eq!(
            visibility_plan(HideMode::SpacesOnly, false, false, false),
            VisibilityPlan {
                spaces_visible: false,
                keep_never_hide: false,
                hide_loose_icons: false,
            }
        );
        assert_eq!(
            visibility_plan(HideMode::QuickHide, false, false, false),
            VisibilityPlan {
                spaces_visible: false,
                keep_never_hide: true,
                hide_loose_icons: true,
            }
        );
        assert_eq!(
            visibility_plan(HideMode::QuickHide, false, false, true),
            VisibilityPlan {
                spaces_visible: false,
                keep_never_hide: true,
                hide_loose_icons: false,
            }
        );
        // Peeking while Quick-hidden shows spaces without showing desktop icons.
        assert_eq!(
            visibility_plan(HideMode::QuickHide, true, false, false),
            VisibilityPlan {
                spaces_visible: true,
                keep_never_hide: false,
                hide_loose_icons: true,
            }
        );
        // Presenting hides even never-hide spaces unless Peeking.
        assert_eq!(
            visibility_plan(HideMode::None, false, true, false),
            VisibilityPlan {
                spaces_visible: false,
                keep_never_hide: false,
                hide_loose_icons: false,
            }
        );
        assert_eq!(
            visibility_plan(HideMode::QuickHide, false, true, false),
            VisibilityPlan {
                spaces_visible: false,
                keep_never_hide: false,
                hide_loose_icons: true,
            }
        );
        assert_eq!(
            visibility_plan(HideMode::None, true, true, false),
            VisibilityPlan {
                spaces_visible: true,
                keep_never_hide: false,
                hide_loose_icons: false,
            }
        );
    }

    #[test]
    fn presentation_transitions_only_animate_on_state_change() {
        assert_eq!(presentation_transition(false, true, false), (false, None));
        assert_eq!(
            presentation_transition(true, true, false),
            (true, Some(Way::Out))
        );
        assert_eq!(presentation_transition(true, true, true), (true, None));
        assert_eq!(
            presentation_transition(true, false, true),
            (false, Some(Way::In))
        );
        // Turning the setting off while hidden brings spaces back.
        assert_eq!(
            presentation_transition(false, true, true),
            (false, Some(Way::In))
        );
    }

    #[test]
    fn auto_hide_state_waits_resets_pauses_and_tracks_origin() {
        let t0 = Instant::now();
        let mut state = AutoHideState::default();

        // Disabled returns Idle.
        assert_eq!(
            state.evaluate(0, HideMode::None, false, false, t0),
            AutoHideAction::Idle
        );

        // First evaluation anchors last_activity and waits the full timeout.
        assert_eq!(
            state.evaluate(10, HideMode::None, false, false, t0),
            AutoHideAction::WaitMs(10_000)
        );

        // Activity 6 s later re-arms for the remaining 6 s when evaluated at t0 + 10 s.
        state.touch(t0 + Duration::from_secs(6));
        assert_eq!(
            state.evaluate(
                10,
                HideMode::None,
                false,
                false,
                t0 + Duration::from_secs(10)
            ),
            AutoHideAction::WaitMs(6_000)
        );

        // Paused refreshes the anchor and waits a full timeout.
        assert_eq!(
            state.evaluate(
                10,
                HideMode::None,
                false,
                true,
                t0 + Duration::from_secs(16)
            ),
            AutoHideAction::WaitMs(10_000)
        );
        assert_eq!(
            state.evaluate(
                10,
                HideMode::None,
                false,
                false,
                t0 + Duration::from_secs(20)
            ),
            AutoHideAction::WaitMs(6_000)
        );

        // Hidden or presenting returns Idle without hiding again.
        assert_eq!(
            state.evaluate(
                10,
                HideMode::QuickHide,
                false,
                false,
                t0 + Duration::from_secs(40)
            ),
            AutoHideAction::Idle
        );
        assert_eq!(
            state.evaluate(
                10,
                HideMode::None,
                true,
                false,
                t0 + Duration::from_secs(40)
            ),
            AutoHideAction::Idle
        );

        // Full idle elapsed triggers Hide.
        assert_eq!(
            state.evaluate(
                10,
                HideMode::None,
                false,
                false,
                t0 + Duration::from_secs(26)
            ),
            AutoHideAction::Hide
        );

        // Origin flag distinguishes auto-hide from manual Quick-hide.
        assert!(!state.is_auto_hidden());
        state.mark_auto_hidden();
        assert!(state.is_auto_hidden());
        state.clear_auto_hidden();
        assert!(!state.is_auto_hidden());
    }

    #[test]
    fn quick_hide_keeps_never_hide_spaces_shown_and_hides_tabs() {
        use crate::fixtures;
        use plinth_config::{Config, ConfigStore};
        use plinth_core::Rect;

        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let normal =
            fixtures::create_space(&mut app.config.desktop, "Normal", Rect::new(0, 0, 200, 150));
        let pinned = fixtures::create_space(
            &mut app.config.desktop,
            "Pinned",
            Rect::new(220, 0, 200, 150),
        );
        let hidden_tab =
            fixtures::create_space(&mut app.config.desktop, "Tab", Rect::new(440, 0, 200, 150));
        fixtures::apply(
            &mut app.config.desktop,
            Command::SetSpaceNeverHide {
                id: pinned,
                on: true,
            },
        );
        fixtures::apply(
            &mut app.config.desktop,
            Command::SetSpaceNeverHide {
                id: hidden_tab,
                on: true,
            },
        );
        fixtures::apply(
            &mut app.config.desktop,
            Command::MergeSpaces {
                source: hidden_tab,
                target: normal,
                index: 1,
            },
        );
        fixtures::apply(&mut app.config.desktop, Command::SelectTab { id: normal });

        app.hide_mode = HideMode::QuickHide;
        let plan = app.visibility_plan();
        assert!(!app.space_is_shown(app.config.desktop.space(normal).unwrap()));
        assert!(app.space_is_shown(app.config.desktop.space(pinned).unwrap()));
        assert!(!app.space_is_shown(app.config.desktop.space(hidden_tab).unwrap()));
        assert_eq!(app.keep_visible_ids(plan), vec![pinned.0, hidden_tab.0]);

        app.hide_mode = HideMode::SpacesOnly;
        assert!(!app.space_is_shown(app.config.desktop.space(pinned).unwrap()));
        assert!(app.keep_visible_ids(app.visibility_plan()).is_empty());

        app.peek.toggle(HideMode::QuickHide, false);
        assert!(app.space_is_shown(app.config.desktop.space(normal).unwrap()));
        assert!(app.space_is_shown(app.config.desktop.space(pinned).unwrap()));
        assert!(!app.space_is_shown(app.config.desktop.space(hidden_tab).unwrap()));
    }
}
