//! Serialization and legacy-override migration for `Space`.

use serde::{Serialize, Serializer};

use crate::animation::Animations;
use crate::fold::FoldSettings;
use crate::geometry::Rect;
use crate::icon::SpaceIcon;
use crate::id::{PageId, SpaceId};
use crate::item::Item;
use crate::layout::GridSpec;
use crate::monitor::MonitorId;
use crate::source::{ItemFilter, SpaceSource};
use crate::space::{Space, SpaceLook, default_opacity};
use crate::tabs::{TabMembership, TabSettings};
use crate::theme::Theme;
use crate::view::SpaceView;

fn is_zero(value: &usize) -> bool {
    *value == 0
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// The fields of `Space` that are saved. A lens's items are a view of its
/// folder, so they are omitted: `SyncLens` fills them again on startup.
#[derive(Serialize)]
struct PersistedSpace<'a> {
    id: SpaceId,
    title: &'a str,
    rect: Rect,
    locked: bool,
    #[serde(rename = "rolled_up")]
    folded: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    fold: Option<FoldSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    animations: Option<&'a Animations>,
    custom: bool,
    title_height: i32,
    user_sized: bool,
    /// Omitted when off, so a space without them looks as it always did.
    #[serde(skip_serializing_if = "is_false")]
    privacy: bool,
    #[serde(skip_serializing_if = "is_false")]
    exclude_capture: bool,
    #[serde(skip_serializing_if = "is_false")]
    never_hide: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    monitor: Option<&'a MonitorId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    home_rect: Option<Rect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    page: Option<PageId>,
    #[serde(skip_serializing_if = "is_false")]
    pinned: bool,
    /// Shown left of the title. A reference, resolved when drawn.
    #[serde(skip_serializing_if = "SpaceIcon::is_none")]
    icon: SpaceIcon,
    #[serde(skip_serializing_if = "SpaceView::is_default")]
    view: SpaceView,
    #[serde(skip_serializing_if = "TabSettings::is_default")]
    tabs: TabSettings,
    #[serde(skip_serializing_if = "is_zero")]
    current_page: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    tab: Option<TabMembership>,
    #[serde(skip_serializing_if = "Option::is_none")]
    look: Option<&'a SpaceLook>,
    /// Omitted for an ordinary space, so its file looks as it always did.
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<&'a SpaceSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    filter: Option<&'a ItemFilter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    items: Option<&'a [Item]>,
}

impl Serialize for Space {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        PersistedSpace {
            id: self.id,
            title: &self.title,
            rect: self.rect,
            locked: self.locked,
            folded: self.folded,
            fold: self.fold,
            animations: self.animations.as_ref(),
            custom: self.custom,
            title_height: self.title_height,
            user_sized: self.user_sized,
            privacy: self.privacy,
            exclude_capture: self.exclude_capture,
            never_hide: self.never_hide,
            monitor: self.monitor.as_ref(),
            home_rect: self.home_rect,
            page: self.page,
            pinned: self.pinned,
            icon: self.icon.clone(),
            view: self.view.clone(),
            tabs: self.tabs.clone(),
            current_page: self.current_page,
            tab: self.tab,
            look: self.look.as_ref(),
            source: (!self.source.is_items()).then_some(&self.source),
            filter: (!self.is_lens() && !self.filter.is_empty()).then_some(&self.filter),
            items: (!self.is_lens()).then_some(self.items.as_slice()),
        }
        .serialize(serializer)
    }
}

impl Space {
    /// Drops the per-space overrides read from an older file without applying
    /// them, for files whose values meant something else (config v1).
    pub fn clear_legacy_overrides(&mut self) {
        self.legacy_opacity = default_opacity();
        self.legacy_tint = None;
        self.legacy_text = None;
        self.legacy_icon_size = None;
    }

    /// Converts the per-space overrides of older files (opacity, tint, text,
    /// icon size) into a customized `look` that starts from the global
    /// settings. Opacity becomes the tint opacity it produced, and a tint or
    /// text color turns on custom colors, taking the other color from the
    /// palette shown at the time. Returns whether anything was merged.
    pub fn merge_legacy_overrides(
        &mut self,
        global: &Theme,
        layout: &GridSpec,
        system_dark: bool,
    ) -> bool {
        let opacity = std::mem::replace(&mut self.legacy_opacity, default_opacity());
        let tint = self.legacy_tint.take();
        let text = self.legacy_text.take();
        let icon_size = self.legacy_icon_size.take();
        if opacity == default_opacity() && tint.is_none() && text.is_none() && icon_size.is_none() {
            return false;
        }
        let mut look = SpaceLook::from_global(global, layout);
        if let Some(icon_size) = icon_size {
            look.theme.icon_size = icon_size;
        }
        if opacity != default_opacity() {
            look.theme.tint_opacity =
                ((global.tint_opacity as u32 * opacity as u32 + 127) / 255) as u8;
        }
        if tint.is_some() || text.is_some() {
            let palette = global.palette(system_dark);
            look.theme.custom_colors = true;
            look.theme.tint = tint.unwrap_or(palette.tint).with_alpha(255);
            look.theme.text = text.unwrap_or(palette.title_text);
        }
        self.look = Some(look.clamped());
        self.custom = true;
        true
    }
}
