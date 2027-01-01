//! Plays a `Transition` on a space window (ROADMAP D12).
//!
//! The window keeps its running animation in its state, and gets a frame
//! after every composition while it runs (`frame_clock`); each frame takes
//! the transition's frame for now, moves the window to the frame's
//! rect (hiding it while that is empty), and repaints through the frame.
//! Nothing calls into the app per frame. A request that finds an animation
//! heading the other way reverses it from where it is.
//!
//! `Playing` makes every decision and touches no window, so its tests cover
//! them; the functions below it only carry them out.

use std::sync::{
    OnceLock,
    atomic::{AtomicU32, Ordering},
};
use std::time::{Duration, Instant};

use plinth_core::animation::{Effect, PlayEffect};
use plinth_core::geometry::{Point, Rect};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{InvalidateRect, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, IsWindowVisible, SW_HIDE, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow,
};

use crate::render::{Geometry, Play, PreparedScene, Transition, TransitionFrame, Way};
use crate::win32::dpi::window_dpi;
use crate::win32::frame_clock;
use crate::win32::overlay::Overlay;
use crate::win32::runtime;
use crate::win32::space_window::{
    Backing, cancel_glide, clear_handoff, current_rect, handoff_or_drop, on_handoff_frame,
    seat_hidden, set_visual_transform, show, show_backing, store_scene, sync_shadow,
    uses_composition, with_state,
};
use crate::win32::system::{transparency_enabled, work_area_at};

/// What an animation is for, which decides how it ends and what a new rect
/// means while it runs, with what only that purpose carries.
#[derive(Debug, PartialEq)]
enum Purpose<S> {
    /// Hiding or showing: an Out ends hidden. `then` plays once a hide
    /// ends, bringing the window back: the debug window's preview.
    Visibility { then: Option<Play> },
    /// Folding to the title bar or unfolding: the window stays either way.
    /// `deferred` is a scene that arrived while folding: the folded scene
    /// has no items, so the window keeps drawing the unfolded one until the
    /// fold ends.
    Fold { deferred: Option<S> },
    /// A deleted space's window going away: it destroys itself at the end.
    Dying,
}

/// A running animation's decisions: its transition, what it is for, and
/// the frame painted now. Generic over the scene a fold holds back, so the
/// tests need no real one.
#[derive(Debug)]
struct Playing<S> {
    transition: Transition,
    purpose: Purpose<S>,
    frame: TransitionFrame,
}

/// One frame of a running animation (`Playing::step`).
#[derive(Debug, Clone, Copy)]
struct Step {
    frame: TransitionFrame,
    done: bool,
    /// Still in its delay (startup's stagger), so the window stays as it
    /// is, hidden, and not even its blur shows early.
    waiting: bool,
}

/// What a new rect does to a running animation (`Playing::retarget`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Retarget {
    Unchanged,
    Moved,
    EndFold,
}

/// What the window does once an animation ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Shown,
    Hidden,
    Destroyed,
}

/// How an animation ended (`Playing::end`).
#[derive(Debug, PartialEq)]
struct Ending<S> {
    /// Where the window ends up.
    rect: Rect,
    outcome: Outcome,
    /// A scene held back during a fold, to show now.
    scene: Option<S>,
    /// What plays next: a preview's way back.
    then: Option<Play>,
}

impl<S> Playing<S> {
    fn new(play: Play, geometry: Geometry, purpose: Purpose<S>, now: Duration) -> Self {
        let transition = Transition::new(play, geometry, now);
        let frame = transition.frame(now);
        Self {
            transition,
            purpose,
            frame,
        }
    }

    fn way(&self) -> Way {
        self.transition.way()
    }

    fn is_visibility(&self) -> bool {
        matches!(self.purpose, Purpose::Visibility { .. })
    }

    fn is_fold(&self) -> bool {
        matches!(self.purpose, Purpose::Fold { .. })
    }

    fn is_dying(&self) -> bool {
        matches!(self.purpose, Purpose::Dying)
    }

    /// Keeps `scene` for the end of a fold, or hands it back to be shown now.
    fn defer(&mut self, scene: S) -> Option<S> {
        let folding = self.way() == Way::Out;
        match &mut self.purpose {
            Purpose::Fold { deferred } if folding => {
                *deferred = Some(scene);
                None
            }
            _ => Some(scene),
        }
    }

    /// Heads `way` from exactly where it is, unless it already does. Returns
    /// a scene held back during a fold, which an unfold shows at once.
    fn head(&mut self, way: Way, now: Duration) -> Option<S> {
        if self.way() == way {
            return None;
        }
        self.transition.reverse(now);
        match &mut self.purpose {
            Purpose::Fold { deferred } => deferred.take(),
            _ => None,
        }
    }

    /// Sets what plays once a hide ends, or with `None` cancels it. Only a
    /// hide or show has one.
    fn set_then(&mut self, play: Option<Play>) {
        if let Purpose::Visibility { then } = &mut self.purpose {
            *then = play;
        }
    }

    /// Becomes a deleted space's way out, turning around from where it is
    /// if it was arriving. A fold cannot, and returns false: it ends first.
    fn dismiss(&mut self, now: Duration) -> bool {
        if self.is_fold() {
            return false;
        }
        self.head(Way::Out, now);
        self.purpose = Purpose::Dying;
        true
    }

    /// The rect the window has once the animation ends, whichever way it is
    /// going now.
    fn end_rect(&self) -> Rect {
        let geometry = self.transition.geometry();
        if self.is_fold() && self.way() == Way::Out {
            geometry.rolled
        } else {
            geometry.rect
        }
    }

    /// What `rect`, the window's new rect, does to the animation. A hiding,
    /// showing, or dying window ends up there instead, keeping its progress
    /// (`work_area_at` gives the work area of the monitor at a point); a
    /// fold heading there carries on, and any other rect ends a fold.
    fn retarget(
        &mut self,
        rect: Rect,
        dpi: u32,
        work_area_at: impl FnOnce(Point) -> Rect,
    ) -> Retarget {
        if self.is_fold() {
            return if self.end_rect() == rect {
                Retarget::Unchanged
            } else {
                Retarget::EndFold
            };
        }
        if self.transition.geometry().rect == rect {
            return Retarget::Unchanged;
        }
        let play = self.transition.play();
        let geometry = Geometry::for_visibility(rect, work_area_at(rect.center()), &play, dpi);
        self.transition.set_geometry(geometry);
        Retarget::Moved
    }

    /// Moves to `now`.
    fn step(&mut self, now: Duration) -> Step {
        self.frame = self.transition.frame(now);
        Step {
            frame: self.frame,
            done: self.transition.is_done(now),
            waiting: self.transition.is_waiting(now),
        }
    }

    /// Ends the animation where it was going: shown, folded, or unfolded at
    /// its rect, hidden at the rect it will show at again, or destroyed.
    fn end(self) -> Ending<S> {
        let rect = self.end_rect();
        let gone = self.way() == Way::Out;
        let (outcome, scene, then) = match self.purpose {
            Purpose::Visibility { then } if gone => (Outcome::Hidden, None, then),
            Purpose::Visibility { .. } => (Outcome::Shown, None, None),
            Purpose::Fold { deferred } => (Outcome::Shown, deferred, None),
            Purpose::Dying => (Outcome::Destroyed, None, None),
        };
        Ending {
            rect,
            outcome,
            scene,
            then,
        }
    }
}

/// A space window's running animation.
pub(crate) struct Animation {
    playing: Playing<PreparedScene>,
    /// The window the effect draws on beside the space, if it has one.
    overlay: Option<Overlay>,
    /// Windows draws the material flat ("Transparency effects" off), so it
    /// steps aside while a frame leaves the window see-through: a flat
    /// material stayed as a dark box under a fading space (seen 2026-10-18).
    /// A real blur stays: a composition space's follows the frame, and
    /// the accent blur steps at the end.
    flat_material: bool,
    /// The window's frames, which stop when the animation is dropped.
    frames: frame_clock::Subscription,
}

impl Animation {
    pub(crate) fn frame(&self) -> TransitionFrame {
        let mut frame = self.playing.frame;
        frame.contents = !self.overlay.as_ref().is_some_and(Overlay::hides_contents);
        frame
    }

    /// Keeps `scene` for the end of a fold, or hands it back to be shown now.
    pub(crate) fn defer(&mut self, scene: PreparedScene) -> Option<PreparedScene> {
        self.playing.defer(scene)
    }
}

/// The time on the one clock every transition runs on.
pub(super) fn now() -> Duration {
    // Process state: the clock's start, so `Transition` can take plain
    // durations; set on first use and never cleared.
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed()
}

fn is_instant(play: Play) -> bool {
    play.effect.is_none() || play.duration.is_zero()
}

/// Runs `f` on `window`'s running animation, if it has one.
///
/// # Safety
/// As `with_state`: `window` is a live space window, and `f` does not
/// re-enter.
unsafe fn with_animation<R>(window: HWND, f: impl FnOnce(&mut Animation) -> R) -> Option<R> {
    // SAFETY: the caller's contract.
    unsafe { with_state(window, |state| state.animation.as_mut().map(f)) }.flatten()
}

/// Shows or hides `window` with `play`. An animation already running the
/// other way turns around from where it is; one already heading there
/// carries on. An instant play ends either at once instead.
///
/// # Safety
/// `window` is a live space window; call it outside any state borrow.
pub(crate) unsafe fn set_visible(window: HWND, visible: bool, play: Play) {
    let way = if visible { Way::In } else { Way::Out };
    // SAFETY: the caller's contract; the borrows do not re-enter.
    unsafe {
        // A real hide or show (the tray, the hotkey, exit) cancels a
        // preview's way back, so a hidden space stays hidden.
        with_animation(window, |animation| animation.playing.set_then(None));
        if !is_instant(play) && turn_around(window, Playing::is_visibility, way) {
            return;
        }
        // A fold still running ends first, so the window hides at its folded
        // or unfolded rect and shows there again.
        finish(window);
    }
    // SAFETY: a plain visibility query on a live window.
    let shown = unsafe { IsWindowVisible(window) }.as_bool();
    if shown == visible {
        return;
    }
    let Some(rect) = current_rect(window) else {
        return;
    };
    if is_instant(play) {
        // SAFETY: a live window owned by this thread.
        unsafe {
            if visible {
                show(window);
            } else {
                clear_handoff(window);
                let _ = ShowWindow(window, SW_HIDE);
            }
        }
        return;
    }
    let geometry =
        Geometry::for_visibility(rect, work_area_at(rect.center()), &play, window_dpi(window));
    let purpose = Purpose::Visibility { then: None };
    // SAFETY: the caller's contract.
    unsafe { start(window, Play { way, ..play }, geometry, purpose) };
}

/// Plays `out` on a shown `window` and then `back`, leaving it shown where
/// it was: the debug window's preview of an effect. Pressed again mid-way,
/// it turns around like any hide or show. It never touches the model.
///
/// # Safety
/// `window` is a live space window; call it outside any state borrow.
pub(crate) unsafe fn preview(window: HWND, out: Play, back: Play) {
    let set_then = |play| {
        // SAFETY: the caller's contract; the borrow does not re-enter.
        unsafe { with_animation(window, |animation| animation.playing.set_then(play)) };
    };
    // SAFETY: the caller's contract; the borrow does not re-enter.
    let heading = unsafe {
        with_animation(window, |animation| {
            let playing = &animation.playing;
            playing.is_visibility().then(|| playing.way())
        })
    }
    .flatten();
    match heading {
        // Leaving: come straight back instead, and stay.
        Some(Way::Out) => {
            set_then(None);
            // SAFETY: the caller's contract.
            unsafe { turn_around(window, Playing::is_visibility, Way::In) };
        }
        // Coming back: leave again, and come back once more after.
        Some(Way::In) => {
            // SAFETY: the caller's contract.
            unsafe { turn_around(window, Playing::is_visibility, Way::Out) };
            set_then(Some(back));
        }
        None => {
            // SAFETY: a plain visibility query on a live window.
            if is_instant(out) || !unsafe { IsWindowVisible(window) }.as_bool() {
                return;
            }
            // SAFETY: the caller's contract.
            unsafe { set_visible(window, false, out) };
            set_then(Some(back));
        }
    }
}

/// Folds `window` to `rect` (its title bar) or unfolds it to `rect` with
/// `play`, whose way says which. A fold already running the other way turns
/// around.
///
/// # Safety
/// `window` is a live space window; call it outside any state borrow.
pub(crate) unsafe fn fold(window: HWND, rect: Rect, play: Play) {
    // SAFETY: the caller's contract.
    if unsafe { turn_around(window, Playing::is_fold, play.way) } {
        return;
    }
    // A space folded while it hides or shows just ends up at the new rect.
    // SAFETY: the caller's contract.
    if unsafe { retarget(window, rect) } {
        return;
    }
    let Some(current) = current_rect(window) else {
        return;
    };
    if current == rect {
        return;
    }
    if is_instant(play) {
        // SAFETY: the caller's contract.
        unsafe {
            move_to(window, rect);
            let _ = InvalidateRect(Some(window), None, false);
        }
        return;
    }
    let work_area = work_area_at(rect.center());
    let dpi = window_dpi(window);
    let geometry = match play.way {
        Way::Out => Geometry::for_fold(current, rect, work_area, dpi),
        Way::In => Geometry::for_fold(rect, current, work_area, dpi),
    };
    let purpose = Purpose::Fold { deferred: None };
    // SAFETY: the caller's contract.
    unsafe { start(window, play, geometry, purpose) };
}

/// Plays `play` on a deleted space's `window`, then destroys it. A space
/// still arriving turns around from where it is; a fold ends first. A
/// hidden window, or an instant play, is destroyed at once.
///
/// # Safety
/// `window` is a live space window the runtime no longer lists as a space;
/// call it outside any state borrow.
pub(crate) unsafe fn dismiss(window: HWND, play: Play) {
    let now = now();
    // SAFETY: the caller's contract; the borrow does not re-enter.
    let dying = unsafe { with_animation(window, |animation| animation.playing.dismiss(now)) };
    if dying == Some(true) {
        return;
    }
    // SAFETY: the caller's contract.
    unsafe { finish(window) };
    // SAFETY: a plain visibility query on a live window.
    let shown = unsafe { IsWindowVisible(window) }.as_bool();
    let rect = current_rect(window).filter(|_| shown && !is_instant(play));
    let Some(rect) = rect else {
        clear_handoff(window);
        // SAFETY: the caller's contract.
        unsafe { destroy(window) };
        return;
    };
    let geometry =
        Geometry::for_visibility(rect, work_area_at(rect.center()), &play, window_dpi(window));
    let play = Play {
        way: Way::Out,
        ..play
    };
    // SAFETY: the caller's contract.
    unsafe { start(window, play, geometry, Purpose::Dying) };
}

/// Destroys a dying window and drops it from the runtime's list.
unsafe fn destroy(window: HWND) {
    runtime::forget_dying(window);
    // SAFETY: the caller's contract: a window of this thread no state borrow
    // holds. It frees its own state in WM_NCDESTROY.
    unsafe {
        let _ = DestroyWindow(window);
    }
}

/// Turns a running animation `for_this` purpose around if it is not already
/// heading `way`. Returns whether one was running.
unsafe fn turn_around(
    window: HWND,
    for_this: fn(&Playing<PreparedScene>) -> bool,
    way: Way,
) -> bool {
    let now = now();
    // SAFETY: the caller's contract; the borrow does not re-enter.
    let turned = unsafe {
        with_animation(window, |animation| {
            let playing = &mut animation.playing;
            for_this(playing).then(|| playing.head(way, now))
        })
    }
    .flatten();
    let Some(scene) = turned else {
        return false;
    };
    // Unfolding again shows the newest scene at once.
    if let Some(scene) = scene {
        // SAFETY: the caller's contract; the borrow does not re-enter.
        unsafe { store_scene(window, scene) };
    }
    true
}

/// A fresh seed for a starting play, mixing a counter with the clock so
/// spaces starting on the same frame still differ and runs never repeat.
fn next_seed(now: Duration) -> u32 {
    // Process state: incremented per play so simultaneous starts differ.
    static NEXT: AtomicU32 = AtomicU32::new(0x9E37_79B1);
    let count = NEXT.fetch_add(0x9E37_79B1, Ordering::Relaxed);
    let nanos = now.as_nanos() as u32;
    count ^ nanos ^ ((now.as_nanos() >> 32) as u32)
}

fn resolve_effect(effect: PlayEffect, composed: bool) -> PlayEffect {
    if effect == PlayEffect::Builtin(Effect::BlackHole) && !composed {
        PlayEffect::Builtin(Effect::Fade)
    } else {
        effect
    }
}

unsafe fn start(window: HWND, mut play: Play, geometry: Geometry, purpose: Purpose<PreparedScene>) {
    clear_handoff(window);
    cancel_glide(window);
    play.seed = next_seed(now());
    play.effect = resolve_effect(play.effect, uses_composition(window));
    let folded = matches!(purpose, Purpose::Fold { .. }).then_some(geometry.rolled);
    seat_hidden(window);
    let overlay = Overlay::for_play(window, geometry.rect, geometry.dpi, &play, folded);
    let flat_material = transparency_enabled() == Some(false);
    // Every caller ends a running animation first; drop any leftover outside
    // the borrow before the new frame subscription replaces it.
    // SAFETY: the caller's contract; the borrow does not re-enter.
    let previous = unsafe { with_state(window, |state| state.animation.take()) }.flatten();
    debug_assert!(previous.is_none(), "animation started over running one");
    drop(previous);
    // Snapshot capture and overlay creation can take several refreshes.
    // Start the motion only once the first frame can be drawn.
    let now = now();
    let animation = Animation {
        playing: Playing::new(play, geometry, purpose, now),
        overlay,
        flat_material,
        frames: frame_clock::Subscription::new(window),
    };
    // SAFETY: the caller's contract; the borrow does not re-enter.
    unsafe {
        with_state(window, |state| state.animation = Some(animation));
        advance(window, now);
    }
}

/// A replacement overlay must be on screen before the space disappears.
/// Hiding first exposed the desktop for the duration of the first paint.
unsafe fn draw_overlay(window: HWND, frame: TransitionFrame, now: Duration) {
    // SAFETY: the caller's contract; the borrow does not re-enter.
    let overlay = unsafe { with_animation(window, |animation| animation.overlay.take()) }.flatten();
    let Some(mut overlay) = overlay else {
        return;
    };
    let hide = overlay.draw(&frame, now.as_secs_f32());
    // SAFETY: restore the overlay before ShowWindow can send messages.
    unsafe {
        with_animation(window, |animation| animation.overlay = Some(overlay));
        if hide && IsWindowVisible(window).as_bool() {
            let _ = ShowWindow(window, SW_HIDE);
            sync_shadow(window);
        }
    }
}

/// Keeps the animation's overlay on its space once it ends up at `rect`
/// instead: the overlay follows it, or is made again for a new size. It is
/// taken out of the state meanwhile, as in `draw_overlay`.
///
/// # Safety
/// As `draw_overlay`.
unsafe fn follow_overlay(window: HWND, rect: Rect) {
    // SAFETY: the caller's contract; the borrow does not re-enter.
    let taken = unsafe {
        with_animation(window, |a| {
            let play = a.playing.transition.play();
            let dpi = a.playing.transition.geometry().dpi;
            let folded = matches!(a.playing.purpose, Purpose::Fold { .. })
                .then_some(a.playing.transition.geometry().rolled);
            a.overlay.take().map(|overlay| (overlay, play, dpi, folded))
        })
    }
    .flatten();
    let Some((mut overlay, play, dpi, folded)) = taken else {
        return;
    };
    let overlay = if overlay.follow(rect) {
        Some(overlay)
    } else {
        drop(overlay);
        Overlay::for_play(window, rect, dpi, &play, folded)
    };
    // SAFETY: as above.
    unsafe { with_animation(window, |animation| animation.overlay = overlay) };
}

/// Re-captures any snapshot held by `window`'s active overlay and redraws it.
pub(crate) fn refresh_overlay(window: HWND) {
    let now = now();
    // SAFETY: taken out before `refresh_snapshot` borrows window state.
    let taken = unsafe {
        with_animation(window, |a| {
            a.overlay.take().map(|o| (o, a.playing.step(now)))
        })
    }
    .flatten();
    let Some((mut overlay, step)) = taken else {
        return;
    };
    let redraw = (!step.waiting && !step.done).then_some((&step.frame, now.as_secs_f32()));
    overlay.refresh_snapshot(window, redraw);
    // SAFETY: put back unless a new transition replaced it while refreshing.
    unsafe { with_animation(window, |a| _ = a.overlay.get_or_insert(overlay)) };
}

/// Advances `window`'s animation to now, and ends it once done.
///
/// # Safety
/// `window` is a live space window, handling `messages::FRAME`.
pub(crate) unsafe fn on_frame(window: HWND) {
    on_handoff_frame(window);
    // SAFETY: the caller's contract.
    unsafe { advance(window, now()) };
}

unsafe fn advance(window: HWND, now: Duration) {
    // SAFETY: the caller's contract; the borrow does not re-enter.
    let step = unsafe {
        with_animation(window, |a| {
            let (replaces, final_overlay) = a.overlay.as_ref().map_or((false, false), |o| {
                (o.hides_window(), o.needs_final_frame(a.playing.way()))
            });
            (
                a.playing.step(now),
                a.flat_material,
                replaces,
                final_overlay,
            )
        })
    };
    let Some((step, flat_material, replaces, final_overlay)) = step else {
        return;
    };
    // SAFETY: the caller's contract.
    unsafe {
        if step.done {
            if final_overlay && !step.waiting {
                draw_overlay(window, step.frame, now);
            }
            finish(window);
        } else if !step.waiting {
            if !replaces {
                apply(window, step.frame, flat_material);
            }
            draw_overlay(window, step.frame, now);
        }
    }
}

/// Ends `window`'s animation where it was going (`Playing::end`).
unsafe fn finish(window: HWND) {
    // SAFETY: the caller's contract; the borrow does not re-enter.
    let Some(Animation {
        playing,
        overlay,
        frames,
        ..
    }) = unsafe { with_state(window, |state| state.animation.take()) }.flatten()
    else {
        return;
    };
    drop(frames);
    let Ending {
        rect,
        outcome,
        scene,
        then,
    } = playing.end();
    // SAFETY: the caller's contract.
    unsafe {
        set_visual_transform(window, None);
        if let Some(scene) = scene {
            store_scene(window, scene);
        }
        if outcome == Outcome::Destroyed {
            drop(overlay);
            destroy(window);
            return;
        }
        if outcome == Outcome::Hidden {
            // Hide first so moving never flashes the rest rect for a frame.
            let _ = ShowWindow(window, SW_HIDE);
            move_to(window, rect);
            show_backing(window, Backing::WHOLE);
            sync_shadow(window);
            let _ = InvalidateRect(Some(window), None, false);
            drop(overlay);
            if let Some(back) = then {
                set_visible(window, true, back);
                return;
            }
        } else {
            move_to(window, rect);
            show_backing(window, Backing::WHOLE);
            if !IsWindowVisible(window).as_bool() {
                show(window);
            }
            sync_shadow(window);
            let _ = RedrawWindow(Some(window), None, None, RDW_INVALIDATE | RDW_UPDATENOW);
            handoff_or_drop(window, overlay);
        }
    }
    runtime::space_left();
}

/// Retargets `window` to `rect`; true if handled, false to move now.
pub(crate) unsafe fn retarget(window: HWND, rect: Rect) -> bool {
    let dpi = window_dpi(window);
    // SAFETY: the caller's contract; reading work area sends no messages.
    let retarget = unsafe {
        with_animation(window, |animation| {
            animation.playing.retarget(rect, dpi, work_area_at)
        })
    };
    match retarget {
        Some(Retarget::Unchanged) => true,
        Some(Retarget::Moved) => {
            // SAFETY: the caller's contract.
            unsafe { follow_overlay(window, rect) };
            true
        }
        Some(Retarget::EndFold) => {
            // SAFETY: the caller's contract.
            unsafe { finish(window) };
            false
        }
        None => false,
    }
}

/// Whether `window` is a deleted space's, playing its way out, so its
/// input no longer reaches the app.
pub(crate) fn is_dying(window: HWND) -> bool {
    // SAFETY: the borrow does not re-enter.
    unsafe { with_animation(window, |animation| animation.playing.is_dying()) }.unwrap_or(false)
}

/// Whether `window` is on its way out (hiding, folding away its items, or
/// deleted), so it takes no drops.
pub(crate) fn is_leaving(window: HWND) -> bool {
    // SAFETY: space windows and the desktop layer share this state; the
    // borrow does not re-enter.
    unsafe { with_animation(window, |animation| animation.playing.way() == Way::Out) }
        .unwrap_or(false)
}

/// Puts `window` where `frame` says, hidden while the frame's rect is empty,
/// and repaints it through the frame. While the frame leaves the window
/// see-through, a `flat_material` steps aside.
unsafe fn apply(window: HWND, frame: TransitionFrame, flat_material: bool) {
    // SAFETY: a live window owned by this thread; SetWindowPos sends only
    // WM_WINDOWPOSCHANGING and WM_SIZE, which do not reach the app.
    unsafe {
        if frame.rect.is_empty() {
            let _ = ShowWindow(window, SW_HIDE);
            sync_shadow(window);
            return;
        }
        move_to(window, frame.rect);
        set_visual_transform(window, frame.transform);
        show_backing(
            window,
            Backing {
                material: frame.covers_window() || !flat_material,
            },
        );
        if !IsWindowVisible(window).as_bool() {
            show(window);
        }
        // Paint now rather than at the next idle moment, so the window never
        // shows the previous frame at the new size.
        let _ = RedrawWindow(Some(window), None, None, RDW_INVALIDATE | RDW_UPDATENOW);
        // A move has synced it already; a fade moves nothing.
        sync_shadow(window);
    }
}

unsafe fn move_to(window: HWND, rect: Rect) {
    // SAFETY: as in `apply`.
    unsafe {
        let _ = SetWindowPos(
            window,
            None,
            rect.x,
            rect.y,
            rect.width.max(1),
            rect.height.max(1),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plinth_core::animation::Edge;

    /// A scene, as far as `Playing` cares.
    type Scene = u32;

    const SPACE: Rect = Rect::new(300, 100, 240, 160);
    const TITLE: Rect = Rect::new(300, 100, 240, 28);
    const WORK_AREA: Rect = Rect::new(0, 0, 1920, 1040);

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn play(way: Way) -> Play {
        Play {
            effect: PlayEffect::Builtin(Effect::Fade),
            way,
            duration: ms(200),
            delay: Duration::ZERO,
            detail: 5,
            edge: Edge::Auto,
            seed: 0,
        }
    }

    fn showing(way: Way) -> Playing<Scene> {
        let play = play(way);
        let geometry = Geometry::for_visibility(SPACE, WORK_AREA, &play, 96);
        Playing::new(play, geometry, Purpose::Visibility { then: None }, ms(0))
    }

    fn folding(way: Way) -> Playing<Scene> {
        let play = Play {
            effect: PlayEffect::Builtin(Effect::Roll),
            ..play(way)
        };
        let geometry = Geometry::for_fold(SPACE, TITLE, WORK_AREA, 96);
        Playing::new(play, geometry, Purpose::Fold { deferred: None }, ms(0))
    }

    #[test]
    fn a_fold_holds_back_a_scene_until_it_turns_or_ends() {
        let mut fold = folding(Way::Out);
        assert_eq!(fold.defer(7), None, "held back while folding");
        assert_eq!(fold.head(Way::In, ms(50)), Some(7), "an unfold shows it");
        assert_eq!(fold.defer(8), Some(8), "unfolding draws it at once");

        let mut fold = folding(Way::Out);
        fold.defer(9);
        let ending = fold.end();
        assert_eq!(ending.scene, Some(9));
        assert_eq!((ending.rect, ending.outcome), (TITLE, Outcome::Shown));
    }

    #[test]
    fn only_a_fold_holds_back_a_scene() {
        assert_eq!(showing(Way::Out).defer(1), Some(1));
        assert_eq!(showing(Way::In).defer(1), Some(1));
    }

    #[test]
    fn heading_the_way_it_goes_changes_nothing() {
        let mut show = showing(Way::In);
        let before = show.step(ms(80)).frame;
        assert_eq!(show.head(Way::In, ms(80)), None);
        assert_eq!(show.way(), Way::In);
        assert_eq!(show.step(ms(80)).frame, before);
        show.head(Way::Out, ms(80));
        assert_eq!(show.way(), Way::Out, "the other way turns it around");
        assert_eq!(show.step(ms(80)).frame, before, "from the very frame");
    }

    #[test]
    fn a_hide_ends_hidden_and_plays_a_previews_way_back() {
        let mut hide = showing(Way::Out);
        hide.set_then(Some(play(Way::In)));
        let ending = hide.end();
        assert_eq!(ending.outcome, Outcome::Hidden);
        assert_eq!(ending.then, Some(play(Way::In)));
        assert_eq!(ending.rect, SPACE, "hidden where it shows again");
    }

    #[test]
    fn a_turned_preview_ends_shown_with_nothing_after() {
        let mut hide = showing(Way::Out);
        hide.set_then(Some(play(Way::In)));
        hide.head(Way::In, ms(50));
        let ending = hide.end();
        assert_eq!(ending.outcome, Outcome::Shown);
        assert_eq!(ending.then, None);
    }

    #[test]
    fn only_a_hide_or_show_has_a_way_back() {
        let mut fold = folding(Way::Out);
        fold.set_then(Some(play(Way::In)));
        assert_eq!(fold.end().then, None);
    }

    #[test]
    fn a_deleted_space_arriving_turns_around_and_is_destroyed() {
        let mut show = showing(Way::In);
        assert!(show.dismiss(ms(50)));
        assert!(show.is_dying());
        assert_eq!(show.way(), Way::Out);
        assert_eq!(show.end().outcome, Outcome::Destroyed);
    }

    #[test]
    fn a_fold_ends_before_its_space_is_dismissed() {
        let mut fold = folding(Way::Out);
        assert!(!fold.dismiss(ms(50)));
        assert!(fold.is_fold());
    }

    #[test]
    fn a_new_rect_moves_a_hide_or_show_and_keeps_its_progress() {
        let mut show = showing(Way::In);
        let moved = SPACE.offset(100, 50);
        let before = show.step(ms(100));
        assert_eq!(show.retarget(SPACE, 96, |_| WORK_AREA), Retarget::Unchanged);
        assert_eq!(show.retarget(moved, 96, |_| WORK_AREA), Retarget::Moved);
        let after = show.step(ms(100));
        assert_eq!(after.frame.shown, before.frame.shown);
        assert_eq!(after.frame.rect, moved);
        assert_eq!(show.end().rect, moved);
    }

    #[test]
    fn a_fold_keeps_its_own_rect_and_ends_for_any_other() {
        let mut fold = folding(Way::Out);
        assert_eq!(fold.retarget(TITLE, 96, |_| WORK_AREA), Retarget::Unchanged);
        assert_eq!(fold.retarget(SPACE, 96, |_| WORK_AREA), Retarget::EndFold);
        let mut unfold = folding(Way::In);
        assert_eq!(
            unfold.retarget(SPACE, 96, |_| WORK_AREA),
            Retarget::Unchanged
        );
    }

    #[test]
    fn a_step_reports_the_delay_and_the_end() {
        let delayed = Play {
            delay: ms(100),
            ..play(Way::In)
        };
        let geometry = Geometry::for_visibility(SPACE, WORK_AREA, &delayed, 96);
        let mut show: Playing<Scene> =
            Playing::new(delayed, geometry, Purpose::Visibility { then: None }, ms(0));
        let waiting = show.step(ms(50));
        assert!(waiting.waiting && !waiting.done);
        assert!(show.step(ms(300)).done);
        assert_eq!(
            show.frame.opacity, 1.0,
            "the painted frame is the last step"
        );
    }

    #[test]
    fn next_seed_varies_on_the_same_frame() {
        assert_ne!(next_seed(ms(10)), next_seed(ms(10)));
    }

    #[test]
    fn black_hole_falls_back_to_fade_without_composition() {
        assert_eq!(
            resolve_effect(PlayEffect::Builtin(Effect::BlackHole), true),
            PlayEffect::Builtin(Effect::BlackHole)
        );
        assert_eq!(
            resolve_effect(PlayEffect::Builtin(Effect::BlackHole), false),
            PlayEffect::Builtin(Effect::Fade)
        );
        assert_eq!(
            resolve_effect(PlayEffect::Builtin(Effect::Fade), false),
            PlayEffect::Builtin(Effect::Fade)
        );
        let custom = PlayEffect::Custom {
            recipe: plinth_core::animation::Recipe::default(),
            pace: plinth_core::animation::Pace::default(),
        };
        assert_eq!(resolve_effect(custom, false), custom);
        assert!(!is_instant(Play {
            effect: custom,
            ..play(Way::In)
        }));
    }
}
