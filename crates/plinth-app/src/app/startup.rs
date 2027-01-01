//! What `Event::Started` sets going: the UI mode, the desktop, and the
//! spaces' windows.

use plinth_platform::{Play, Ui, Way, desktop_display_since};

use super::App;
use super::space_icons::SpaceIcons;

impl App {
    /// The startup work behind `Event::Started`: settle the UI mode, restore
    /// the desktop state, and create the spaces' windows.
    pub(super) fn on_started(&mut self, ui: &mut Ui) {
        // Plinth's own menus and settings window follow the
        // `ui_mode` setting; the spaces follow their own Color mode.
        ui.set_ui_dark(self.ui_dark());
        ui.set_recent_colors(self.config.recent_colors.clone());
        self.sync_typography(ui);
        self.hotkeys.register_all(ui, &self.config.window);
        // The spaces appear as their windows are created, below; this
        // only settles whether they start hidden.
        ui.set_spaces_visible(self.spaces_visible(), &[], |_| Play::instant(Way::In));
        self.sync_desktop_verbs();
        // Keep the stored Run path current after an install moves, and enforce
        // any workplace policy on Start with Windows.
        let start_with_windows = self.effective_window().start_with_windows;
        if start_with_windows || self.policy.start_with_windows == Some(false) {
            self.sync_start_with_windows(start_with_windows);
        }
        // OLE is up by now, so the desktop view can be queried.
        let display = desktop_display_since(self.system.shell().check_boxes);
        self.system.set_shell(display);
        if self.layer_active() {
            self.refresh_desktop_entries();
            tracing::debug!(
                elapsed_ms = plinth_platform::startup_millis(),
                items = self.layer.entry_count(),
                "startup: desktop items listed"
            );
        }
        self.apply_takeover(ui);
        // Building the debug window blocks this thread for a few
        // hundred milliseconds, so it opens before the spaces start
        // their startup plays; opened after, they had ended unseen.
        // Its tables fill in on the next `Timer::DebugRefresh`.
        if self.debug.is_some() {
            self.open_debug(ui);
        }
        self.reconcile_monitors_at_startup();
        // `sync_windows_at_startup` reflows each space once its window DPI is
        // live, so positions from another icon size or DPI are refreshed in
        // a single pass.
        self.sync_windows_at_startup(ui);
        tracing::info!(
            spaces = self.config.desktop.spaces().len(),
            dark = self.system.dark(),
            "spaces created"
        );
        // The spaces' scenes have asked for their icons by now. Once those
        // are loaded the worker reads the items' files, which refreshes
        // their facts and drops the items whose files went while Plinth
        // was closed; reading them here would stall on a slow drive.
        self.request_item_facts();
        for verb in std::mem::take(&mut self.verbs_on_start) {
            self.on_verb(ui, verb);
        }
        self.sync_theme_pairs(ui);
        self.start_deferred_template_refresh(ui);
        self.sync_updates(ui, false);
        self.sync_seasonal_icon(ui);
        self.sync_presentation_watch(ui);
        self.sync_auto_hide_watch(ui);
        self.on_startup_shared_cleanup(ui);
        // Read the title icons' sets off this thread; a missing set
        // asks or downloads, and the wake repaints the spaces.
        for spec in SpaceIcons::sets_in_use(self.config.desktop.spaces()) {
            self.need_icon_set(ui, spec);
        }
        // Warm the installed-apps list, so "New shortcut ▸ From
        // installed apps…" opens at once.
        ui.prefetch_apps();
        self.schedule_organize_offer(ui);
    }
}
