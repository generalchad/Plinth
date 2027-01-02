# CONTEXT

Plinth's architecture and current behavior. `ENGINEERING.md` owns rules,
`ROADMAP.md` owns decisions (`Dx`) and feature status (`F-xx`), `TASKS.md`
owns open work and recipes, and `README.md` owns user-facing controls.

## 1. What Plinth is

A free, open-source, offline Windows desktop organizer built in Rust with
native Win32 and Direct2D/DirectWrite. It groups desktop items into movable
containers ("spaces") and mirrors folders as live "lenses" (Folder Portals).

- **Goals:** native Win32/D2D (no webview/runtime), spaces sit on the desktop
  below other apps, fast startup, low idle CPU, no telemetry, data-driven UI,
  forward-compatible TOML config.
- **Non-goals (for now):** cross-platform support (Windows-only), cloud sync
  or accounts, replacing Explorer.

## 2. Current status

- Releases and feature status live in `ROADMAP.md` sections 4 and 7.
- Pending on-screen checks collect in `TASKS.md` section V without blocking
  development; passing checks are recorded in the commit that deletes the row.
- History note: commits `07dba93`..`18ffac2` replace the old overlay together
  and only build as a series; bisect across them as one step.
- Non-test files stay under ~800 lines (`TASKS.md`, "Recipe: split a large
  file"); `crates/plinth-app/tests/guards/file_size.rs` enforces the limit.

## 3. Architecture

```
                 +------------------+
                 |  plinth-app      |  CLI, event loop, scene & settings builders
                 +---------+--------+
                           |  depends on
             +-------------+-------------+---------------------+
             v                           v                     v
   +------------------+        +----------------------+  +------------------+
   | plinth-config    |        | plinth-platform      |  | plinth-update    |
   +---------+--------+        | Win32, DWM, D2D,     |  | update check     |
             |                 | shell, native UI     |  | and install      |
             +------------+----+----------+-----------+  +------------------+
                          v               v
                 +------------------+
                 |  plinth-core     |
                 +------------------+
```

### Crate responsibilities

`core`, `config`, `update`, and `app` use `#![forbid(unsafe_code)]`; all
`unsafe` and Win32 code lives in `plinth-platform`. Rules: `ENGINEERING.md`
section 3.

- `plinth-core`: pure domain model (geometry, ids, items, spaces, desktop,
  layout, commands, theme, palette, collections, rules). No OS or IO.
- `plinth-config`: persisted TOML schema (`Config`, `WindowSettings`),
  migration, atomic `ConfigStore`, packs, and legacy DeskSpace migration
  (`ConfigStore::migrate_from_legacy`).
- `plinth-update`: update checking/install on `cargo-packager-updater`; no
  workspace dependencies.
- `plinth-platform`: message loop, space windows, DWM/composition, D2D
  painter, tray, menus, settings/debug/review windows, shell/icons/watches,
  hooks, DPI, hotkeys.
- `plinth-app`: `plinth` binary (`cli.rs`, `bootstrap.rs`, `app.rs`,
  `scene/`, `settings/`, `storage.rs`) and `plinth-watchdog`
  (`watchdog_main.rs`). `app.rs` holds `App` and `on_event`; behavior splits
  across `app/`:

  | Module | Owns |
  |--------|------|
  | `ids` | `Timer`, `MenuId`, `NewShortcut`, menu preset tables |
  | `persist` | `dispatch`, `commit`, debounced/immediate save |
  | `committed` | `Change`/`Committed`: isolating Settings previews (D47) |
  | `effect` | `Effect` and `App::run` for pure decision testing |
  | `view` | `theme_for`/`grid_for`/`palette_for`/`layout_for`, `SystemLook`, `ViewCache`, `LayerState`, theme pairs |
  | `hit` | `Surface` lookups (`surface_item_at`, `surface_palette`, `item_index`) |
  | `selection` | `Selection`, arrows, type-to-select, `active_items` |
  | `pointer` | `PointerState`, mouse/resize/hover/marquee, single-click (D44), `ShakeDetector` (F-96) |
  | `policy` | workplace `Policy` overlay, `App::effective_window`, live reload on `Event::PolicyChanged` (D48) |
  | `layout_templates` | workplace layout template loading, UNC cached fallback, mode enforcement, `apply-layout` / `export-layout` verbs (F-84, D48) |
  | `shared_cleanup` | shared-device desktop cleanup triggers, pre-run snapshot, single undo, per-file logs, `clean-desktop` verb (F-85, D48) |
  | `wheel` | `on_wheel`, scroll axes, `wheel_action` |
  | `zoom` | `ZoomLevel`, per-space/desktop zoom, zoom pop-up (D52) |
  | `drag` / `drag_spaces` / `snap` | drag-reorder, drag image, drag-out, multi-space drag, snap guides |
  | `columns` | Details header sort/reorder/divider resize & batch fit (`columns/fit.rs`) |
  | `filter` | `FilterBarState`, inline session-only filter bar (D33) |
  | `fold` | `FoldRuntime`, hover/click/drag unfold, 400 ms grace, idle auto-fold, compact pills (D36) |
  | `desktop_lock` | desktop lock toggle, flash, refusal gate, blocked presses, menu greying (D57) |
  | `privacy` | `PrivacyRuntime`, hover/keyboard/rename reveal, 400 ms re-mask grace (D34) |
  | `rename` | `EditState`, inline title/item rename |
  | `files` | drops, delete, prune, `resync_desktop_layer`, `create_shortcuts` |
  | `facts` | startup & store-watch item fact refreshes |
  | `clipboard` | cut / copy / paste |
  | `collections` | **New collection…** app discovery, folders lenses, preview, title suggestions (D58, D60, D62) |
  | `menus` | space, item, tray, desktop menus, `create_space` |
  | `pages` / `page_gestures` | per-monitor desktop pages, pin, `PageBar`, transitions, swipe/tilt (D40) |
  | `monitors` | monitor affinity, logical home rects, debounced topology reconcile (D38) |
  | `startup` | `on_started` initialization |
  | `space_icons` / `title_icon` | icon-set loading, auto-match, glyph cache, consent, rename icon button (D16) |
  | `lens` / `lens_new` | watch sync, `SyncLens`, subfolder browsing, newly arrived dots/counts (F-88) |
  | `organize` | **Organize desktop…** plan, execution, report, review stage (D54) |
  | `rules` | incoming desktop rules tracker & review planner (D41) |
  | `undo` | `UndoStack`, record/apply/rollback (D11) |
  | `animation` | turning settings + Windows switch into `Play` values (D12) |
  | `settings_session` | Settings open, preview, Apply, Cancel |
  | `snapshots` | snapshot/backup export, validation, restore, rolling auto-snapshots (D39) |
  | `visibility` | show/hide, Quick-hide, idle auto-hide, presenting check, Peek, Run key (D32, D35) |
  | `lasso` | right-drag lasso creation on takeover & Explorer desktops (D27) |
  | `hotkeys` | `Hotkeys` atomic registration & test `Registrar` seam |
  | `info_tip` | hover info tip targeting |
  | `debug` | debug window panel, actions, log feed (D14) |
  | `update` | `UpdateState`, checks, downloads, quiet-moment install, `flow` state machine (D6) |
  | `verbs` | `on_verb` and `apply_without_window` (D46) |

## 4. Domain model (`plinth-core`)

### Geometry and ids

- `Point`, `Size`, `Rect` are `Copy`, `serde`, `Default`.
- `SpaceId(u64)` and `ItemId(u64)` are transparent serde newtypes.
  `Desktop::next_space_id` / `next_item_id` advance past both live ids and
  every id handed out this session so deleted ids are never reused while undo
  could restore them (D11).
- `Page` / `PageId(u64)` (`page.rs`) model per-monitor pages (D40). Spaces
  carry `page: Option<PageId>` and `pinned: bool`; stored items stay in the
  single shared store.

### Item

- `Item` / `ItemKind` (`item.rs`): path, label, kind, grid position
  (content-relative inside spaces), and `ItemFacts` (`kind`, `size`,
  `modified`, `created`, `compressed`, `encrypted`, `cloud_status`).
  `ItemKind::classify(path, is_folder)` is pure (`Drive` comes from
  `with_kind`).
- Facts refresh at startup (`app/facts.rs`), on `WatchKey::Store` changes, and
  after drags/lens drops/menu actions via the icon worker (`FactBatch` per
  space with a monotonic `epoch`). Stale entries (moved/removed items or
  earlier-epoch `gone` verdicts after an undo/add/rename/move) are dropped;
  batches apply outside undo via `RefreshItemFacts`, and changed items
  invalidate cached icons.
- `App::remove_item_ids` drops only items the worker's `file_state` confirmed
  are gone on a responsive drive/share without re-statting on the UI thread;
  unplugged drives, offline shares, and access denials keep the item listed,
  record it in `FactBatch::unreachable` (session-only `offline` set), render it
  dimmed with a lower-right offline badge (`offline_badge.rs`), and note
  `"Location not available (offline)"` in hover info tips (D3). Recovering as
  `FileState::Present` clears the badge and invalidates the cached icon.

### Space

- `Space` (`space.rs`, chrome geometry in `space_chrome.rs`) stores
  `SpaceIcon` by reference (D16), `SpaceSource` (`Items` or `Folder`),
  `SpaceView` (`view.rs`: view mode, `SortRule`, `Keep sorted`, `columns`,
  `compact`, `group`, `status_bar`, `extensions`, `thumbnails`, `icon_size`),
  `FoldSettings` (`fold.rs`), `TabSettings` / `TabMembership` (`tabs.rs`),
  `privacy`, `exclude_capture`, and `never_hide`.
- `SpaceLook` copies the full `Theme` (`ui_mode` unused), spacing/padding,
  `title_height`, and optional per-space `Typography`. Seeded from global
  settings on first customize (`SpaceLook::from_global`) and preserved when
  turned off. Legacy per-space overrides migrate via `merge_legacy_overrides`.
- **Privacy (D34):** `App::is_masked` (`app/privacy.rs`) combines per-space
  and session-global switches with hover (400 ms grace), rename, and keyboard
  focus. `scene/privacy.rs` replaces hidden text with block characters before
  the painter sees it; info tips suppress while names/titles are masked.
- **Views & layout:** `ViewLayout` (`view_layout.rs`) computes rects, scroll
  extent, axis, and visible range purely from mode, content size, count, and
  metrics. Order-placed views (`SmallIcons`, `List`, `Details`, `Tiles`,
  `Content`) never overwrite `Item.position`. `Details`, `Tiles`, and `Content`
  run flush to edges; `List` keeps `LIST_EDGE_PADDING`, measures width via
  `ListWidthKey` (D25 64-candidate cap), and reserves horizontal scrollbar
  height. `DETAILS_COLUMNS` sanitizes on load.
- **OneDrive & thumbnails:** `Column::Status` and non-Details `CloudStatus`
  glyphs appear only when the watch marks a lens under OneDrive
  (`App::onedrive_lenses`, off-UI reads with zero hydration). `scene/thumbnails.rs`
  enables thumbnails only in icon views >= `THUMBNAIL_MIN_LOGICAL_PX` and
  `Tiles`, downgrading `OnlineOnly` items to `ThumbnailMode::CacheOnly` (D51).
- **Grouping & filtering:** `App::sync_grouping` caches `Grouping` behind
  `GroupingKey` (`Space::items_revision`, rule, day, folded groups, filter).
  Folded groups and filtered-out items have no position and cannot be hit,
  selected, or deleted. `FilterQuery` / `FilterProjection` (`app/filter.rs`,
  D33) compose with normal-space `ItemFilter` (`Space::item_filter`,
  `Command::SetSpaceFilter`, D65) without mutating `Space.items` or stored
  files.
- **Lenses:** `LensBuilder` (`lens_build.rs`) runs off the UI thread on the
  watch worker: applies hidden flag, `wildcard::matches` filters, modified
  window (hourly cutoff), `SortRule`, and `limit` (D30), reconciling `ItemId`s
  from reserved blocks (`Desktop::reserve_item_ids`). Retired item lists are
  freed off-thread (`Desktop::take_retired_items`). Subfolder sizes query
  Everything 1.5 (`win32/everything.rs`) within one listing time budget.
  Stale listings (wrong `LensRules` or folder) are dropped.
- **Lens store safety & state:** Lenses on or inside the store (checked by
  final path against the resolved store path) are never watched and show
  `UnavailableReason` (`Missing` / `Network` / `Other`) with stock shell
  icons. Browsed subfolders live in `App::browsed` (session-only; watch stays
  on root so renaming root follows per D19). `SpaceScene::notice` shows
  `"Folder moved:"` for ~3 s. New arrivals track in `app/lens_new.rs` (F-88).
  Breadcrumbs reuse the title's DirectWrite clusters (D43). Filtered lenses
  without custom icons show a magnifier (`TitlePicture::Symbol`).

### Desktop and desktop layer

- `Desktop` keeps `spaces`, `layer: DesktopLayer`, `layout: GridSpec`, and
  `lock` crate-private behind `Command`. `move_item` validates destination
  before removal and rejects layer items (`MoveItem` is space-only; loose
  items enter spaces via file-move). `Desktop::space_at` hits topmost
  `visible_rect` and skips hidden tabs.
- `DesktopLayer` is a chrome-less cache of loose Desktop-folder files in
  absolute virtual-desktop coords, reconciled by path via `SyncDesktop`.
- Multi-space selection uses `Command::MoveSpaces` (D42) and batch
  Lock/Fold/Delete, refusing locked spaces.

### Layout engine (`layout.rs`)

- `GridSpec` stores the 96-DPI base; `GridSpec::scaled` and `on_display`
  produce per-space effective grids (`layout_for` / `metrics_for`). Title bar
  and snap step scale by monitor DPI only (`GridSpec::scaled_with_title`),
  never by icon zoom.
- `arrange_space` stamps `title_height`, runs `fit_size` on self-sizing
  spaces, and places grid items (skipped for order-placed views and locked
  spaces; `Reflow` handles locked spaces).
- `fit_size` caps to the monitor's work area in whole rows (`whole_rows_in`)
  and shifts back inside (`resize_in_place`). `rows_width` picks a readable
  width when switching into Details/Content (D61).
- `resize_rect` snaps to `snap` (or `ViewMetrics::fit_rect` when
  `fit_to_grid` is on, keeping aligned edges in `ResizeSnap::held_edges`
  unrounded per D22), bounded by the space's monitor work area.
- `snap` (`snap_move`, `snap_resize`, `auto_gap_axes`, `measure_guides`)
  drives magnetic alignment and guide badges (D21). `placement` converts
  rects to/from logical home rects (D38) and picks new-space slots (D10).

### Command layer (`command/`)

All mutations go through `Desktop::apply_with_layout(command, layout, bounds)
-> CommandOutcome` (`Applied | NotFound | Rejected`). Dispatch lives in
`command/mod.rs`; handlers in `space_ops.rs`, `item_ops.rs`, `lens_ops.rs`,
`layer_ops.rs`, `tab_ops.rs`.

Non-obvious rules (variants carry `///` docs):
- **Desktop lock (D57):** `Command::arranges` rejects pure arrangement before
  the arm runs; file-paired commands refuse in `App::lock_refuses` before
  touching disk. `SetDesktopLocked` records no undo.
- **Clamping/snapping:** `CreateSpace` / `CreateLens` clamp without snapping;
  `PlaceSpace` clamps magnet/`Alt`-placed rects without grid re-snapping;
  `ResizeSpace` rejects folded/empty edges, marks user-sized, and fits cells.
- **Fit & KeepSize:** `FitToContents` re-enables self-sizing; `FitLensColumns`
  applies fitted widths + rect in one undo (`app/columns/fit.rs`). `KeepSize`
  pins size before zoom reflows (`keep_size_on_zoom`, `space_zoom_effects`).
- **Tab groups (D45):** `keep_groups_whole` (`tab_group.rs`) syncs frame,
  fold, lock, user-size, and `title_height` across every member after each
  applied command and dissolves groups of one; `touched_by` includes all
  members. Hidden tabs ignore `SnapAll` collisions.
- **`RefreshItemFacts`:** returns `Rejected` when no fact changed (and on
  lenses); re-sorts only kept-sorted spaces.
- **`SyncLens`:** swaps pre-built `LensBuilder` output; `SetLensFolder` keeps
  items when path is unchanged.

### Theme (`theme.rs`)

- `Preset` (`MatchExplorer`, `Custom`, `Compact`, `Spacious`) lives in `Theme`
  and greys manual icon/spacing/padding fields unless `Custom` (D47).
- `Theme::palette(system_dark)` resolves colors; `with_accent` applies DWM
  `AccentColor` to selection/marquee (when `use_accent`), always to
  `check_fill`, and to border only for `BorderSource::Accent`.
- `Backdrop::Wallpaper` (**Mica**) prepares its 1/4-res wallpaper slice
  *before* opening the composition surface, because a wallpaper query can
  dispatch another space's paint and the shared device allows only one active
  draw at a time.
- `Theme::tint_from_wallpaper` feeds `Theme::tinted` before palette lookup;
  `IconTint` / `IconShade` shades non-thumbnail item icons in
  `render/icon_tint.rs` (desktop layer untinted, D37).
- `Theme::inactive_opacity` (`10..=100%`, default `100`, D63) dims unhovered
  spaces smoothly on `frame_clock` (`win32/space_window/opacity.rs`) via
  `SpaceVisuals::set_opacity` on composition spaces and D2D `opacity_layer` on
  accent spaces, syncing `ShadowWindow` alpha in lockstep.
- `Theme::title_bar_visibility` (`Always` / `OnHover` / `Hidden`, default
  `Always`, D64) and `TitleAlignment::Right`: `OnHover` reserves
  `space.title_height` so items stay still while `TitleBarFade` smoothly fades
  the title bar (`frame.title_opacity` + D2D `title_layer`); `Hidden` collapses
  unfolded, ungrouped title bars to `0 px` (`content_rect_when_title`), letting
  unlocked spaces drag from their top interior margin or `Alt`+drag on empty
  content, while forcing the bar visible during fold, tab group, rename,
  filter, or lock flash.
- Legacy serde aliases still load: `Backdrop::Blur` accepts `"mica"`,
  `corner_radius` reads `corners`, `preset` reads `match_explorer`.

### Animations (`animation.rs`, `animation/recipe.rs`)

`EFFECTS` and `KINDS` drive everything (D12): each effect row declares its
options, automatic edge, `Pace` (duration stretch + `Curve`), and optional
declarative `Recipe`; each kind row declares `Offers`, "same as" fallback, and
startup controls. `EffectChoice::File` stores a `.plinth-effect.toml` file name
played as `PlayEffect::Custom { recipe, pace }` (falling back to `Fade`, or
`Roll` on Fold, with a warning if missing or not Roll-compatible). `clamped`
replaces unknown/disallowed effects with the kind's default.

### Typography and language (`typography.rs`, `text.rs`)

- `Typography` maps each `Role` to a `Font` (empty family = Windows message
  font). Only space roles (`Role::SPACES`) save in `Config::typography` (D26).
  `Ui::set_typography` rebuilds DirectWrite formats while keeping the D2D
  factory; Debug overrides stay session-only until Apply.
- `ItemMetrics::text_dpi` caches one `TextFormats` set per monitor DPI in
  `Graphics::text_at`, keeping layout, hit tests, and painter aligned.
- `text::Key` / `text::lookup` is the seam for Fluent catalogs (D20); Debug
  can toggle pseudo-localization.

## 5. Configuration (`plinth-config`)

Schema lives in `schema.rs` (`Config { version, desktop, theme, window }`).

- **Forward/backward compatibility:** missing `version` reads as 0.
  `Config::migrate` upgrades v0/v1 layouts, strips hand-edited lens items,
  and reserves ids named by `consolidate_rules`. Structs use
  `#[serde(default)]`, unknown keys (such as removed `background_alpha`) are
  ignored, unknown enum words fall back via `known_or_default` (wrong types
  still fail), and load clamps all ranges (`Theme`, `GridSpec`,
  `WindowSettings`, `SpaceLook`).
- **Paths & atomic save (`ConfigStore`):** defaults to
  `%APPDATA%\Plinth\Plinth\config\plinth.toml` and
  `%LOCALAPPDATA%\Plinth\Plinth\data\{storage,icons}`. An explicit `--config`
  or sibling `plinth.portable` marker (F-93) keeps `storage`, `icons`, and
  pack folders beside the config, skips `migrate_from_legacy`, and suppresses
  Run/desktop-verb registry writes (`App::shell_entries`). `save` writes a
  `*.toml.tmp` sibling, flushes, and renames atomically.
- **First launch & safety backups:** `ConfigStore::load_profile` returns
  `None` only when missing; `Config::fresh_install` applies fresh defaults
  then (D56). Unreadable files retry ~1 s and abort untouched; unparsable,
  newer-version, and `--reset` loads write timestamped `*.bak` copies first
  (aborting startup if backup fails).
- **Packs (`pack.rs`, D46):** `PackHeader { format, name, author }` +
  `PackKind` (`themes`, `colors`, `effects`, `backups`, `snapshots`, `layouts`
  via `ensure_pack_dir`). Size-capped before parsing, names truncated to 100
  chars, atomic saves, newer `format` warns.
  - `ColorSchemeFile` (`.plinth-colors.toml`): colors only.
  - `EffectFile` (`.plinth-effect.toml`, D12): `PackHeader` + `Pace` +
    declarative `Recipe`, loaded as `EffectPack` from `effects/` (64 KiB cap;
    examples in `assets/effects/`). Stored by file name and excluded from Fold
    unless `Recipe::is_fold_compatible`.
  - `ThemeFile` (`.plinth-theme.toml`, D55): `SpaceLook` + optional
    `animations`/`ThemeDefaults`. `ThemeFile::builtins()` lists ahead of user
    files; `resolve_in` matches built-in names, stems, or paths. `ThemePair`
    (F-90) auto-switches on `SystemThemeChanged` while Settings is closed.
  - `SnapshotFile` (`.plinth-snapshot.toml`, D39): 1 MiB cap,
    `LayoutSnapshot` + `StoreManifest` + optional `SettingsBackup`. Rejects
    unsafe store names, keeps newest `AUTO_RETENTION_LIMIT` (10) automatic
    snapshots, and restores non-destructively via `Command::RestoreSpaces`.
  - `LayoutTemplateFile` (`.plinth-layout.toml`, F-84, D48): 1 MiB cap,
    shares `LayoutSnapshot` (no store manifest) with `revision`,
    `LayoutTemplateMode` (`Locked`/`Flexible`/`Unlocked`), `LayoutApplyWhen`
    (`FirstRun`/`RevisionChange`/`EveryStart`), optional `Theme`, and
    `consolidate_rules`. `KnownFolders` expands and tokenizes `{Documents}`,
    `{Downloads}`, `{OneDrive}`, `%USERPROFILE%`, and standard user folders
    while rejecting traversal and non-absolute paths. `reconcile_template_layout`
    preserves user spaces and user arrangement under `Flexible`;
    `Desktop::set_template_locks` enforces per-space template modes at
    `Command` without writing locks to the user's config file. UNC paths use a
    bounded startup wait with atomic local cache fallback (`layout_cache_path`)
    and async refresh via `TEMPLATE_WAKE`. Exposed via `--verb apply-layout`
    and `--verb export-layout`. Optional `shared_cleanup` deploys shared-device
    cleanup rules with tokenized archive paths and remapped space targets.
  - **Shared-device cleanup (`shared_cleanup.rs`, F-85, D48):**
    `WindowSettings::shared_cleanup` (`SharedCleanupConfig`) supports
    `VerbOnly`, `OnLogon`, and hourly `Age` (`older_than_days`, min 1 day)
    triggers, wildcard `include`/`exclude` filters, `dry_run` preview reports
    (`DryRunReport`), and non-destructive routing (`Archive` with clash
    numbering, `Space`/lens via D3 semantics, or `RecycleBin` strictly gated on
    `Policy::cleanup_recycle_bin_allowed` — permanent deletion is
    unrepresentable). Live runs save an automatic safety snapshot first, record
    one undo entry, emit per-file log lines, and run via `--verb clean-desktop`.
  - `SettingsBackup` (`.plinth-settings.toml`, D50): excludes
    `last_update_check`, `skipped_version`, and `consolidate_rules`. Stages
    into Settings preview, writes `.bak` on Apply, confirms
    `start_with_windows`/`take_over_desktop` changes (verbs keep them as-is),
    and relies on `Session::swap_committed` so ordinary saves never write
    unapplied previews.
- **Consolidate rules (D41):** `WindowSettings::consolidate_rules` uses
  first-match-wins `RuleCondition` → `RuleAction`, clamped by `clamp_rules`.
  Unknown future conditions match nothing; unknown actions leave files loose.
- **Icon downloads (D16):** `window.icon_downloads` defaults to `Ask`
  (queued for next menu/tray/icon action; only Download opts in); `Allowed`
  fetches signed packs; `Declined` never downloads.
- **Workplace policies (`policy.rs`, D48):** `POLICIES` defines every registry
  value under `SOFTWARE\Policies\Plinth`. `win32/policy.rs` reads `HKLM` and
  `HKCU` read-only (`HKLM` wins per field in `Policy::merge`), overlaid onto
  `WindowSettings` via `Policy::apply_to` without writing policy values to
  the user's config file. `WM_SETTINGCHANGE` (`"Policy"`) dispatches
  `Event::PolicyChanged` to reload live. `LockSpaces` sets session-only
  `Desktop::set_policy_locked` and rejects layout mutations at
  `Command::refused_by_policy_lock`; `settings/policy.rs` greys locked rows
  with `"Set by your organization"`; `packaging/policy/Plinth.admx` and
  `packaging/policy/en-US/Plinth.adml` are verified 1-to-1 against `POLICIES`
  by `crates/plinth-app/tests/guards/policy_admx.rs`.
- **System integration:** `window.start_with_windows` manages
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Plinth` (non-fatal on
  failure; removed by uninstaller). `window.take_over_desktop` defaults on
  for fresh/missing configs (D8), re-hides on `TaskbarCreated`, sleep resume,
  and 5 s timer, and restores on clean exit or watchdog recovery.

## 6. Platform layer (`plinth-platform`)

### Module map

Root (`src/`): `lib.rs` (re-exports only), `input.rs` (`Event`, `SpaceEvent`,
`SettingsEvent`, `TrayEvent`, `NavKey`, `SelectionKey`, `ClipboardAction`,
`ZoomAction`, `Verb`/`VERBS`), `ui.rs` (`MenuEntry`, `SettingsForm`,
`CursorShape`), `edit.rs` (`TextEdit`), `error.rs` (`PlatformError`).
`render/`: `mod.rs` (`Icon`, `ItemMetrics`), `scene.rs` (`SpaceScene`,
`SpaceStyle`), `zoom_bar.rs`, `glyph.rs`, `d2d/`. Everything `unsafe` lives
under `win32/`:

| Area | Modules |
|------|---------|
| Runtime & controller | `runtime`, `controller`, `tray`, `console`, `hotkey`, `outside_click`, `desktop_watch`, `verb_signal` |
| Windows | `window_class`, `window_state`, `space_window`, `dwm`, `screen_capture`, `composition`, `drag_ghost`, `info_tip`, `menu`, `settings_window`, `icon_picker`, `debug_window`, `color_picker`, `dark_mode`, `dialog`, `dialog_controls`, `rail`, `message_dialog`, `review_dialog`, `app_picker`, `app_catalog`, `shortcut_dialog`, `zoom_bar`, `find_popup` |
| Input | `keyboard`, `key_char`, `key_modes`, `key_modifiers`, `hook_thread`, `drop_target`, `drop_plan`, `drop_formats` |
| Shell | `desktop_items`, `icons`, `glyphs`, `shell_items`, `shell_view`, `shell_selection`, `display_settings`, `clipboard`, `file_op`, `drag_image`, `folder_watch`, `folder_peek`, `shortcuts` |
| Takeover | `desktop_shell`, `desktop_icons`, `watchdog`, `desktop_entry` |
| System | `system`, `dpi`, `autostart`, `file_move` |

### Message, timer, and id tables

Never renumber ids; new entries take max + 1.

| Ids | Location | Guard |
|-----|----------|-------|
| `WM_APP + n` (`FRAME` to spaces; `SHOW_SPACES`/`NEW_SPACE`/`OPEN_SETTINGS` cross-process) | `win32/messages.rs` | `ALL` list test |
| `Timer` | `plinth-app/src/app.rs` | `Timer::ALL`, exhaustive `App::on_timer` |
| `MenuId` (below `0x8000` / `SHELL_FIRST_ID`) | `plinth-app/src/app.rs` | `menu_ids_round_trip`, `menu_ids_stay_below_the_shell_range` |
| `field::` settings ids | `settings/ids.rs` | `field_ids_are_unique` |

Page indices (`mod page`) append at the end; `settings::listed_pages` selects
visible pages per scope.

### Events and runtime (`win32/runtime/`, `win32/controller.rs`)

- `EventHandler::on_event(Event, &mut Ui)` is the single app entry point;
  `App::on_event` matches exhaustively.
- `run` initializes OLE (STA) and common controls, finds the desktop host,
  creates the hidden top-level controller window (needed for `TaskbarCreated`
  broadcasts), adds the tray icon, delivers `Event::Started`, and pumps
  messages (`IsDialogMessageW` for Settings). Release builds use GUI
  subsystem; debug keeps a console.
- **Re-entrancy:** handler is moved out of thread-local runtime while running;
  nested events queue for the outermost `dispatch`. Keep `with_runtime`
  borrows short and free of Win32 calls. All stateful statics/thread-locals
  carry `// Process state:`.
- **Exit & verbs:** `App::exit` → `Ui::quit_after` converges Exit, second
  Exit, console close, and `WM_ENDSESSION` on `CloseRequested` (bounded wait
  in `console.rs`). `desktop_entry.rs` and `verb_signal.rs` pass `Verb`s over
  `WM_COPYDATA`; controller replies before dispatch so senders never block.
- **Icons:** `SEASONAL_ICONS` (`plinth-core/src/app_icon.rs`) updates tray,
  Settings, and Debug icons live via `Ui::set_app_icon` at midnight and
  `WM_TIMECHANGE`.

### Space windows & z-order (`win32/space_window/`, `win32/dwm.rs`)

- **Desktop layer:** reuses space windows with `chrome: false` spanning
  `virtual_desktop_rect` (`WS_CHILD` of desktop host when hosted, else
  top-level above `desktop_shell::icon_host`). Event id is 0
  (`DESKTOP_LAYER_ID`); spaces start at 1. Interaction shares `Surface`
  (`app/hit.rs`). Layer stays visible on `Hide spaces` (D9); Quick-hide hides
  spaces + loose icons (D35); Peek temporarily shows spaces without restoring
  Quick-hidden icons (D32).
- **Show Desktop / Peek shield:** `desktop_watch` hooks foreground, minimize,
  desktop-switch, Explorer desktop reorder/show, and `WM_POWERBROADCAST`
  resume (`desktop_watch::on_power_resume`) to keep top-level spaces, shadows,
  and layer above `icon_host` and below taskbars (120 ms focus grace).
  `restack_guard` (`RestackLimiter`) halts runaway reactions and sends one
  `Event::RestackPaused` balloon per session. `dwm::exclude_from_peek` and
  `dwm::disable_transitions` apply DWM flags; `screen_capture::set_excluded`
  / `follow` apply `WDA_EXCLUDEFROMCAPTURE` (D34; unavailable on child windows
  and pre-2004 Win10) to space windows, shadows/overlays, and Plinth-owned
  companion pop-ups (drag ghost, info tip, zoom pop-up, measuring guides).
  OS-owned shell OLE drag images (`IDragSourceHelper`) and native `#32768`
  popup menus (`TrackPopupMenuEx`) stay outside Plinth's ownership.
- **Tab groups (D45):** each member keeps its window; `Ui::hide_tab` /
  `show_tab` exclude hidden tabs from show-all/Peek/hit-tests.
  `App::sync_groups` (`app/tab_groups.rs`) places the new tab in the old
  z-order slot (`zorder::place_above`) before hiding the old.
- Supporting modules: `dwm.rs` (material/corners/border), `composition.rs`,
  `win32/wallpaper.rs` (shared 1/4-res blur cache), `space_animation.rs`,
  `frame_clock.rs`, `space_window/highlight.rs`, `shadow_window.rs` /
  `render/shadow.rs`.

### Drops, drag out, keys, clipboard & shell ops

- **Drops (`drop_target.rs`, `drop_plan.rs`):** every surface is an OLE
  `IDropTarget`. `SpaceScene::drop_into` passes the target; while desktop
  locked it is `DropInto::Refused` so the target itself answers "none" before
  a source can delete files (cached locally against delayed animation scenes
  and re-read after right-drop menus). `App::add_to_space` routes items;
  `notify_moved` notifies open shell views.
- **Drag out (`shell_items::drag_out`):** app builds one drag image
  (`scene::drag_scene`, `DragImage::of_selection`) reused by the in-space
  ghost and shell drag-image manager (including right drags via
  `App::drag_image_of`).
- **Desktop focus & display matching:** clicking a space focuses the desktop
  and clears its selection (`win32/shell_selection.rs`). `win32/display_settings.rs`
  reads `ShellDisplay` (`IShellView` + `SHGetSetSettings`, incl. `icons_only`).
- **Hooks (`hook_thread.rs`, `keyboard.rs`):** `WH_KEYBOARD_LL` and
  `outside_click` run on a dedicated message-only thread so UI stalls never
  cause Windows to drop them. UI sends flag updates over atomics without
  blocking. `ENGINEERING.md` Keys table owns flags/keys.
- **Clipboard / Delete / shell dialogs:** Ctrl+C/X write `CF_HDROP` +
  "Preferred DropEffect". Delete uses `IFileOperation::DeleteItem` (no prompt;
  `restore_recycled` uses `"undelete"`). `RaiseOperationWindows`
  (`win32/file_op.rs`) promotes *visible* shell progress/conflict windows
  topmost so they never open behind foreground apps.

### Rendering (`render/scene.rs`, `render/d2d/`)

- Scenes push only on change and compile into `PreparedScene` for zero-alloc
  paints. Lost devices recreate once and repaint all spaces
  (`runtime::invalidate_spaces`).
- `d2d/item.rs` (`fit_icon_rect`) preserves thumbnail aspect ratios with a
  1 px frame on opaque thumbnails. `d2d/privacy.rs` pre-blurs (D2D Gaussian
  blur or CPU pixelate fallback in `render/privacy.rs`) and draws word bars
  via `draw_name`.
- Animations compute pure frame math in `render/`, apply dirty-band updates
  (Burn cells/margins/flames scale with DPI), and use `win32/overlay.rs` for
  beyond-window art. On Windows 11 composition spaces, Burn renders flames on
  the GPU (`win32/gpu_flame_overlay.rs`, `render/d2d/gpu_flames.rs`) onto a
  click-through `OverlayVisuals` surface (smoke → additive Direct2D teardrop
  tongues with seeded 256×256 scrolling noise, `CLSID_D2D1TableTransfer` fire ramp, and
  Gaussian bloom → ash), and applies a `CLSID_D2D1DisplacementMap` heat-haze
  pass (`render/haze.rs`, `render/d2d/haze.rs`) peaking 20 px above the burning
  edge and fading past 60 px, falling back to CPU `win32/flame_overlay.rs` on
  Windows 10 and accent spaces. Magic lamp starts its clock after snapshot prep
  and keeps the space/overlay handoff overlap-free. Experimental effects marked
  `debug_only` (Smoke) stay out of Settings unless already chosen while
  remaining selectable in `--debug`, and hand their flying title/item sprites
  back to the window without a gap on show completion.
- Per-item glide (`render/glide.rs`, `render/d2d/glide.rs`,
  `win32/space_window/glide.rs`, F-95) animates moved items smoothly, scales
  arriving items in, and crumples deleted items away over 220 ms on sort,
  Arrange, and lens updates when Windows animations are on (suppressing glide
  during scrolls, space resizes, drags/marquees, renames, view changes, and on
  the desktop layer).
- `ZoomBar` (`win32/zoom_bar.rs`, `render/zoom_bar.rs`) is a topmost
  non-activating pop-up using the active space's theme.
- **Desktop overview map (`plinth-core/src/overview.rs`, `render/overview.rs`,
  `render/d2d/overview.rs`, `win32/overview.rs`, `app/overview.rs`, F-47,
  D67):** topmost never-activated Direct2D overlay projecting all connected
  monitors proportionally (plus a Parked tray for disconnected-monitor spaces)
  with clickable per-monitor page pills, scaled miniature spaces (fold, lock,
  lens, and tab-group indicators), live drag-to-move across monitors committed
  in one Undo entry (respecting desktop, space, and template locks), keyboard
  navigation (`Arrows`/`Tab`/`Enter`/`Esc`), and outside-click dismissal.

### Native UI (`ui.rs`, `win32/settings_window/`, `win32/debug_window/`)

- **Settings window:** data-driven scopes/categories/page panes with
  `settings_cards::card_plan` grouping and adaptive `settings_layout`. Page
  switches happen client-side in one paint (`commands::show_page`, logging
  `"settings: switched page"`). Tall pages use `ScrollWindowEx(SW_SCROLLCHILDREN)`
  with `cards::erase_page`; `PageScroll::reveal` scrolls focused Tab targets
  into view; closed drop-downs step on wheel; sliders pass wheel to page
  (`win32/wheel_to_page.rs`).
- **Session vs committed:** `App::dispatch_preview` edits preview state;
  `App::dispatch` / `App::choice` commit immediately and update only their
  field in the Cancel baseline (D47). Immediate commits with notes: header
  icon/name rename, Change folder…, Items X/+, Delete space, Fit to contents.
  `SettingsNav` groups categories (`settings/nav_groups.rs`) and powers
  scope-aware search.
- **Review & modal dialogs:** `win32/review_dialog/` renders `Review`
  (`plinth-core/src/review/`) with `ReviewPictures` drawn from the modal
  loop (`dialog::run_modal_with`), never the wndproc. Modal dialogs share
  `dialog_controls` Fluent chrome and `Ui::set_ui_dark` (incl.
  `message_dialog` and `InfoTip::set_dark`). Recent colors update via queued
  `Event::RecentColors` stored outside `window`. Highlight fades 150/250 ms
  for ~1.2 s (`Timer::Highlight`).
- **Dark mode:** `dark_mode::theme_children` applies `DarkMode_Explorer` for
  dark scroll bars and `DarkMode_ItemsView` + header subclass for list views.
  `UiColors::for_system` reads WinRT `UISettings` accent shades.
- **Debug window (`--debug`, D14):** modeless `DebugPanel` refreshed via
  `Timer::DebugRefresh` and fed by `debug_log.rs` on `Timer::DebugLog`
  (virtual list view over `ConsoleModel`). Session-only except Animation and
  Shadow settings boxes.

### Desktop shell, watches, icons, DPI, hotkeys

- `folder_watch/` runs an IOCP worker (`"plinth-folder-watch"`) for local
  watches and lazily spawns a separate worker (`"plinth-folder-watch-net"`)
  for UNC paths and mapped network drives (`is_network_path`) with exponential
  network-retry backoff and bounded shutdown (`DRAIN_MS`), so a dropped share
  cannot stall local lenses, the desktop watch, or exit. Stale listings drop
  by folder path. Personal desktop watches feed `DesktopRules` even with
  takeover off (first listing sets baseline). Start-menu changes and
  WinRT `PackageCatalog` Store-package events (`Event::AppsChanged`) refresh
  `Ui::installed_apps` after 5 s (`Timer::AppList`).
- `win32/icons/` runs two-phase workers: `"plinth-icons"` (icons + cached
  thumbnails) ahead of `"plinth-thumbs"` (uncached `IShellItemImageFactory`,
  never hydrating cloud placeholders), bounded by `DEFAULT_MAX_BYTES`.
- `desktop_shell.rs`, `desktop_icons.rs`, and `watchdog.rs` implement takeover
  (D8). Use `dpi.rs` (per-monitor v2), `system.rs`, and `hotkey.rs`
  (`HOTKEY_BINDINGS` order = registration index).

## 7. Runtime flow

1. `main` parses CLI, sets up `tracing` (`-v`/`-vv`, `RUST_LOG`, optional
   `--debug` ring), logs panics in all builds, and calls `bootstrap::run`.
2. `bootstrap::run` enables DPI awareness, resolves `ConfigStore`, and hands
   off `--show`/`--new-space`/`--verb`/`--settings`/plain re-launches to the
   existing controller for that config path (~5 s wait). Otherwise loads/migrates
   config (backups before fallback; aborts if unreadable/backup fails), runs
   first-launch welcome if missing profile, launches `plinth_platform::run`,
   and releases the instance claim before running any `InstallOnExit` installer.
3. `on_started` sets dark mode, registers hotkeys, syncs desktop verb and Run
   key, reads `ShellDisplay`, applies takeover/start-hidden, creates space
   windows, prepares scenes hidden (150 ms startup deadline before showing),
   requests startup `FactBatch` refreshes, and runs non-handed-off verbs.
4. Events update selection/hover, drag/resize/scroll, fold, open menus/items,
   and route drops (`ItemStore` / `IFileOperation`). Layout edits debounce
   saves (~700 ms); file ops and Apply/OK save immediately.
5. Settings edits preview live, coalesced by idle `Timer::Preview`. Ordinary
   saves swap in `Session::swap_committed`. Apply atomically updates hotkeys
   (`Hotkeys::apply`), writes config, then advances baseline and runs
   `run_post_apply` (Run key, takeover, updater, icon downloads); write
   failure rolls hotkeys back and keeps the draft open. Cancel restores
   committed state (`needs_relayout` / `needs_restyle`).
6. `CloseRequested` unregisters hotkeys, cancels rename, discards previews,
   flushes save, removes desktop verb, restores Explorer icons, signals
   watchdog clean exit, and releases COM.

## 8. Controls (current)

User-facing lists live in `README.md` Controls; watched keys live in
`ENGINEERING.md`'s Keys table. Only exact steps, ranges, and edge cases stay
here:

- **Scroll bars:** `ViewCache` stores track rects in desktop coords; track
  clicks beat rows/resize edges and page by visible area (excluding Details
  header). `ThumbMetrics::track_margin` keeps vertical/horizontal bars apart.
  Details sideways scroll uses Shift+wheel / tilt wheel (`details_max_scroll`,
  `DetailsView::row_contents`); `F2` scrolls back to column 0.
- **Zoom (D52):** desktop zoom steps 8 px (16–256 px, `MatchExplorer`) or 10%
  (`Custom`). Space zoom steps `SpaceView.icon_size` 8 px across 16–256 px,
  crossing into `SmallIcons`..`Content` while `zoom_switches_views` is on.
  `ZoomBar` shows `48 px = 100%` or view name, greys buttons at ends, hides
  after 2 s (paused while hovered).
- **Tabs & filter tabs (D45):** per-space strip thickness is `20–120 px`.
  Group title bars keep a free end drag grip; `Drag::Tab` reorders along bar
  or detaches one title-bar height off; title drag over another unlocked bar
  merges; Esc reverts (`App::revert_open_entry`). `FILTER_PRESETS` creates
  same-folder filter tabs; `Custom…` focuses `Show only`
  (`Ui::focus_settings_field`).
- **Inline rename & filter (D33):** icon rename spans label; row/title hug
  text. Icon button asks `App::ask_icon_consent` before opening picker while
  rename stays open behind `dialog::is_modal_dialog`. Empty lens title
  resumes following folder. Hiding a space releases filter focus without
  clearing query (except `never_hide` spaces during Quick-hide).
- **Cross-space keyboard navigation (`plinth-core/src/nav.rs`, `app/nav.rs`, D66):**
  **Focus desktop spaces** global hotkey reveals hidden spaces if needed,
  focuses the desktop shell (`Ui::on_desktop_click`), and enters the last or
  first reading-order space. While a surface is current, `F6` / `Shift+F6`
  cycles active-page visible spaces and the taken-over desktop layer,
  `Ctrl+Tab` / `Ctrl+Shift+Tab` cycles grouped or paginated tabs (falling back
  to surfaces), and `Ctrl+Shift+Arrows` jumps spatially across spaces. Focused
  spaces draw a subtle keyboard focus outline (`SpaceScene::keyboard_focused`);
  `Enter` unfolds a folded focused space; first `Esc` clears selected
  items/spaces while keeping surface focus, and second `Esc` releases focus.
- **Menus & Lock (D57, D59):** Undo submenu keys by stack position (stops on
  stale/rollback failure); `STORED_FILES_CHOICES` picks stored-file target on
  delete. `App::operand_paths` feeds selection item menu/Properties (D53).
  `desktop_lock::{gate,gesture,menu}` refuses before file ops, flashes on
  drag threshold, greys Explorer verbs via `win32/shell_verbs.rs`, and calls
  `Ui::pause_keys` after toggling. `ShakeDetector` (`app/pointer/shake.rs`)
  calls `Reflow` on unlocked, unfolded normal spaces.
- **Cleanup, collections, suggestions (D54, D58, D60, D62):**
  `App::organize_desktop` stops if snapshot fails, moves via
  `storage::move_exact`, records `FileChange::Filed`, and stops cross-drive
  moves after first cross-drive failure. `App::new_collection` uses
  `Ui::installed_apps` + `store_games` (`StoreGame::if_present`, covering
  Steam, Epic Games Store `.item` manifests, and GOG registry entries),
  `SpaceFit` (`OfferedView`), and `FolderPeek` for `StandardFolder` lenses.
  `Timer::AppSuggestions` waits for rename/drag end once per empty space.
- **Presets & Peek (D32):** `OPACITY_PRESETS`, `ICON_SIZE_PRESETS`,
  `VIEW_PRESETS`, `SORT_MENU_IDS`, `NEW_SHORTCUT_ENTRIES` live in `app/ids.rs`;
  `VIEW_MODES`/`SORT_KEYS` in `settings/tables.rs`. Peek tracks promoted
  spaces in `PEEK` inside `win32/space_window/zorder.rs`, isolated from
  `runtime.on_top` and `SHIELD`. Hidden `--debug` flag lives in `cli.rs`.
- **Desktop menu integration:** takeover menu removes opaque black borders on
  temporary copies of shell icons (file menus keep originals) and drops a
  shell command only when its label uniquely matches a Plinth command.

## 9. Feature parity

Moved to `ROADMAP.md` section 7 (kept for stable section numbering).

## 10. Known limitations and technical debt

- **Desktop takeover:** relies on undocumented Explorer internals; watchdog
  (`plinth-watchdog.exe`) handles crashes. A primary taskbar can occasionally
  lose topmost below the full-screen layer; `App::check_taskbars` (5 s tick)
  sinks the layer back and logs foreground details (fallback fix: one layer
  per monitor).
- **In-place legacy items are not watched:** stored files refresh live via
  `WatchKey::Store` (`F-105`), but items listed outside storage only prune on
  action or startup. Offline drives/shares never prune.
- **Undocumented APIs:** blur uses `SetWindowCompositionAttribute` (falls back
  to tint if removed); dark menus/scroll bars use undocumented `uxtheme`
  exports (custom `message_dialog` dialogs follow `Ui::set_ui_dark`). Rounded
  corners require Windows 11.
- **Per-monitor DPI:** cross-DPI drag positioning is computed from target grid
  but needs on-screen verification (`TASKS.md` section V).
- **Start/taskbar drags & UIPI:** drag payloads are undocumented and vary by
  item (`TASKS.md` L1). Elevated Plinth blocks drops from Explorer/Start.
- **Fixed placement per run:** `--placement` cannot switch live (recreating
  windows would drop blur); only top-level placement supports blur.
- **Icon cache invalidation:** covers mutations, shell verbs, renames, desktop
  syncs, lens listings, and store refreshes; external edits to in-place files
  keep stale icons until reload.
- **Input & shell limits:** wheel needs Windows "scroll inactive windows";
  inline rename has no IME composition (`TASKS.md` R21); Explorer matching
  reads desktop options only (not individual Explorer windows); selection is
  per space; clipboard/delete use `CF_HDROP` for files only; Shift-drop
  intentionally inverts Explorer on normal spaces (keeps originals).
- **Legacy Win11 desktop verb:** `DesktopBackground\Shell` entries appear
  under "Show more options" on Windows 11; top-level placement requires an
  `IExplorerCommand` handler in a signed MSIX sparse package (`TASKS.md` R11).
- **Packaging, signing, auto-update:** per-user NSIS into
  `%LocalAppData%\Plinth.App` (separate from `%LocalAppData%\Plinth`),
  silently uninstalls legacy DeskSpace v0.4.1, refuses installing ARM64 builds
  on non-ARM64 hosts (`packaging/nsis/installer.nsi`), and stays unsigned until
  `R10` SignPath secrets are enabled. Stable x64 releases also ship a
  machine-wide WiX MSI (`packaging/wix/main.wxs`) installing into
  `%ProgramFiles%\Plinth` with an optional all-users `HKLM` Run entry
  (`STARTWITHWINDOWS=1`) and opt-in Public Desktop shortcut
  (`DESKTOPSHORTCUT=0`). `plinth_update::install_kind` (`InstallKind`)
  automatically disables in-app self-update on machine-wide Program Files and
  read-only install roots (`InstallKind::ManagedReadOnly`). Opt-in
  minisign-signed `latest.json` updater (`plinth-update`, `Platform::feed_key`
  for `windows-x86_64` and `windows-aarch64`, `Flow::follow`) supports
  quiet-moment auto-install (10 min idle) and `update-prerelease` channel;
  failed installs relaunch with `Cli::relaunch_args` without repeating
  one-shot flags/verbs. Disabled when `UPDATE_PUBKEY` is unset. Reproducible
  via `--remap-path-prefix` / `/Brepro`. Apache-2.0 (`LICENSE` and `NOTICE`
  ship in releases).

## 11. Glossary

- **Space:** movable desktop container (normal spaces hold shortcuts; lenses
  mirror folders).
- **Storage:** shared managed folder holding normal spaces' shortcuts (D3).
- **Lens:** live folder mirror (`SpaceSource::Folder`); deleting removes only
  the view (D3).
- **Watch:** `ReadDirectoryChangesW` notification triggering an off-thread
  listing.
- **Debounce:** 150 ms quiet window (`Coalescer` in
  `win32/folder_watch/timing.rs`) coalescing bursts of file changes.
- **I/O completion port:** shared queue multiplexing all folder watches and
  UI control packets.
- **Shell file operation:** `IFileOperation` (`win32/file_op.rs`) for
  Explorer-style move/copy/delete with conflict dialogs.
- **User-sized:** space manually resized (keeps size and scrolls; Fit to
  contents resets it).
- **Fold:** collapse a space to its title bar (config key remains `rolled_up`).
- **Auto-hide / Quick-hide:** hide spaces and loose desktop icons until
  restored.
- **Placement:** top-level vs desktop-hosted (`Progman`/`WorkerW` child).
- **Scene:** renderer-agnostic `SpaceScene` emitted by the app.
- **Material / backdrop:** blur or wallpaper-sampled layer behind a space tint.
