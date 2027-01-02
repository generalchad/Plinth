//! Pure frame math for item glide transitions on sort, Arrange, and lens
//! updates (ROADMAP F-95).
//!
//! Compares two `PreparedScene`s keyed by `ItemVisual::id`:
//! - items present in both scenes with different rects glide smoothly from
//!   their previous (or mid-flight interpolated) position to their new rect;
//! - newly appearing items scale and fade gently into place;
//! - deleted items crumple away (shrinking, tilting slightly, and fading out)
//!   using a pre-encoded snapshot so painting allocates nothing.

use std::collections::HashMap;
use std::time::Duration;

use plinth_core::geometry::Rect;

use super::d2d::ItemText;
use super::math::{hash, lerp, unit};
use super::{ItemVisual, PreparedScene, SpaceScene};

/// Duration of an item glide / crumple transition.
pub(crate) const GLIDE_DURATION: Duration = Duration::from_millis(220);
/// Starting uniform scale of a newly appearing item.
const ARRIVE_SCALE: f32 = 0.88;
/// Ending uniform scale of a crumpling (deleted) item.
const CRUMPLE_END_SCALE: f32 = 0.15;
/// Maximum deterministic crumble tilt angle in degrees.
const CRUMPLE_MAX_TILT_DEG: f32 = 14.0;
/// Cap on simultaneous crumpling items so bulk 50k-file filter clears stay fast.
const MAX_DEPARTING: usize = 64;

/// How one item in the current scene moves during a glide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ItemMotion {
    /// Unchanged rect: draws directly at its destination rect.
    Still,
    /// Gliding from `from` to its current `ItemVisual::rect`.
    Move(Rect),
    /// Newly added item scaling and fading into place.
    Arrive,
}

/// Visual pose of one item on a single glide frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ItemPose {
    pub rect: Rect,
    pub scale: f32,
    pub opacity: f32,
    pub rotation_deg: f32,
}

impl ItemPose {
    pub(crate) fn is_identity(self) -> bool {
        self.scale >= 0.999 && self.opacity >= 0.999 && self.rotation_deg.abs() < 0.01
    }
}

/// Snapshot of an item removed from the scene so it can crumple away cleanly
/// without allocating during `WM_PAINT`.
#[derive(Debug, Clone)]
pub(crate) struct DepartingItem {
    pub(crate) visual: ItemVisual,
    label: Vec<u16>,
    lines: u8,
    cells: Vec<Vec<u16>>,
    start_rect: Rect,
    tilt_deg: f32,
}

impl DepartingItem {
    pub(crate) fn text(&self) -> ItemText<'_> {
        ItemText {
            label: &self.label,
            lines: self.lines,
            cells: &self.cells,
        }
    }

    pub(crate) fn pose(&self, t: f32) -> ItemPose {
        let t = t.clamp(0.0, 1.0);
        let shrink = t * t * t;
        let scale = lerp(1.0, CRUMPLE_END_SCALE, shrink);
        let opacity = (1.0 - t).powf(1.5).clamp(0.0, 1.0);
        let rotation_deg = self.tilt_deg * t * t;
        ItemPose {
            rect: self.start_rect,
            scale,
            opacity,
            rotation_deg,
        }
    }
}

/// Active transition between two scenes' item layouts.
#[derive(Debug)]
pub(crate) struct ItemGlide {
    started: Duration,
    duration: Duration,
    /// Parallel to the current scene's `items` slice for O(1) paint lookup.
    motions: Vec<ItemMotion>,
    /// Deleted items crumpling away behind the live items.
    departing: Vec<DepartingItem>,
}

impl ItemGlide {
    /// Updates or starts a glide when `next` replaces `previous` at `now`.
    ///
    /// - If `current` is already running and `next` has the exact same item IDs
    ///   and target rects (e.g. a hover or selection repaint mid-glide), keeps
    ///   `current` running untouched so hover never snaps moving items.
    /// - If items moved, appeared, or departed and gliding is eligible, returns
    ///   a new `ItemGlide` seeded from every item's live position at `now`
    ///   (eliminating jumps when interrupted mid-glide).
    /// - Returns `None` when gliding is ineligible or nothing moved/changed.
    pub(crate) fn follow(
        current: Option<Self>,
        previous: Option<&PreparedScene>,
        next: &PreparedScene,
        now: Duration,
    ) -> Option<Self> {
        let prev = previous?;
        let old_scene = prev.scene();
        let new_scene = next.scene();
        if !eligible(old_scene, new_scene) {
            return None;
        }

        let live = current.filter(|glide| !glide.is_done(now));
        if let Some(active) = live.as_ref()
            && same_item_geometry(&old_scene.items, &new_scene.items)
            && active.motions.len() == new_scene.items.len()
        {
            return live;
        }

        // Map every previous item's live position at `now` by id.
        let mut prev_positions: HashMap<u64, Rect> = HashMap::with_capacity(
            old_scene.items.len() + live.as_ref().map_or(0, |g| g.departing.len()),
        );
        if let Some(active) = &live {
            let t = active.progress(now);
            for dep in &active.departing {
                prev_positions.insert(dep.visual.id, dep.start_rect);
            }
            for (idx, item) in old_scene.items.iter().enumerate() {
                let motion = active
                    .motions
                    .get(idx)
                    .copied()
                    .unwrap_or(ItemMotion::Still);
                let pose = item_pose(item.rect, motion, t);
                prev_positions.insert(item.id, pose.rect);
            }
        } else {
            for item in &old_scene.items {
                prev_positions.insert(item.id, item.rect);
            }
        }

        let overlap = new_scene
            .items
            .iter()
            .any(|item| prev_positions.contains_key(&item.id));
        if !overlap
            && old_scene.title != new_scene.title
            && !old_scene.items.is_empty()
            && !new_scene.items.is_empty()
        {
            // Browsing into another subfolder or replacing every item under a
            // new title should not crumple the previous folder's contents.
            return None;
        }

        let mut new_ids: HashMap<u64, ()> = HashMap::with_capacity(new_scene.items.len());
        let mut any_change = false;
        let mut motions = Vec::with_capacity(new_scene.items.len());
        for item in &new_scene.items {
            new_ids.insert(item.id, ());
            let motion = match prev_positions.get(&item.id).copied() {
                Some(from) if from != item.rect => {
                    any_change = true;
                    ItemMotion::Move(from)
                }
                Some(_) => ItemMotion::Still,
                None => {
                    any_change = true;
                    ItemMotion::Arrive
                }
            };
            motions.push(motion);
        }

        let mut departing = Vec::new();
        for (idx, item) in old_scene.items.iter().enumerate() {
            if new_ids.contains_key(&item.id) {
                continue;
            }
            if departing.len() >= MAX_DEPARTING {
                break;
            }
            let start_rect = prev_positions.get(&item.id).copied().unwrap_or(item.rect);
            let (label, lines, cells) = prev.item_parts(idx);
            let mut visual = item.clone();
            visual.rect = start_rect;
            departing.push(DepartingItem {
                visual,
                label: label.to_vec(),
                lines,
                cells: cells.to_vec(),
                start_rect,
                tilt_deg: tilt_for(item.id),
            });
            any_change = true;
        }

        if !any_change {
            return None;
        }

        Some(Self {
            started: now,
            duration: GLIDE_DURATION,
            motions,
            departing,
        })
    }

    /// Linear progress `t` in `[0, 1]` at `now`.
    pub(crate) fn progress(&self, now: Duration) -> f32 {
        if self.duration.is_zero() {
            return 1.0;
        }
        let elapsed = now.saturating_sub(self.started).as_secs_f32();
        (elapsed / self.duration.as_secs_f32()).clamp(0.0, 1.0)
    }

    pub(crate) fn is_done(&self, now: Duration) -> bool {
        now.saturating_sub(self.started) >= self.duration
    }

    pub(crate) fn motions(&self) -> &[ItemMotion] {
        &self.motions
    }

    pub(crate) fn departing(&self) -> &[DepartingItem] {
        &self.departing
    }

    /// Icon IDs referenced by currently crumpling items so `Painter` keeps
    /// their GPU bitmaps alive until the glide completes.
    pub(crate) fn departing_icon_ids(&self) -> Vec<u64> {
        self.departing
            .iter()
            .filter_map(|dep| dep.visual.icon.as_ref().map(super::Icon::id))
            .collect()
    }
}

/// Evaluates one live item's pose at linear progress `t` in `[0, 1]`.
pub(crate) fn item_pose(target: Rect, motion: ItemMotion, t: f32) -> ItemPose {
    let t = t.clamp(0.0, 1.0);
    let eased = ease_out_cubic(t);
    match motion {
        ItemMotion::Still => ItemPose {
            rect: target,
            scale: 1.0,
            opacity: 1.0,
            rotation_deg: 0.0,
        },
        ItemMotion::Move(from) => ItemPose {
            rect: from.lerp(target, eased),
            scale: 1.0,
            opacity: 1.0,
            rotation_deg: 0.0,
        },
        ItemMotion::Arrive => ItemPose {
            rect: target,
            scale: lerp(ARRIVE_SCALE, 1.0, eased),
            opacity: eased,
            rotation_deg: 0.0,
        },
    }
}

fn eligible(old: &SpaceScene, new: &SpaceScene) -> bool {
    new.glide_items
        && new.chrome
        && old.chrome
        && !old.folded
        && !new.folded
        && old.item_layout == new.item_layout
        && old.metrics == new.metrics
        && old.scroll_offset == new.scroll_offset
        && old.marquee.is_none()
        && new.marquee.is_none()
        && old.editing_item.is_none()
        && new.editing_item.is_none()
        && (!old.items.is_empty() || !new.items.is_empty())
}

fn same_item_geometry(a: &[ItemVisual], b: &[ItemVisual]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(left, right)| left.id == right.id && left.rect == right.rect)
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

fn tilt_for(id: u64) -> f32 {
    let sample = unit(hash(id as u32, (id >> 32) as u32, 0xC80F_7101));
    (sample * 2.0 - 1.0) * CRUMPLE_MAX_TILT_DEG
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{
        DropInto, ItemLayout, ItemMetrics, ItemState, Masking, ScrollThumbStyle, SpaceStyle,
    };
    use plinth_core::theme::{Color, EditColors};

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    fn item(id: u64, x: i32, y: i32) -> ItemVisual {
        ItemVisual {
            id,
            rect: Rect::new(x, y, 74, 62),
            label: format!("Item {id}"),
            icon: None,
            state: ItemState::Normal,
            hovered: false,
            checked: false,
            cut: false,
            offline: false,
            label_color: None,
            cloud_status: plinth_core::CloudStatus::None,
            new_dot_alpha: 0,
            cells: Vec::new(),
        }
    }

    fn scene(items: Vec<ItemVisual>) -> SpaceScene {
        SpaceScene {
            chrome: true,
            title: "Space".into(),
            title_keeps_end: false,
            hovered_breadcrumb: None,
            title_icon: None,
            back_button: None,
            fold_button: None,
            title_height: 28,
            style: SpaceStyle::default(),
            tint: Color::TRANSPARENT,
            title_fill: Color::TRANSPARENT,
            title_fill_end: Color::TRANSPARENT,
            title_text: Color::rgb(255, 255, 255),
            item_text: Color::rgb(255, 255, 255),
            hover_fill: Color::TRANSPARENT,
            selected_fill: Color::TRANSPARENT,
            selected_text: Color::rgb(255, 255, 255),
            content_well: None,
            typography: None,
            marquee_color: Color::TRANSPARENT,
            show_marquee_border: false,
            check_fill: Color::TRANSPARENT,
            border: Color::TRANSPARENT,
            text_shadow: None,
            label_lines: 1,
            label_size: 100,
            locked: false,
            lock_flash: None,
            folded: false,
            highlight: false,
            highlight_fades: true,
            selected: false,
            keyboard_focused: false,
            masked: Masking::default(),
            exclude_capture: false,
            drop_into: DropInto::Space,
            placeholder: None,
            notice: None,
            focused_item: None,
            details: None,
            status: None,
            tab_strip: None,
            title_tabs: None,
            title_drop: None,
            filter_bar: None,
            editing: None,
            editing_item: None,
            edit: EditColors {
                fill: Color::TRANSPARENT,
                text: Color::TRANSPARENT,
                selection: Color::TRANSPARENT,
                selection_text: Color::TRANSPARENT,
                border: Color::TRANSPARENT,
            },
            caret_visible: false,
            metrics: ItemMetrics::for_scale(1.0),
            item_layout: ItemLayout::Grid,
            items,
            group_headers: Vec::new(),
            show_check_boxes: false,
            check_boxes_persistent: false,
            underline_hovered: false,
            marquee: None,
            scroll_thumb: None,
            scroll_thumb_x: None,
            scroll_thumb_style: ScrollThumbStyle {
                color: Color::TRANSPARENT,
                rounded: true,
            },
            scroll_bar_v: None,
            scroll_bar_h: None,
            scroll_offset: (0, 0),
            glide_items: true,
            rest_opacity: 100,
            opacity_fades: false,
            title_bar_visible: true,
        }
    }

    #[test]
    fn moved_items_glide_and_settle_at_destination() {
        let a = PreparedScene::new(scene(vec![item(1, 0, 30), item(2, 80, 30)]));
        let b = PreparedScene::new(scene(vec![item(2, 0, 30), item(1, 80, 30)]));
        let glide = ItemGlide::follow(None, Some(&a), &b, ms(100)).expect("swap glides");
        assert_eq!(
            glide.motions(),
            &[
                ItemMotion::Move(Rect::new(80, 30, 74, 62)),
                ItemMotion::Move(Rect::new(0, 30, 74, 62)),
            ]
        );
        assert!(glide.departing().is_empty());

        let start = item_pose(b.scene().items[0].rect, glide.motions()[0], 0.0);
        assert_eq!(start.rect.x, 80);
        let mid = item_pose(
            b.scene().items[0].rect,
            glide.motions()[0],
            glide.progress(ms(100 + 110)),
        );
        assert!(
            mid.rect.x > 0 && mid.rect.x < 80,
            "moves smoothly: {:?}",
            mid.rect
        );
        let end = item_pose(b.scene().items[0].rect, glide.motions()[0], 1.0);
        assert_eq!(end.rect.x, 0);
        assert!(glide.is_done(ms(100 + 220)));
    }

    #[test]
    fn added_items_arrive_and_deleted_items_crumple_away() {
        let a = PreparedScene::new(scene(vec![item(1, 0, 30), item(2, 80, 30)]));
        let b = PreparedScene::new(scene(vec![item(1, 0, 30), item(3, 80, 30)]));
        let glide = ItemGlide::follow(None, Some(&a), &b, ms(0)).expect("add/delete glides");
        assert_eq!(glide.motions(), &[ItemMotion::Still, ItemMotion::Arrive]);
        assert_eq!(glide.departing().len(), 1);
        assert_eq!(glide.departing()[0].visual.id, 2);

        let arrive_start = item_pose(b.scene().items[1].rect, ItemMotion::Arrive, 0.0);
        assert!(arrive_start.scale < 1.0 && arrive_start.opacity == 0.0);
        let arrive_end = item_pose(b.scene().items[1].rect, ItemMotion::Arrive, 1.0);
        assert!(arrive_end.is_identity());

        let dep_start = glide.departing()[0].pose(0.0);
        let dep_mid = glide.departing()[0].pose(0.5);
        let dep_end = glide.departing()[0].pose(1.0);
        assert!(dep_start.scale == 1.0 && dep_start.opacity == 1.0);
        assert!(dep_mid.scale < 1.0 && dep_mid.opacity < 1.0 && dep_mid.opacity > 0.0);
        assert!(dep_end.scale <= CRUMPLE_END_SCALE + 1e-4 && dep_end.opacity == 0.0);
        assert!(dep_end.rotation_deg.abs() <= CRUMPLE_MAX_TILT_DEG);
    }

    #[test]
    fn hover_mid_glide_keeps_motion_and_retarget_continues_from_live_position() {
        let a = PreparedScene::new(scene(vec![item(1, 0, 30)]));
        let b = PreparedScene::new(scene(vec![item(1, 100, 30)]));
        let glide = ItemGlide::follow(None, Some(&a), &b, ms(0)).expect("glides");

        // Hover-only scene change at t=110 ms keeps exact same glide untouched.
        let mut hovered_item = item(1, 100, 30);
        hovered_item.state = ItemState::Hovered;
        let b_hover = PreparedScene::new(scene(vec![hovered_item]));
        let kept = ItemGlide::follow(Some(glide), Some(&b), &b_hover, ms(110)).expect("kept");
        assert_eq!(
            kept.started,
            ms(0),
            "hover does not restart or cancel glide"
        );

        // Re-sort mid-glide at t=110 ms starts from item 1's live interpolated x.
        let live_x = item_pose(
            b.scene().items[0].rect,
            kept.motions()[0],
            kept.progress(ms(110)),
        )
        .rect
        .x;
        let c = PreparedScene::new(scene(vec![item(1, 0, 30)]));
        let retargeted =
            ItemGlide::follow(Some(kept), Some(&b_hover), &c, ms(110)).expect("retargeted");
        assert_eq!(retargeted.started, ms(110));
        assert_eq!(
            retargeted.motions()[0],
            ItemMotion::Move(Rect::new(live_x, 30, 74, 62))
        );
    }

    #[test]
    fn ineligible_updates_suppress_glide() {
        let a = PreparedScene::new(scene(vec![item(1, 0, 30)]));
        let moved = scene(vec![item(1, 80, 30)]);

        // Disabled (animations off or resizing).
        let mut disabled = moved.clone();
        disabled.glide_items = false;
        assert!(ItemGlide::follow(None, Some(&a), &PreparedScene::new(disabled), ms(0)).is_none());

        // Scroll offset changed.
        let mut scrolled = moved.clone();
        scrolled.scroll_offset = (40, 0);
        assert!(ItemGlide::follow(None, Some(&a), &PreparedScene::new(scrolled), ms(0)).is_none());

        // View layout mode changed.
        let mut details = moved.clone();
        details.item_layout = ItemLayout::Details;
        assert!(ItemGlide::follow(None, Some(&a), &PreparedScene::new(details), ms(0)).is_none());

        // Desktop layer (chrome = false).
        let mut layer = moved.clone();
        layer.chrome = false;
        assert!(ItemGlide::follow(None, Some(&a), &PreparedScene::new(layer), ms(0)).is_none());

        // Subfolder navigation (new title + zero overlapping item IDs).
        let mut subfolder = scene(vec![item(99, 0, 30)]);
        subfolder.title = "Space › Sub".into();
        assert!(ItemGlide::follow(None, Some(&a), &PreparedScene::new(subfolder), ms(0)).is_none());

        // Unchanged geometry starts no glide.
        let same = PreparedScene::new(scene(vec![item(1, 0, 30)]));
        assert!(ItemGlide::follow(None, Some(&a), &same, ms(0)).is_none());
    }

    #[test]
    fn departing_items_are_capped_for_large_lenses() {
        let old_items: Vec<_> = (0..200).map(|i| item(i, 0, 30 + i as i32)).collect();
        let a = PreparedScene::new(scene(old_items));
        let b = PreparedScene::new(scene(vec![item(0, 0, 30)]));
        let glide = ItemGlide::follow(None, Some(&a), &b, ms(0)).expect("glides");
        assert_eq!(glide.departing().len(), MAX_DEPARTING);
    }
}
