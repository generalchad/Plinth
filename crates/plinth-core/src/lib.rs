#![forbid(unsafe_code)]

pub mod animation;
pub mod app_icon;
pub mod cleanup;
pub mod collections;
pub mod command;
pub mod consolidate;
pub mod desktop;
pub mod desktop_layer;
pub mod file_types;
pub mod filter;
pub mod fold;
pub mod geometry;
pub mod icon;
pub mod icon_match;
pub mod icon_set;
pub mod id;
pub mod item;
pub mod label;
pub mod layout;
pub mod lenient;
pub mod lens_build;
pub mod monitor;
pub mod nav;
pub mod overview;
pub mod page;
pub mod placement;
pub mod restack;
pub mod review;
pub mod search;
pub mod shared_cleanup;
pub mod snap;
pub mod snapshot;
pub mod source;
pub mod space;
mod space_chrome;
mod space_look;
mod space_persist;
mod space_settings;
pub mod tabs;
pub mod template;
pub mod text;
pub mod theme;
pub mod typography;
pub mod view;
pub mod view_layout;
pub mod wildcard;

mod sort;
mod tab_group;

pub use app_icon::{AppIcon, CalendarWindow, SEASONAL_ICONS, SeasonalIcon, app_icon_for_date};
pub use command::{Command, CommandOutcome, Touched};
pub use desktop::Desktop;
pub use desktop_layer::DesktopLayer;
pub use filter::{FilterProjection, FilterQuery};
pub use fold::{
    FOLD_HOVER_DELAY_DEFAULT, FOLD_HOVER_DELAY_RANGE, FOLD_IDLE_SECS_RANGE, FoldAnchor,
    FoldOpenMode, FoldSettings, compact_title_rect,
};
pub use geometry::{Point, Rect, Size};
pub use icon::{IconRef, SpaceIcon};
pub use icon_set::{Glyph, IconSet};
pub use id::{GroupId, ItemId, PageId, SpaceId};
pub use item::{CloudStatus, Item, ItemFacts, ItemKind, SortKey, is_shortcut_file};
pub use layout::{GridSpec, fit_resized_rect, resize_min_size};
pub use lens_build::{ItemIdBlock, LensBuilder, LensList, LensRules};
pub use monitor::{MAX_MONITOR_ID_CHARS, MonitorId, MonitorInfo};
pub use nav::{
    CardinalDir, SurfaceTarget, next_surface_cycle, next_surface_in_dir, reading_order_spaces,
};
pub use overview::{
    OverviewDrop, OverviewHit, OverviewLayout, OverviewMap, OverviewMonitor, OverviewMonitorLayout,
    OverviewPagePill, OverviewPagePillLayout, OverviewSpace, OverviewSpaceLayout,
    overview_popup_origin_for,
};
pub use page::{
    DEFAULT_PAGE_NAME, MAX_PAGE_NAME_CHARS, MAX_PAGES_PER_MONITOR, Page, clamp_page_name,
};
pub use placement::{
    ReconciledSpace, find_monitor_for_rect, logical_home_to_physical, physical_to_logical_home,
    reconcile_space_monitor,
};
pub use search::{GlobalSearchIndex, SearchEntry, SearchMatch};
pub use shared_cleanup::{
    CleanupBlockReason, CleanupCandidate, CleanupInvocation, CleanupSkipReason, DryRunDisposition,
    DryRunEntry, DryRunReport, MAX_CLEANUP_AGE_DAYS, MAX_CLEANUP_PATH_CHARS, PlannedCleanupAction,
    ResolvedCleanupTarget, SharedCleanupConfig, SharedCleanupDestination, SharedCleanupPlan,
    SharedCleanupTrigger, SkippedCleanupFile, resolve_cleanup_target,
};
pub use snap::{
    AlignmentGuide, GapGuide, GuideAxis, ResizeSnap, SnapGuides, SnapOptions, SnapResult,
    auto_gap_axes, measure_guides, snap_move, snap_resize,
};
pub use snapshot::{
    LayoutDiff, LayoutSnapshot, MAX_ENTRY_NAME_CHARS, MAX_MANIFEST_ENTRIES, MAX_REASON_CHARS,
    MAX_SNAPSHOT_ITEMS_PER_SPACE, MAX_SNAPSHOT_SPACES, ManifestDiff, ManifestEntryChange,
    ManifestValidation, PreparedRestore, PresentStoreFile, StoreManifest, StoreManifestEntry,
    is_safe_store_file_name, validate_manifest,
};
pub use sort::SortRule;
pub use source::{
    FolderEntry, FolderView, ItemFilter, LensTitle, MODIFIED_WINDOW_STEP_SECS, SpaceSource,
    UnavailableReason, lens_title,
};
pub use space::{ResizeEdges, Space, SpaceLook};
pub use space_look::ThemePair;
pub use space_settings::SpaceSettings;
pub use tabs::{
    DEFAULT_TAB_SIZE, Paginate, TAB_SIZE_RANGE, TabMembership, TabOrientation, TabSettings,
    clamp_page, group_page_count, group_page_items, group_page_labels, group_page_projection,
    page_count, page_grouping, page_items, page_labels, page_projection, page_range,
};
pub use template::{
    AppliedTemplate, LayoutTemplateMode, MAX_TEMPLATE_SOURCE_CHARS, ReconcileOptions,
    ReconciledTemplate, TemplatePageLink, TemplateSpaceLink, merge_template_rules,
    reconcile_template_layout, remap_shared_cleanup,
};
pub use theme::{
    BUILTIN_THEMES, Backdrop, BorderSource, BuiltinTheme, Color, ColorScheme, ContentWellInsets,
    ControlStyle, CornerRounding, FoldButtonVisibility, FrameStyle, IconShade, IconTint,
    LabelShadow, Palette, Preset, SCROLL_THUMB_MARGIN, ScrollBarColor, ScrollBarShape,
    ScrollBarStyle, ScrollBarWidth, Theme, ThemeDefaults, ThemeMode, TitleAlignment, TitleBarStyle,
    TitleBarVisibility, TitleColorSource, TitleTextEffect, TitleTextSource, builtin_theme,
    content_well_insets,
};
pub mod grouping;
pub use view::{
    COLUMN_WIDTH_RANGE, Column, ColumnSpec, Extensions, GroupBy, SPACE_ICON_SIZE_RANGE, SpaceView,
    Thumbnails, ViewMode,
};
pub use view_layout::{ScrollAxis, ViewLayout, ViewMetrics};
