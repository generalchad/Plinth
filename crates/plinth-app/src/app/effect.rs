//! `App` effects: what an event means, as plain data, and `App::run`,
//! the thin shell that carries it out against `Ui`.
//!
//! A decision is a method that changes `App`'s own state and returns
//! `Vec<Effect>` without touching `Ui`, so a test asserts the effects an
//! event produces. Queries the decision needs (`ui.is_zoom_bar_hovered()`)
//! are read by the caller and passed in. `run` executes the list in order,
//! inside the same `on_event` call that produced it, so the runtime's
//! re-entrancy rules (`ENGINEERING.md` section 6) hold exactly as for a
//! direct call. Grow the enum one event family at a time.

use plinth_core::animation::Kind;
use plinth_core::{SpaceId, Touched};
use plinth_platform::{Play, Ui, Way, set_desktop_icon_size};

use super::animation::EXIT_LIMIT;
use super::desktop_lock::LockedAt;
use super::{App, Preview, Surface, Timer};
use crate::settings::Resized;

/// One thing an event asks the shell to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Effect {
    /// Repaint the spaces and the desktop layer a command changed.
    Refresh(Touched),
    /// Re-flow one space and repaint it.
    ReflowSpace(SpaceId),
    /// Resolve one space's look again and repaint it.
    RestyleSpace(SpaceId),
    /// Resolve every look again and repaint.
    RestyleAll,
    /// Re-flow every space and repaint the desktop layer.
    RelayoutAll,
    /// Defer a configuration write (`App::schedule_save`).
    ScheduleSave,
    /// Push the current form to an open settings window.
    RefreshSettings,
    /// Restyle or re-flow what a settings edit changed, once the queue is
    /// idle.
    PreviewSettings(Preview),
    /// Give the windows the theme's light or dark mode and the fonts.
    SyncUiLook,
    /// Bring the folder watches and the lenses' lists in line with the model.
    SyncWatches,
    /// Put spaces a preview resized back at the size they had. It goes after
    /// the re-flow, which would pin them anew.
    RestoreSizes(Vec<Resized>),
    /// Show and hide the spaces a "Keep visible in Quick-hide" change concerns.
    SyncQuickHide,
    /// Bring space window visibility in line with active tab groups and desktop
    /// pages (ROADMAP F-12, D40).
    SyncGroups,
    /// Swap desktop pages on a monitor using the configured transition
    /// (ROADMAP F-12, D40).
    SwapPage {
        direction: i32,
    },
    /// Show the floating page switcher bar for the given monitor.
    ShowPageBar(Option<plinth_core::MonitorId>),
    /// Hide the floating page switcher bar.
    HidePageBar,
    /// Show or hide the loose desktop icons as the settings ask.
    SyncDesktopIcons,
    /// Set the fold timer for the next space that folds by itself.
    ArmFoldTimer,
    /// Count an action on a space, so its idle fold starts over.
    FoldActivity(SpaceId),
    /// Set the tray tooltip again, after the count of items changed.
    RefreshTray,
    /// Re-read Explorer's display options and repaint if they changed.
    RefreshShellDisplay,
    /// Show the zoom pop-up. It carries no data: the pop-up shows the size
    /// read after the earlier effects ran, because Explorer may refuse or
    /// round a `SetDesktopIconSize`.
    ShowZoomBar,
    HideZoomBar,
    SetTimer(Timer, u32),
    ClearTimer(Timer),
    /// Ask Explorer to set the desktop's own icon size, in pixels.
    SetDesktopIconSize(i32),
    /// Fold or unfold a space's window to its rect, animated (ROADMAP D12).
    /// It reads the model when it runs, so it goes after the command and
    /// before the repaint that would otherwise move the window at once.
    FoldSpace(SpaceId),
    /// Quit once each space has played its way out, or after `EXIT_LIMIT`
    /// (ROADMAP D13).
    QuitAfter(Vec<(SpaceId, Play)>),
    /// Play `out` and then `back` on a space's window, leaving it as it
    /// was: the debug window's effect preview. It never touches the model.
    PreviewPlay {
        space: SpaceId,
        out: Play,
        back: Play,
    },
    /// Show the desktop lock where it refused something (ROADMAP D57).
    FlashLock(LockedAt),
}

impl App {
    /// Carries out `effects` in order.
    pub(super) fn run(&mut self, ui: &mut Ui, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Refresh(touched) => {
                    // A deleted space is gone; drop any transient filter bar
                    // before skipping repaint.
                    for id in touched.spaces {
                        if self.config.desktop.space(id).is_none() {
                            self.filter.remove(id);
                            if self.zoom_target == Some(Surface::Space(id)) {
                                self.zoom_target = None;
                            }
                        }
                        self.refresh_space(ui, id);
                    }
                    if touched.layer {
                        self.refresh_desktop_layer(ui);
                    }
                    self.sync_groups(ui);
                }
                Effect::ReflowSpace(id) => self.reflow_space(ui, id),
                Effect::RestyleSpace(id) => self.restyle_space(ui, id),
                Effect::RestyleAll => self.restyle_all(ui),
                Effect::RelayoutAll => self.relayout_all(ui),
                Effect::ScheduleSave => self.schedule_save(ui),
                Effect::RefreshSettings => self.refresh_settings(ui),
                Effect::PreviewSettings(preview) => self.schedule_preview(ui, preview),
                Effect::SyncUiLook => {
                    ui.set_ui_dark(self.ui_dark());
                    self.sync_typography(ui);
                }
                Effect::SyncWatches => self.sync_watches(ui),
                Effect::RestoreSizes(resized) => self.restore_sizes(ui, &resized),
                Effect::SyncQuickHide => self.sync_quick_hide_visibility(ui),
                Effect::SyncGroups => self.sync_groups(ui),
                Effect::SwapPage { direction } => self.sync_page_swap(ui, direction),
                Effect::ShowPageBar(monitor) => self.show_page_bar(ui, monitor),
                Effect::HidePageBar => ui.hide_page_bar(),
                Effect::SyncDesktopIcons => self.sync_desktop_icons_visibility(ui),
                Effect::ArmFoldTimer => self.arm_fold_timer(ui, std::time::Instant::now()),
                Effect::FoldActivity(id) => self.record_fold_activity(ui, id),
                Effect::RefreshTray => self.refresh_tray(ui),
                Effect::RefreshShellDisplay => self.refresh_shell_display(ui),
                Effect::ShowZoomBar => self.show_zoom_bar(ui),
                Effect::HideZoomBar => {
                    self.zoom_target = None;
                    ui.hide_zoom_bar();
                }
                Effect::SetTimer(timer, millis) => Self::set_timer(ui, timer, millis),
                Effect::ClearTimer(timer) => Self::clear_timer(ui, timer),
                // A refused size leaves the desktop as it was; the
                // `RefreshShellDisplay` that follows reads whichever size
                // Explorer has.
                Effect::SetDesktopIconSize(pixels) => {
                    set_desktop_icon_size(pixels);
                }
                Effect::FoldSpace(id) => {
                    self.fold.clear_space(id);
                    self.ensure_measured_title(ui, id);
                    if let Some(space) = self.config.desktop.space(id) {
                        if space.folded() {
                            self.filter.remove(id);
                        }
                        let way = if space.folded() { Way::Out } else { Way::In };
                        let target = self.effective_visible_rect(space);
                        let play = self.space_play(id, Kind::Fold, way);
                        if way == Way::In {
                            self.refresh_space_scene(ui, id);
                        }
                        ui.fold_space(id.0, target, play);
                    }
                    self.arm_fold_timer(ui, std::time::Instant::now());
                }
                Effect::QuitAfter(plays) => {
                    let plays = plays.into_iter().map(|(id, play)| (id.0, play)).collect();
                    ui.quit_after(plays, EXIT_LIMIT);
                }
                Effect::PreviewPlay { space, out, back } => ui.preview_play(space.0, out, back),
                Effect::FlashLock(at) => self.flash_lock_at(ui, at),
            }
        }
    }
}
