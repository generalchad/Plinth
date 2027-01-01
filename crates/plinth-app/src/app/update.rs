//! Update checking and installation (ROADMAP F-45 and D6).
//!
//! The work runs on a worker thread and hands its result back through the
//! platform's `Waker` (`Event::Wake`); the app never blocks on the network
//! except while it shows the modal prompt. A manual check is started from the
//! tray's "Check for updates…" or the Settings button; the opt-in automatic
//! check runs about once a day.
//!
//! An update is installed in three steps: download and verify the package on
//! a worker thread, quit through the normal teardown (save, restore
//! Explorer's icons, tell the watchdog the exit was clean), and then, once the
//! message loop has ended, run the installer (`InstallOnExit`, called by
//! `bootstrap::run`). With "Install updates automatically" on, the downloaded
//! package waits for a quiet moment and installs silently; the tray offers to
//! restart sooner.
//!
//! `flow` decides what each event leads to; this module carries it out.

mod flow;

use std::cell::RefCell;
use std::ffi::OsString;
use std::process::Command;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{SystemTime, UNIX_EPOCH};

use plinth_platform::{Ui, idle_time, user_is_presenting};
use plinth_update::{Available, InstallMode, Package};

use super::{App, UPDATE_WAKE, tray_tooltip};
use flow::{Answer, Flow, Preferences};

type Step = flow::Step<Available, Package>;

/// How much of the release notes to show in the prompt.
const NOTES_LIMIT: usize = 600;

/// A result handed back from an update worker thread, for the request with
/// this id.
struct Message {
    request: u64,
    outcome: Outcome,
}

enum Outcome {
    /// Boxed: a found update is much larger than the other variant.
    Checked(Box<Result<Option<Available>, String>>),
    Downloaded(Box<Result<Package, String>>),
}

/// The package to install once the message loop has ended, shared between
/// the app (which fills it before quitting) and `bootstrap::run` (which runs
/// it after `plinth_platform::run` returns).
#[derive(Clone, Default)]
pub struct InstallOnExit(Rc<RefCell<Option<(Package, InstallMode)>>>);

impl InstallOnExit {
    /// Runs the queued installer, if any. On success the updater ends the
    /// process. If the installer cannot start, Plinth has already shut
    /// down, so it starts itself again on the current version, as the
    /// installer would have, and then tells the user why. The relaunch comes
    /// first so an automatic update does not leave the desktop empty until
    /// the user comes back to dismiss the message.
    pub fn install(&self, relaunch_args: &[OsString]) {
        let Some((package, mode)) = self.0.borrow_mut().take() else {
            return;
        };
        let version = package.version.clone();
        tracing::info!(version, ?mode, "installing update");
        let Err(error) = plinth_update::install(package, mode) else {
            return;
        };
        tracing::error!(%error, "update not installed");
        let relaunched = relaunch(relaunch_args);
        if let Err(relaunch_error) = &relaunched {
            tracing::error!(%relaunch_error, "could not start Plinth again");
        }
        let text = not_installed_text(&version, &error.to_string(), relaunched.is_ok());
        plinth_platform::alert("Plinth was not updated", &text);
    }

    fn queue(&self, package: Package, mode: InstallMode) {
        *self.0.borrow_mut() = Some((package, mode));
    }
}

/// Update state, owned by `App`.
pub(super) struct UpdateState {
    flow: Flow<Available, Package>,
    /// Where the workers leave their results before they wake the app.
    results: (Sender<Message>, Receiver<Message>),
    on_exit: InstallOnExit,
}

impl Default for UpdateState {
    fn default() -> Self {
        Self {
            flow: Flow::default(),
            results: mpsc::channel(),
            on_exit: InstallOnExit::default(),
        }
    }
}

impl UpdateState {
    /// The version of a downloaded update waiting to be installed.
    pub(super) fn ready_version(&self) -> Option<&str> {
        self.flow.ready_version()
    }
}

impl App {
    /// The handle `bootstrap::run` uses to install a queued update after the
    /// message loop ends.
    pub fn install_on_exit(&self) -> InstallOnExit {
        self.update.on_exit.clone()
    }

    /// The effective preferences in force: an unapplied Settings edit changes
    /// nothing, and workplace policies overlay user preferences.
    fn update_preferences(&self) -> Preferences {
        Preferences::of(&self.effective_window())
    }

    /// Brings the automatic checks and installs in line with the settings.
    /// Called on `Started` and when Settings applies a change; the timer
    /// reschedules itself.
    pub(super) fn sync_updates(&mut self, ui: &mut Ui, channel_changed: bool) {
        let preferences = self.update_preferences();
        let configured =
            plinth_update::is_configured() && self.policy.check_for_updates != Some(false);
        let steps = self
            .update
            .flow
            .follow(&preferences, configured, channel_changed);
        self.run_update(ui, steps);
    }

    pub(super) fn on_update_timer(&mut self, ui: &mut Ui) {
        let preferences = self.update_preferences();
        let steps = self.update.flow.tick(&preferences, now_unix());
        self.run_update(ui, steps);
    }

    pub(super) fn start_update_check(&mut self, ui: &mut Ui, manual: bool) {
        if self.policy.check_for_updates == Some(false) {
            return;
        }
        let preferences = self.update_preferences();
        let steps = self.update.flow.check(&preferences, manual);
        self.run_update(ui, steps);
    }

    /// A worker finished.
    pub(super) fn on_update_results(&mut self, ui: &mut Ui) {
        while let Ok(Message { request, outcome }) = self.update.results.1.try_recv() {
            let preferences = self.update_preferences();
            let flow = &mut self.update.flow;
            let steps = match outcome {
                Outcome::Checked(result) => {
                    let installed = plinth_update::is_installed();
                    flow.checked(&preferences, installed, request, *result)
                }
                Outcome::Downloaded(result) => flow.downloaded(&preferences, request, *result),
            };
            self.run_update(ui, steps);
        }
    }

    pub(super) fn on_update_idle_timer(&mut self, ui: &mut Ui) {
        // An open settings window or a rename would lose unapplied edits.
        let mid_task = self.settings_ui.is_open() || self.edit.is_active();
        let preferences = self.update_preferences();
        let steps =
            self.update
                .flow
                .poll_idle(&preferences, idle_time(), user_is_presenting(), mid_task);
        self.run_update(ui, steps);
    }

    /// Installs the downloaded update (the tray's "Restart to update" entry).
    pub(super) fn install_ready_update(&mut self, ui: &mut Ui) {
        let steps = self.update.flow.install_ready(InstallMode::Passive);
        self.run_update(ui, steps);
    }

    /// Carries out `steps` in order.
    fn run_update(&mut self, ui: &mut Ui, steps: Vec<Step>) {
        for step in steps {
            match step {
                Step::Run(effect) => self.run(ui, vec![effect]),
                Step::Check(request, channel) => self.spawn_update_worker(ui, request, move || {
                    let result = plinth_update::check(channel).map_err(|error| error.to_string());
                    Outcome::Checked(Box::new(result))
                }),
                Step::Download(request, release) => {
                    self.spawn_update_worker(ui, request, move || {
                        let result =
                            plinth_update::download(&release).map_err(|error| error.to_string());
                        Outcome::Downloaded(Box::new(result))
                    });
                }
                Step::ShowDownloading => ui.set_tray_tooltip("Downloading update\u{2026}"),
                Step::RecordCheck => {
                    let checked_at = now_unix();
                    self.update_committed_window(|window| {
                        window.last_update_check = Some(checked_at);
                    });
                    self.schedule_save(ui);
                }
                Step::ForgetCheck => {
                    self.update_committed_window(|window| window.last_update_check = None);
                    self.schedule_save(ui);
                }
                Step::Skip(version) => {
                    self.update_committed_window(|window| {
                        window.skipped_version = Some(version.clone());
                    });
                    self.schedule_save(ui);
                }
                Step::Tell { title, text } => {
                    ui.choose(title, &text, &["OK"], 0);
                }
                Step::Offer { release, installed } => {
                    let answer = ask_about(ui, &release, installed);
                    let steps = self.update.flow.answer(release, installed, answer);
                    self.run_update(ui, steps);
                }
                Step::OfferReady { version, waits } => {
                    let text = ready_text(&version, waits);
                    let choice = ui.choose("Update ready", &text, &["Restart now", "Later"], 0);
                    if choice == Some(0) {
                        self.install_ready_update(ui);
                    }
                }
                Step::OpenPage(release) => ui.open_url(&release.page_url),
                Step::Install(package, mode) => self.install_and_quit(ui, package, mode),
            }
        }
    }

    /// Runs `work` on a worker thread, which leaves its result and wakes the
    /// app.
    fn spawn_update_worker(
        &self,
        ui: &Ui,
        request: u64,
        work: impl FnOnce() -> Outcome + Send + 'static,
    ) {
        let sender = self.update.results.0.clone();
        let waker = ui.waker();
        std::thread::spawn(move || {
            let outcome = work();
            let _ = sender.send(Message { request, outcome });
            waker.wake(UPDATE_WAKE);
        });
    }

    /// Queues the installer and quits; `bootstrap::run` runs it once the
    /// teardown has restored the desktop.
    fn install_and_quit(&mut self, ui: &mut Ui, package: Package, mode: InstallMode) {
        self.flush_save_on_close(ui);
        self.update.on_exit.queue(package, mode);
        self.exit(ui);
    }

    /// The tray tooltip: the space summary, plus a waiting update.
    pub(super) fn tray_text(&self) -> String {
        let summary = tray_tooltip(&self.config.desktop);
        match self.update.ready_version() {
            Some(version) => format!("{summary}\nUpdate {version} ready to install"),
            None => summary,
        }
    }
}

fn relaunch(args: &[OsString]) -> std::io::Result<()> {
    Command::new(std::env::current_exe()?).args(args).spawn()?;
    Ok(())
}

/// What the user is told about a downloaded update. `waits` says it installs
/// by itself if they leave it.
fn ready_text(version: &str, waits: bool) -> String {
    let next = if waits {
        "It installs on its own the next time you are away, or you can restart now."
    } else {
        "Restart now to install it."
    };
    format!("Plinth {version} is downloaded. {next}")
}

/// What the user is told when the installer could not start.
fn not_installed_text(version: &str, error: &str, relaunched: bool) -> String {
    let next = if relaunched {
        "Plinth has started again on the current version."
    } else {
        "Start Plinth again from the Start menu."
    };
    format!("Plinth {version} was not installed: {error}\n\n{next}")
}

/// Asks what to do with a found release. An installed copy can replace
/// itself; a portable one only opens the release page.
fn ask_about(ui: &mut Ui, release: &Available, installed: bool) -> Answer {
    let get = if installed {
        "Update and restart"
    } else {
        "Open release page"
    };
    let notes = truncated(&release.notes, NOTES_LIMIT);
    let text = format!("Plinth {} is available.\n\n{notes}", release.version);
    let buttons = [get, "Later", "Skip this version"];
    match ui.choose("Update available", &text, &buttons, 0) {
        Some(0) => Answer::Get,
        Some(2) => Answer::Skip,
        _ => Answer::Later,
    }
}

pub(super) fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn truncated(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max_chars).collect();
    out.push('\u{2026}');
    out
}

#[cfg(test)]
mod tests {
    use plinth_config::{Config, ConfigStore};

    use super::super::settings_session::{FakeApplyHost, PostApply};
    use super::*;
    use crate::settings::Session;

    #[test]
    fn an_update_setting_takes_effect_only_once_it_is_applied() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let open = |app: &mut App| {
            let session = Session::new(&app.config);
            app.settings_ui.set_windowless(Some(session));
            app.config.window.check_for_updates = true;
            app.config.window.prerelease_updates = true;
        };
        let before = app.update_preferences();
        let mut host = FakeApplyHost::default();

        open(&mut app);
        assert_eq!(app.update_preferences(), before, "previewed");
        app.revert_settings();
        assert_eq!(app.update_preferences(), before, "cancelled");

        open(&mut app);
        let refused =
            app.apply_settings_with(&mut host, |_, _| Ok(()), |_, _| Err("disk full".into()));
        assert_eq!(refused, None);
        assert_eq!(app.update_preferences(), before, "not saved");

        let applied = app.apply_settings_with(&mut host, |_, _| Ok(()), |_, _| Ok(()));
        let expected = PostApply {
            updates: true,
            update_channel: true,
            ..PostApply::default()
        };
        assert_eq!(applied, Some(expected));
        let after = app.update_preferences();
        assert!(after.check && after.prerelease);

        // Only a new channel makes the last check worthless.
        app.config.window.install_updates = true;
        let applied = app.apply_settings_with(&mut host, |_, _| Ok(()), |_, _| Ok(()));
        let expected = PostApply {
            updates: true,
            ..PostApply::default()
        };
        assert_eq!(applied, Some(expected));
    }

    #[test]
    fn a_downloaded_update_says_whether_it_installs_by_itself() {
        assert!(ready_text("9.0.0", true).contains("on its own"));
        let off = ready_text("9.0.0", false);
        assert_eq!(
            off,
            "Plinth 9.0.0 is downloaded. Restart now to install it."
        );
    }

    #[test]
    fn nothing_queued_installs_nothing() {
        InstallOnExit::default().install(&[]);
    }

    #[test]
    fn a_failed_installer_says_whether_plinth_is_back() {
        assert_eq!(
            not_installed_text("9.0.0", "access denied", true),
            "Plinth 9.0.0 was not installed: access denied\n\n\
             Plinth has started again on the current version."
        );
        let gone = not_installed_text("9.0.0", "access denied", false);
        assert!(gone.ends_with("Start Plinth again from the Start menu."));
    }

    #[test]
    fn notes_are_trimmed_and_bounded() {
        assert_eq!(truncated("  hi  ", 10), "hi");
        let long = "a".repeat(100);
        let cut = truncated(&long, 10);
        assert_eq!(cut.chars().count(), 11, "10 chars plus the ellipsis");
        assert!(cut.ends_with('\u{2026}'));
    }
}
