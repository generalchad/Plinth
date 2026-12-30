//! Background STA thread that rasterizes icon-picker glyphs off the UI thread
//! and posts finished batches back to the picker window (ROADMAP D16).

use std::collections::HashSet;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{DeleteObject, HGDIOBJ};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Controls::{
    ImageList_Add, LVIF_IMAGE, LVIF_TEXT, LVM_REDRAWITEMS, NMLVCACHEHINT, NMLVDISPINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SendMessageW, WM_APP};

use crate::render::d2d;
use crate::win32::drag_image::dib;
use crate::win32::icon_picker::{ICON_SIZE, cached_image, icon_key, with_state};
use crate::win32::icon_picker_queue::{GlyphJob, GlyphResult, PickerQueue};

/// Private message posted to the icon picker window when a batch of glyphs is
/// ready to add to its image list.
pub(super) const WM_PICKER_ICONS_READY: u32 = WM_APP + 1;

/// Minimum interval between batch notifications while more jobs stay queued.
const BATCH_INTERVAL: Duration = Duration::from_millis(16);

struct Shared {
    queue: Mutex<PickerQueue>,
    ready: Condvar,
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, PickerQueue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Owns the icon picker's glyph-rasterization thread. Calling [`close`] before
/// detaching window state ensures the worker never posts to a destroyed window.
pub(super) struct PickerWorker {
    shared: Arc<Shared>,
    handle: Option<JoinHandle<()>>,
}

impl PickerWorker {
    pub(super) fn start(window: HWND) -> Option<Self> {
        let shared = Arc::new(Shared {
            queue: Mutex::new(PickerQueue::new()),
            ready: Condvar::new(),
        });
        let worker_shared = Arc::clone(&shared);
        let target = window.0 as isize;
        let handle = thread::Builder::new()
            .name("plinth-picker".into())
            .spawn(move || run_worker(&worker_shared, target))
            .map_err(|error| tracing::warn!(%error, "could not start icon picker worker"))
            .ok()?;
        Some(Self {
            shared,
            handle: Some(handle),
        })
    }

    pub(super) fn bump_generation(&self) -> u64 {
        let mut queue = self.shared.lock();
        queue.bump_generation()
    }

    pub(super) fn set_hint(&self, generation: u64, jobs: Vec<GlyphJob>) {
        let should_wake = !jobs.is_empty();
        {
            let mut queue = self.shared.lock();
            queue.set_hint(generation, jobs);
        }
        if should_wake {
            self.shared.ready.notify_one();
        }
    }

    pub(super) fn enqueue_visible(&self, job: GlyphJob) {
        {
            let mut queue = self.shared.lock();
            queue.enqueue_visible(job);
        }
        self.shared.ready.notify_one();
    }

    pub(super) fn take_finished(&self, generation: u64) -> Vec<GlyphResult> {
        let mut queue = self.shared.lock();
        queue.take_finished(generation)
    }

    pub(super) fn close(&self) {
        {
            let mut queue = self.shared.lock();
            queue.close();
        }
        self.shared.ready.notify_all();
    }
}

impl Drop for PickerWorker {
    fn drop(&mut self) {
        self.close();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn run_worker(shared: &Shared, target: isize) {
    // SAFETY: each worker thread initializes its own single-threaded COM
    // apartment for Direct2D SVG rasterization and releases its thread-local
    // Direct2D objects before returning.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let mut last_post = Instant::now();
    loop {
        let job = {
            let mut queue = shared.lock();
            loop {
                if queue.is_closed() {
                    drop(queue);
                    d2d::release_glyph_rasterizer();
                    return;
                }
                if let Some(job) = queue.pop() {
                    break job;
                }
                queue = shared
                    .ready
                    .wait(queue)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };

        let started = Instant::now();
        let icon = d2d::rasterize(&job.glyph, job.size, job.color)
            .inspect_err(
                |error| tracing::debug!(%error, glyph = %job.key, "could not draw a glyph"),
            )
            .ok();
        let result = GlyphResult {
            generation: job.generation,
            key: job.key,
            icon,
            elapsed_us: started.elapsed().as_micros(),
        };

        let mut queue = shared.lock();
        let batch_due = last_post.elapsed() >= BATCH_INTERVAL;
        if queue.complete(result, batch_due) {
            // SAFETY: posting while holding the mutex guarantees `close()` has
            // not run yet, so `target` is still a live picker window.
            let _ = unsafe {
                PostMessageW(
                    Some(HWND(target as *mut _)),
                    WM_PICKER_ICONS_READY,
                    WPARAM(0),
                    LPARAM(0),
                )
            };
            last_post = Instant::now();
        }
    }
}

/// Supplies a cell's label immediately and either its cached image index or
/// queues the glyph for off-thread rasterization.
pub(super) unsafe fn on_display_info(window: HWND, info: &mut NMLVDISPINFOW) {
    let index = usize::try_from(info.item.iItem).ok().unwrap_or(usize::MAX);
    let wants_text = info.item.mask.0 & LVIF_TEXT.0 != 0;
    let wants_image = info.item.mask.0 & LVIF_IMAGE.0 != 0;
    // SAFETY: the cell and optional job are cloned out under the borrow; the
    // label is copied into the control's own buffer and queuing never invokes
    // Win32.
    unsafe {
        let Some(Some((label, image, job))) = with_state(window, |state| {
            let cell = state.cells.get(index)?;
            let label = wants_text.then(|| cell.label.clone());
            if !wants_image {
                return Some((label, -1, None));
            }
            let set = &state.sets[state.shown];
            let key = icon_key(set.prefix, &cell.name);
            if let Some(cached) = cached_image(&state.images, &key) {
                return Some((label, cached, None));
            }
            let Some(glyph) = set.set.and_then(|icons| icons.glyph(&cell.name)) else {
                state.images.insert(key, -1);
                return Some((label, -1, None));
            };
            let job = GlyphJob {
                generation: state.generation,
                key,
                glyph,
                size: state.chrome.s(ICON_SIZE),
                color: state.chrome.colors.text,
            };
            Some((label, -1, Some(job)))
        }) else {
            return;
        };
        if let Some(label) = label
            && !info.item.pszText.is_null()
        {
            let label: Vec<u16> = label.encode_utf16().collect();
            let capacity = usize::try_from(info.item.cchTextMax).unwrap_or(0).max(1);
            let copy = label.len().min(capacity - 1);
            std::ptr::copy_nonoverlapping(label.as_ptr(), info.item.pszText.0, copy);
            info.item.pszText.0.add(copy).write(0);
        }
        if wants_image {
            info.item.iImage = image;
            if let Some(job) = job {
                let _ = with_state(window, |state| {
                    if let Some(worker) = &state.worker {
                        worker.enqueue_visible(job);
                    }
                });
            }
        }
    }
}

/// Prefetches glyphs for rows coming into view as reported by
/// `LVN_ODCACHEHINT`.
pub(super) unsafe fn on_cache_hint(window: HWND, hint: &NMLVCACHEHINT) {
    // SAFETY: collects uncached jobs under a short borrow with no Win32 calls.
    unsafe {
        let _ = with_state(window, |state| {
            let Some(worker) = &state.worker else {
                return;
            };
            if state.cells.is_empty() {
                return;
            }
            let max = state.cells.len() - 1;
            let from = hint.iFrom.max(0) as usize;
            let to = hint.iTo.max(0) as usize;
            if from > max {
                return;
            }
            let end = to.min(max);
            let set = &state.sets[state.shown];
            let size = state.chrome.s(ICON_SIZE);
            let color = state.chrome.colors.text;
            let generation = state.generation;
            let mut jobs = Vec::with_capacity(end - from + 1);
            for cell in &state.cells[from..=end] {
                let key = icon_key(set.prefix, &cell.name);
                if cached_image(&state.images, &key).is_some() {
                    continue;
                }
                if let Some(glyph) = set.set.and_then(|icons| icons.glyph(&cell.name)) {
                    jobs.push(GlyphJob {
                        generation,
                        key,
                        glyph,
                        size,
                        color,
                    });
                } else {
                    state.images.insert(key, -1);
                }
            }
            worker.set_hint(generation, jobs);
        });
    }
}

/// Adds finished worker glyphs to the image list and redraws matching rows.
pub(super) unsafe fn on_icons_ready(window: HWND) {
    // SAFETY: drains results under a short borrow, updates the image list
    // outside any borrow, writes indices back under a short borrow, and
    // redraws matching rows outside the borrow.
    unsafe {
        let Some((image_list, results)) = with_state(window, |state| {
            let results = state
                .worker
                .as_ref()
                .map(|worker| worker.take_finished(state.generation))
                .unwrap_or_default();
            (state.image_list, results)
        }) else {
            return;
        };
        if results.is_empty() {
            return;
        }
        let mut added = Vec::with_capacity(results.len());
        for result in results {
            let image = result
                .icon
                .and_then(|icon| dib(&icon, false))
                .map_or(-1, |bitmap| {
                    let index = ImageList_Add(image_list, bitmap, None);
                    let _ = DeleteObject(HGDIOBJ(bitmap.0));
                    index
                });
            added.push((result.key, image, result.elapsed_us));
        }
        let Some(Some((list, min_row, max_row))) = with_state(window, |state| {
            let mut updated = HashSet::with_capacity(added.len());
            for (key, image, elapsed_us) in added {
                state.images.insert(key.clone(), image);
                state.icons_drawn += 1;
                state.icon_draw_micros += elapsed_us;
                updated.insert(key);
            }
            let prefix = state.sets[state.shown].prefix;
            let mut min_row = usize::MAX;
            let mut max_row = 0usize;
            for (row, cell) in state.cells.iter().enumerate() {
                if updated.contains(&icon_key(prefix, &cell.name)) {
                    min_row = min_row.min(row);
                    max_row = max_row.max(row);
                }
            }
            if min_row <= max_row {
                state.list.map(|list| (list, min_row, max_row))
            } else {
                None
            }
        }) else {
            return;
        };
        SendMessageW(
            list,
            LVM_REDRAWITEMS,
            Some(WPARAM(min_row)),
            Some(LPARAM(max_row as isize)),
        );
    }
}
