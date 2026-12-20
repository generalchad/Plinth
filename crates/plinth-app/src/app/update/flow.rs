//! What an update event leads to, as plain data. `Flow` holds where the
//! update work stands and answers each event with the steps to take, which
//! `App::run_update` carries out; nothing here starts a thread, shows a
//! prompt, or installs, so tests drive every transition with stand-in
//! releases.

use std::marker::PhantomData;
use std::time::Duration;

use plinth_config::WindowSettings;
use plinth_update::{Available, Channel, InstallMode, Package};

use super::super::Timer;
use super::super::effect::Effect;

/// The first automatic check runs shortly after start, then hourly while the
/// app is open (each hourly tick checks whether a day has passed).
const UPDATE_FIRST_DELAY_MS: u32 = 60_000;
const UPDATE_TICK_MS: u32 = 3_600_000;
/// How often an automatic check actually contacts GitHub.
const UPDATE_INTERVAL_SECS: u64 = 24 * 60 * 60;
/// How often a downloaded automatic update looks for a quiet moment.
const UPDATE_IDLE_POLL_MS: u32 = 60_000;
/// How long the user must have been away before an automatic update restarts
/// Plinth.
const INSTALL_AFTER_IDLE: Duration = Duration::from_secs(10 * 60);

/// A release a check found, or the package a download brought.
pub(super) trait Versioned {
    fn version(&self) -> &str;
}

impl Versioned for Available {
    fn version(&self) -> &str {
        &self.version
    }
}

impl Versioned for Package {
    fn version(&self) -> &str {
        &self.version
    }
}

/// The committed update preferences.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Preferences {
    pub(super) check: bool,
    pub(super) install: bool,
    pub(super) prerelease: bool,
    pub(super) last_check: Option<u64>,
    pub(super) skipped: Option<String>,
}

impl Preferences {
    pub(super) fn of(window: &WindowSettings) -> Self {
        Self {
            check: window.check_for_updates,
            install: window.install_updates,
            prerelease: window.prerelease_updates,
            last_check: window.last_update_check,
            skipped: window.skipped_version.clone(),
        }
    }

    /// Whether a downloaded update may install itself. The install switch
    /// takes effect only with the check on.
    fn installs(&self) -> bool {
        self.check && self.install
    }

    fn channel(&self) -> Channel {
        if self.prerelease {
            Channel::PreRelease
        } else {
            Channel::Stable
        }
    }
}

/// One thing an update event asks `App` to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Step<R, P> {
    Run(Effect),
    /// Check the channel's feed on a worker thread, for this request.
    Check(u64, Channel),
    /// Download and verify the release on a worker thread, for this request.
    Download(u64, R),
    /// Show in the tray that a download the user asked for is running.
    ShowDownloading,
    /// Remember when the last check finished.
    RecordCheck,
    /// Forget it, so the next tick checks.
    ForgetCheck,
    /// Remember a version the user does not want.
    Skip(String),
    Tell {
        title: &'static str,
        text: String,
    },
    /// Ask about a found release. `Flow::answer` takes the choice.
    Offer {
        release: R,
        installed: bool,
    },
    /// Ask whether to install the downloaded version now. `waits` says it
    /// installs by itself otherwise.
    OfferReady {
        version: String,
        waits: bool,
    },
    OpenPage(R),
    /// Quit, then run the installer.
    Install(P, InstallMode),
}

/// What the user chose for a found release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    /// "Update and restart", or "Open release page" in a portable copy.
    Get,
    Later,
    Skip,
}

/// The work whose result is awaited, only one at a time. A worker cannot be
/// stopped, so abandoned work runs on and its late result is told apart by
/// `request`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Work {
    request: u64,
    kind: WorkKind,
    /// The user's check reports "up to date" and errors, and a download they
    /// chose installs at once. Automatic work stays quiet, and its package
    /// waits for a quiet moment.
    manual: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WorkKind {
    Check,
    Download,
}

/// Where the update work stands.
#[derive(Debug)]
pub(super) struct Flow<R, P> {
    work: Option<Work>,
    last_request: u64,
    /// A downloaded automatic update waiting for a quiet moment.
    ready: Option<P>,
    release: PhantomData<R>,
}

impl<R, P> Default for Flow<R, P> {
    fn default() -> Self {
        Self {
            work: None,
            last_request: 0,
            ready: None,
            release: PhantomData,
        }
    }
}

impl<R: Versioned, P: Versioned> Flow<R, P> {
    /// The version of a downloaded update waiting to be installed.
    pub(super) fn ready_version(&self) -> Option<&str> {
        self.ready.as_ref().map(Versioned::version)
    }

    /// Brings the automatic work in line with the preferences, at startup
    /// and when Apply changes them. What the user started goes on: their
    /// download installs, and their check starts again on a new channel.
    pub(super) fn follow(
        &mut self,
        preferences: &Preferences,
        configured: bool,
        channel_changed: bool,
    ) -> Vec<Step<R, P>> {
        let mut steps = Vec::new();
        if channel_changed {
            steps.push(Step::ForgetCheck);
            if self.ready.take().is_some() {
                steps.push(Step::Run(Effect::RefreshTray));
            }
        }
        match self.work {
            Some(work) if !work.manual && (channel_changed || !preferences.check) => {
                self.work = None;
            }
            Some(work) if work.kind == WorkKind::Check && channel_changed => {
                self.work = None;
                steps.extend(self.check(preferences, true));
            }
            _ => {}
        }
        steps.push(Step::Run(if preferences.check && configured {
            Effect::SetTimer(Timer::Update, UPDATE_FIRST_DELAY_MS)
        } else {
            Effect::ClearTimer(Timer::Update)
        }));
        steps.push(self.idle_poll(preferences));
        steps
    }

    /// Polls for a quiet moment while an update waits that may install
    /// itself. The tray offers a waiting one either way.
    fn idle_poll(&self, preferences: &Preferences) -> Step<R, P> {
        Step::Run(if self.ready.is_some() && preferences.installs() {
            Effect::SetTimer(Timer::UpdateIdle, UPDATE_IDLE_POLL_MS)
        } else {
            Effect::ClearTimer(Timer::UpdateIdle)
        })
    }

    fn start(&mut self, kind: WorkKind, manual: bool) -> u64 {
        self.last_request += 1;
        self.work = Some(Work {
            request: self.last_request,
            kind,
            manual,
        });
        self.last_request
    }

    /// Ends the awaited work when `request` is its own, returning whether the
    /// user started it.
    fn finish(&mut self, request: u64) -> Option<bool> {
        let work = self.work.take_if(|work| work.request == request)?;
        Some(work.manual)
    }

    /// The hourly tick: check when a day has passed. The timer is re-armed
    /// either way so the schedule keeps ticking.
    pub(super) fn tick(&mut self, preferences: &Preferences, now: u64) -> Vec<Step<R, P>> {
        if !preferences.check {
            return vec![Step::Run(Effect::ClearTimer(Timer::Update))];
        }
        let mut steps = vec![Step::Run(Effect::SetTimer(Timer::Update, UPDATE_TICK_MS))];
        if check_due(preferences.last_check, now) {
            steps.extend(self.check(preferences, false));
        }
        steps
    }

    /// Starts a check, unless work is in flight. A manual check with an
    /// update already downloaded offers to install it instead.
    pub(super) fn check(&mut self, preferences: &Preferences, manual: bool) -> Vec<Step<R, P>> {
        if self.work.is_some() {
            return Vec::new();
        }
        if let Some(version) = self.ready_version() {
            return if manual {
                vec![Step::OfferReady {
                    version: version.to_owned(),
                    waits: preferences.installs(),
                }]
            } else {
                Vec::new()
            };
        }
        let request = self.start(WorkKind::Check, manual);
        vec![Step::Check(request, preferences.channel())]
    }

    /// A check finished. A found release is offered, or downloaded without
    /// asking when automatic installs are on. An automatic check stays quiet
    /// about a version the user skipped.
    pub(super) fn checked(
        &mut self,
        preferences: &Preferences,
        installed: bool,
        request: u64,
        result: Result<Option<R>, String>,
    ) -> Vec<Step<R, P>> {
        let Some(manual) = self.finish(request) else {
            return Vec::new();
        };
        let mut steps = vec![Step::RecordCheck];
        match result {
            Err(text) if manual => steps.push(Step::Tell {
                title: "Update check failed",
                text,
            }),
            Err(error) => tracing::warn!(%error, "automatic update check failed"),
            Ok(None) if manual => steps.push(Step::Tell {
                title: "Plinth is up to date",
                text: "You are running the latest version.".to_owned(),
            }),
            Ok(None) => {}
            Ok(Some(release)) => {
                let skipped = preferences.skipped.as_deref() == Some(release.version());
                if !manual && skipped {
                    return steps;
                }
                if !manual && installed && preferences.installs() {
                    tracing::info!(version = release.version(), "downloading update");
                    steps.extend(self.download(release, false));
                } else {
                    steps.push(Step::Offer { release, installed });
                }
            }
        }
        steps
    }

    /// The user answered an `Offer`.
    pub(super) fn answer(
        &mut self,
        release: R,
        installed: bool,
        answer: Answer,
    ) -> Vec<Step<R, P>> {
        match answer {
            Answer::Get if installed => self.download(release, true),
            Answer::Get => vec![Step::OpenPage(release)],
            Answer::Later => Vec::new(),
            Answer::Skip => vec![Step::Skip(release.version().to_owned())],
        }
    }

    fn download(&mut self, release: R, manual: bool) -> Vec<Step<R, P>> {
        let request = self.start(WorkKind::Download, manual);
        let mut steps = Vec::new();
        if manual {
            steps.push(Step::ShowDownloading);
        }
        steps.push(Step::Download(request, release));
        steps
    }

    /// A download finished: install at once when the user asked, otherwise
    /// keep the package until a quiet moment.
    pub(super) fn downloaded(
        &mut self,
        preferences: &Preferences,
        request: u64,
        result: Result<P, String>,
    ) -> Vec<Step<R, P>> {
        let Some(manual) = self.finish(request) else {
            return Vec::new();
        };
        match result {
            Ok(package) if manual => vec![Step::Install(package, InstallMode::Passive)],
            Ok(package) => {
                tracing::info!(version = package.version(), "update ready to install");
                self.ready = Some(package);
                vec![Step::Run(Effect::RefreshTray), self.idle_poll(preferences)]
            }
            Err(text) if manual => {
                tracing::error!(error = %text, "update download failed");
                vec![
                    Step::Run(Effect::RefreshTray),
                    Step::Tell {
                        title: "Update failed",
                        text,
                    },
                ]
            }
            Err(error) => {
                tracing::warn!(%error, "automatic update download failed");
                Vec::new()
            }
        }
    }

    /// The idle poll: install the downloaded update once the user has been
    /// away for long enough, unless something is on screen (`presenting`) or
    /// a restart would lose unapplied edits (`mid_task`).
    pub(super) fn poll_idle(
        &mut self,
        preferences: &Preferences,
        idle: Duration,
        presenting: bool,
        mid_task: bool,
    ) -> Vec<Step<R, P>> {
        if self.ready.is_none() || !preferences.installs() {
            return vec![self.idle_poll(preferences)];
        }
        if mid_task || !is_quiet_moment(idle, presenting) {
            return Vec::new();
        }
        self.install_ready(InstallMode::Silent)
    }

    /// Installs the downloaded update: the tray's "Restart to update" entry,
    /// or a quiet moment.
    pub(super) fn install_ready(&mut self, mode: InstallMode) -> Vec<Step<R, P>> {
        let Some(package) = self.ready.take() else {
            return Vec::new();
        };
        vec![
            Step::Run(Effect::ClearTimer(Timer::UpdateIdle)),
            Step::Install(package, mode),
        ]
    }
}

/// Whether an automatic check is due, given the last one's Unix time and now.
fn check_due(last: Option<u64>, now: u64) -> bool {
    last.is_none_or(|last| now.saturating_sub(last) >= UPDATE_INTERVAL_SECS)
}

/// Whether Plinth may restart itself for an automatic update: the user has
/// been away long enough and is not watching or presenting something.
fn is_quiet_moment(idle: Duration, presenting: bool) -> bool {
    idle >= INSTALL_AFTER_IDLE && !presenting
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Fake(&'static str);

    impl Versioned for Fake {
        fn version(&self) -> &str {
            self.0
        }
    }

    type TestFlow = Flow<Fake, Fake>;
    type TestStep = Step<Fake, Fake>;

    const NEW: Fake = Fake("9.0.0");
    const OLD: Fake = Fake("8.0.0");
    const AWAY: Duration = INSTALL_AFTER_IDLE;

    /// Both opt-ins on.
    fn automatic() -> Preferences {
        Preferences {
            check: true,
            install: true,
            ..Preferences::default()
        }
    }

    fn offer(installed: bool) -> TestStep {
        Step::Offer {
            release: NEW,
            installed,
        }
    }

    fn set(timer: Timer, millis: u32) -> TestStep {
        Step::Run(Effect::SetTimer(timer, millis))
    }

    fn clear(timer: Timer) -> TestStep {
        Step::Run(Effect::ClearTimer(timer))
    }

    fn refresh_tray() -> TestStep {
        Step::Run(Effect::RefreshTray)
    }

    /// A flow with a check in flight, its request 1.
    fn checking(manual: bool) -> TestFlow {
        let mut flow = TestFlow::default();
        let steps = flow.check(&automatic(), manual);
        assert_eq!(steps, [Step::Check(1, Channel::Stable)]);
        flow
    }

    /// A flow with `NEW` downloading on its own, its request 2.
    fn downloading() -> TestFlow {
        let mut flow = checking(false);
        let steps = flow.checked(&automatic(), true, 1, Ok(Some(NEW)));
        assert_eq!(steps, [Step::RecordCheck, Step::Download(2, NEW)]);
        flow
    }

    /// A flow with `NEW` downloaded on its own and waiting.
    fn waiting() -> TestFlow {
        let mut flow = downloading();
        assert_eq!(
            flow.downloaded(&automatic(), 2, Ok(NEW)),
            [refresh_tray(), poll()]
        );
        assert_eq!(flow.ready_version(), Some("9.0.0"));
        flow
    }

    fn poll() -> TestStep {
        set(Timer::UpdateIdle, UPDATE_IDLE_POLL_MS)
    }

    fn first_tick() -> TestStep {
        set(Timer::Update, UPDATE_FIRST_DELAY_MS)
    }

    /// `automatic` on the pre-release channel.
    fn prerelease() -> Preferences {
        Preferences {
            prerelease: true,
            ..automatic()
        }
    }

    #[test]
    fn the_schedule_follows_the_setting_and_the_build() {
        let idle = clear(Timer::UpdateIdle);
        for (preferences, configured, timer) in [
            (automatic(), true, first_tick()),
            (Preferences::default(), true, clear(Timer::Update)),
            (automatic(), false, clear(Timer::Update)),
        ] {
            assert_eq!(
                TestFlow::default().follow(&preferences, configured, false),
                [timer, idle.clone()]
            );
        }
    }

    #[test]
    fn a_new_channel_drops_an_automatic_check_and_its_late_result() {
        let mut flow = checking(false);
        let switched = [Step::ForgetCheck, first_tick(), clear(Timer::UpdateIdle)];
        assert_eq!(flow.follow(&prerelease(), true, true), switched);
        // The new channel is checked while the old worker still runs.
        assert_eq!(
            flow.check(&prerelease(), false),
            [Step::Check(2, Channel::PreRelease)]
        );
        // Back again: both workers are now out of date.
        assert_eq!(flow.follow(&automatic(), true, true), switched);
        assert_eq!(
            flow.check(&automatic(), false),
            [Step::Check(3, Channel::Stable)]
        );
        for late in [1, 2] {
            assert_eq!(flow.checked(&automatic(), true, late, Ok(Some(OLD))), []);
        }
        assert_eq!(
            flow.checked(&automatic(), true, 3, Ok(Some(NEW))),
            [Step::RecordCheck, Step::Download(4, NEW)],
            "the newer request keeps its own result"
        );
    }

    #[test]
    fn a_new_channel_drops_an_automatic_download() {
        let mut flow = downloading();
        flow.follow(&prerelease(), true, true);
        assert_eq!(flow.downloaded(&prerelease(), 2, Ok(NEW)), []);
        assert_eq!(flow.ready_version(), None);
    }

    #[test]
    fn a_new_channel_drops_a_waiting_update_with_its_offer_and_poll() {
        let mut flow = waiting();
        assert_eq!(
            flow.follow(&prerelease(), true, true),
            [
                Step::ForgetCheck,
                refresh_tray(),
                first_tick(),
                clear(Timer::UpdateIdle)
            ]
        );
        assert_eq!(flow.ready_version(), None, "the tray offers nothing");
        assert_eq!(flow.install_ready(InstallMode::Passive), []);
        assert_eq!(
            flow.poll_idle(&prerelease(), AWAY, false, false),
            [clear(Timer::UpdateIdle)]
        );
        let recheck = flow.tick(&prerelease(), 0);
        assert_eq!(recheck[1], Step::Check(3, Channel::PreRelease));
    }

    #[test]
    fn a_new_channel_restarts_the_users_check_and_keeps_their_download() {
        let mut flow = checking(true);
        assert_eq!(
            flow.follow(&prerelease(), true, true),
            [
                Step::ForgetCheck,
                Step::Check(2, Channel::PreRelease),
                first_tick(),
                clear(Timer::UpdateIdle)
            ]
        );
        assert_eq!(flow.checked(&prerelease(), true, 1, Ok(Some(OLD))), []);
        assert_eq!(
            flow.checked(&prerelease(), true, 2, Ok(Some(NEW))),
            [Step::RecordCheck, offer(true)],
            "still the user's"
        );

        flow.answer(NEW, true, Answer::Get);
        flow.follow(&automatic(), true, true);
        assert_eq!(
            flow.downloaded(&automatic(), 3, Ok(NEW)),
            [Step::Install(NEW, InstallMode::Passive)]
        );
    }

    #[test]
    fn turning_the_check_off_drops_work_in_flight_and_stops_a_waiting_install() {
        let off = Preferences {
            check: false,
            ..automatic()
        };
        let idle = [clear(Timer::Update), clear(Timer::UpdateIdle)];
        let mut flow = checking(false);
        assert_eq!(flow.follow(&off, true, false), idle);
        assert_eq!(flow.checked(&off, true, 1, Ok(Some(NEW))), []);
        let mut flow = downloading();
        flow.follow(&off, true, false);
        assert_eq!(flow.downloaded(&off, 2, Ok(NEW)), []);

        let mut flow = checking(true);
        flow.follow(&off, true, false);
        assert_eq!(
            flow.checked(&off, true, 1, Ok(Some(NEW))),
            [Step::RecordCheck, offer(true)],
            "the user's own check goes on"
        );

        let mut flow = waiting();
        assert_eq!(flow.follow(&off, true, false), idle);
        assert_eq!(
            flow.poll_idle(&off, AWAY, false, false),
            [clear(Timer::UpdateIdle)],
            "the install switch alone does not install"
        );
        assert_eq!(flow.ready_version(), Some("9.0.0"), "the tray offers it");
        assert_eq!(
            flow.follow(&automatic(), true, false),
            [first_tick(), poll()],
            "on again, it waits for a quiet moment again"
        );
    }

    #[test]
    fn a_tick_checks_once_a_day_and_always_comes_back() {
        let now = 10 * UPDATE_INTERVAL_SECS;
        let tick = || set(Timer::Update, UPDATE_TICK_MS);
        let recent = Preferences {
            last_check: Some(now - 1),
            ..automatic()
        };
        let mut flow = TestFlow::default();
        assert_eq!(flow.tick(&recent, now), [tick()]);
        assert_eq!(
            flow.tick(&automatic(), now),
            [tick(), Step::Check(1, Channel::Stable)]
        );
        assert_eq!(flow.tick(&automatic(), now), [tick()], "one at a time");
        assert_eq!(
            flow.tick(&Preferences::default(), now),
            [clear(Timer::Update)]
        );
    }

    #[test]
    fn a_missing_or_old_check_is_due() {
        assert!(check_due(None, 1_000));
        assert!(!check_due(Some(1_000), 1_000));
        assert!(!check_due(Some(1_000), 1_000 + UPDATE_INTERVAL_SECS - 1));
        assert!(check_due(Some(1_000), 1_000 + UPDATE_INTERVAL_SECS));
        // A clock that jumped back (last in the future) is not due, and must
        // not panic on the subtraction.
        assert!(!check_due(Some(10_000), 1_000));
    }

    #[test]
    fn a_manual_check_reports_what_an_automatic_one_keeps_quiet() {
        for result in [Err("offline".to_owned()), Ok(None)] {
            let steps = checking(false).checked(&automatic(), true, 1, result.clone());
            assert_eq!(steps, [Step::RecordCheck]);
            let steps = checking(true).checked(&automatic(), true, 1, result);
            assert!(matches!(steps[..], [Step::RecordCheck, Step::Tell { .. }]));
        }
    }

    #[test]
    fn a_found_release_is_offered_unless_it_may_install_itself() {
        let found = |preferences: &Preferences, installed, manual| {
            checking(manual).checked(preferences, installed, 1, Ok(Some(NEW)))
        };
        let ask_first = Preferences {
            install: false,
            ..automatic()
        };
        let skipped = Preferences {
            skipped: Some(NEW.0.to_owned()),
            ..automatic()
        };
        assert_eq!(
            found(&ask_first, true, false),
            [Step::RecordCheck, offer(true)]
        );
        assert_eq!(
            found(&automatic(), true, true),
            [Step::RecordCheck, offer(true)],
            "the user's own check asks"
        );
        assert_eq!(
            found(&automatic(), false, false),
            [Step::RecordCheck, offer(false)],
            "a portable copy cannot replace itself"
        );
        assert_eq!(found(&skipped, true, false), [Step::RecordCheck]);
        assert_eq!(
            found(&skipped, true, true),
            [Step::RecordCheck, offer(true)]
        );
    }

    #[test]
    fn each_answer_to_an_offer_does_what_its_button_says() {
        let answer = |installed, answer| TestFlow::default().answer(NEW, installed, answer);
        assert_eq!(
            answer(true, Answer::Get),
            [Step::ShowDownloading, Step::Download(1, NEW)]
        );
        assert_eq!(answer(false, Answer::Get), [Step::OpenPage(NEW)]);
        assert_eq!(answer(true, Answer::Later), []);
        assert_eq!(answer(true, Answer::Skip), [Step::Skip("9.0.0".to_owned())]);
    }

    #[test]
    fn a_download_the_user_asked_for_installs_or_reports_at_once() {
        let mut flow = TestFlow::default();
        flow.answer(NEW, true, Answer::Get);
        assert_eq!(
            flow.downloaded(&automatic(), 1, Ok(NEW)),
            [Step::Install(NEW, InstallMode::Passive)]
        );
        flow.answer(NEW, true, Answer::Get);
        let steps = flow.downloaded(&automatic(), 2, Err("bad signature".to_owned()));
        assert!(
            matches!(&steps[..], [tray, Step::Tell { .. }] if *tray == refresh_tray()),
            "{steps:?}"
        );
        assert_eq!(flow.ready_version(), None);
    }

    #[test]
    fn a_failed_automatic_download_stays_quiet_and_lets_the_next_check_run() {
        let mut flow = downloading();
        let failed = Err("offline".to_owned());
        assert_eq!(flow.downloaded(&automatic(), 2, failed), []);
        assert_eq!(
            flow.check(&automatic(), false),
            [Step::Check(3, Channel::Stable)]
        );
    }

    #[test]
    fn a_waiting_update_is_offered_rather_than_checked_again() {
        let mut flow = waiting();
        assert_eq!(flow.check(&automatic(), false), []);
        for (preferences, waits) in [(automatic(), true), (Preferences::default(), false)] {
            assert_eq!(
                flow.check(&preferences, true),
                [Step::OfferReady {
                    version: "9.0.0".to_owned(),
                    waits
                }]
            );
        }
        assert_eq!(
            flow.install_ready(InstallMode::Passive),
            [
                clear(Timer::UpdateIdle),
                Step::Install(NEW, InstallMode::Passive)
            ],
            "Restart to update"
        );
        assert_eq!(flow.install_ready(InstallMode::Passive), [], "only once");
    }

    #[test]
    fn a_waiting_update_installs_once_the_user_is_away() {
        let mut flow = waiting();
        let on = automatic();
        let almost = AWAY.saturating_sub(Duration::from_secs(1));
        assert_eq!(flow.poll_idle(&on, almost, false, false), []);
        // A full-screen video or presentation sends no input, but is not away.
        assert_eq!(flow.poll_idle(&on, AWAY * 6, true, false), []);
        assert_eq!(flow.poll_idle(&on, AWAY, false, true), [], "mid-task");
        assert_eq!(
            flow.poll_idle(&on, AWAY, false, false),
            [
                clear(Timer::UpdateIdle),
                Step::Install(NEW, InstallMode::Silent)
            ]
        );
        assert_eq!(
            flow.poll_idle(&on, AWAY, false, false),
            [clear(Timer::UpdateIdle)]
        );
    }

    #[test]
    fn turning_automatic_installs_off_stops_the_poll_and_keeps_the_offer() {
        let off = Preferences {
            install: false,
            ..automatic()
        };
        let mut flow = waiting();
        assert_eq!(
            flow.follow(&off, true, false),
            [first_tick(), clear(Timer::UpdateIdle)]
        );
        assert_eq!(flow.ready_version(), Some("9.0.0"));
        let mut flow = downloading();
        assert_eq!(
            flow.downloaded(&off, 2, Ok(NEW)),
            [refresh_tray(), clear(Timer::UpdateIdle)],
            "offered in the tray, never installed by itself"
        );
        assert_eq!(flow.ready_version(), Some("9.0.0"));
    }

    #[test]
    fn a_result_nothing_waits_for_changes_nothing() {
        let mut flow = TestFlow::default();
        assert_eq!(flow.checked(&automatic(), true, 1, Ok(Some(NEW))), []);
        assert_eq!(flow.downloaded(&automatic(), 1, Ok(NEW)), []);
        assert_eq!(flow.ready_version(), None);
    }
}
