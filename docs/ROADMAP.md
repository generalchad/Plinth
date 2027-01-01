# ROADMAP

The plan for bringing Plinth to feature parity with comparable tools.
`CONTEXT.md` describes the current architecture, `ENGINEERING.md` the rules,
and `TASKS.md` the open work items and recipes.

How to read this file:

- Sections 1-3 are stable: vision, locked decisions, and principles.
- Section 4 states where the project is and what comes next.
- Section 5 lists milestones in dependency order (`M0`-`M10`).
- Section 7 is the single feature index (`F-01`-`F-108`). IDs (`F-xx`,
  `Mx`, `Dx`, `Yx`) are cited from code and docs; never renumber them.
- See the [changelog](../CHANGELOG.md) for releases and `git log` for dated
  verification and task history.

## 1. Vision

A native, lightweight, offline Windows desktop organizer that:

- owns the desktop icon layer and draws real desktop items itself,
- groups items into movable, resizable, lockable spaces,
- mirrors folders as live lenses,
- hides and reveals everything quickly (folding, auto-hide, peek),
- looks and feels modern (per-pixel alpha, blur, animation),
- stays configurable from a tray app, context menus, and a settings window,
- and speaks the user's language.

## 2. Decisions locked

- **D1. Desktop takeover.** Plinth hides Explorer's `SHELLDLL_DefView` icon
  listview and draws desktop items itself on a desktop-hosted window. Items
  are real filesystem entries, so moving an item into a space moves the file.

- **D2. Rendering backend.** Each space is its own Direct2D/DirectWrite
  premultiplied-alpha HWND over a DWM-extended frame. Blur comes from the
  accent policy (`SetWindowCompositionAttribute`), and corners/dark mode from
  DWM. Spaces paint their own border (white in dark mode, black in light;
  Windows accent colors only selection) so animations affect it.
  `DWMWA_SYSTEMBACKDROP_TYPE` is rejected because it only renders on active
  windows. Without the accent API spaces use a translucent tint; rounded
  corners require Windows 11; desktop-hosted spaces are opaque.

- **D3. Item storage model.** Lenses and normal spaces stay strictly separate:
  - *Lenses* mirror a real folder live and never bind the store or a folder
    inside it. Drops move (or Copy here) via `IFileOperation`; Shift/keep-in-place
    is refused. Deleting a lens never deletes its folder; deleting an item
    recycles the real file.
  - *Normal spaces* hold `.lnk` shortcuts in one shared managed store
    (`%LOCALAPPDATA%\Plinth\Plinth\data\storage`, or `storage` beside
    `--config`). Dropping a `.lnk` moves it in (or copies if Shift/Alt, cross-drive,
    locked, or from a lens); dropping a plain file, folder, or lens item creates
    a `.lnk` via `App::create_shortcuts` and leaves the original. Right-drop
    offers "Move here" and "Create shortcuts here". Paste keeps originals.
    "Add files…" is lens-only; normal spaces offer New shortcut.
  - *Safety:* live stored-file refresh (F-105) matches the store path and its
    resolved path in memory without probing disconnected shares. Items on
    unreachable drives/shares stay listed. Name clashes append ` (2)`.
    Deleting a space with stored files prompts "Move to the desktop" (default)
    or "Delete them" (Recycle Bin) as one undo; removing one stored item
    recycles it (in-place legacy items are only unlisted).

- **D4. v0.2 scope.** First usable release ships a tray icon, right-click
  context menus, and a settings window.

- **D5. Naming.** Containers are *spaces* (`Space`, `SpaceId`). Folder mirrors
  are *lenses* in UI/docs and `SpaceSource::Folder` in code.

- **D6. Distribution and updates.**
  - *Packages & layout:* GitHub Releases ships per-user `cargo-packager` NSIS
    installers for both x64 and ARM64 (`F-82`) into `%LocalAppData%\Plinth.App`
    (kept separate from `%LocalAppData%\Plinth\Plinth\data` and
    `%AppData%\Plinth\Plinth\config` so uninstall never deletes stored files),
    portable zips (notify-only updates), and a machine-wide x64 WiX MSI
    (`F-86`, `packaging/wix/main.wxs`) into `%ProgramFiles%\Plinth` with an
    all-users `HKLM` startup entry and automatic self-update disable on
    Program Files and read-only install roots (`InstallKind::ManagedReadOnly`).
    NSIS uninstall removes the Run value and desktop verb, runs silently over
    legacy DeskSpace v0.4.1 installs, and the ARM64 installer refuses to
    install on non-ARM64 Windows.
  - *Updates:* `cargo-packager-updater` reads minisign-signed multi-architecture
    `latest.json` assets (`windows-x86_64` and `windows-aarch64`). Checking is
    opt-in (off by default, 24 h timer + manual tray entry). "Update / Later /
    Skip" restarts via normal teardown; failed installs relaunch with the same
    config without repeating one-shot actions. Optional automatic silent
    install runs after 10 min idle (never during fullscreen, settings, or
    rename). Opt-in pre-release channel reads the rolling `update-prerelease`
    feed; changing channels cancels stale pending work.
  - *Planned:* winget after the first stable release (`R13`).
  - *Signing:* SignPath Foundation workflow is wired and secret-gated;
    minisign authenticates updates meanwhile.

- **D7. Desktop takeover model.** Loose desktop icons live in `DesktopLayer`
  (absolute virtual-desktop coords, no chrome), refreshed from the shell via
  `Command::SyncDesktop`. Interaction code takes a `Surface` (`Space(id)` or
  `Desktop`). Dropping onto the taken-over desktop opens a new space at the
  drop point (nudged clear by one gutter); loose items leave spaces only when
  a space is deleted.

- **D8. Takeover placement and safety.** The desktop layer is a `WS_CHILD` of
  the desktop host (`Progman` / wallpaper `WorkerW`). Top-level spaces are
  `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`, ignore `SC_MINIMIZE`, set
  `DWMWA_EXCLUDED_FROM_PEEK`, and anchor above `desktop_shell::icon_host()`
  (tracked via `SetWinEventHook`) so Show Desktop (`Win+D`) and Aero Peek
  never bury or turn them to outlines. Takeover hides every nested
  `SysListView32` under `SHELLDLL_DefView`, re-hides after Explorer restarts
  and resume from sleep, and launches a watchdog helper to restore icons on
  crash. Takeover defaults **on** for fresh profiles/missing settings while
  preserving explicit opt-outs.

- **D9. Interaction and build decisions.** On the desktop layer under Match
  Explorer, Ctrl+wheel drives Explorer's desktop icon size (per-space zoom
  follows D52). `rust-toolchain.toml` pins the exact toolchain; `rust-version`
  in `Cargo.toml` stays the MSRV. Right-button drag always starts an
  Explorer-style shell drag. "Hide spaces" leaves the desktop layer visible
  (hiding both is Quick-hide, D35).

- **D10. New space placement.** Click/pointer picks only the monitor. New
  spaces go one median gutter right of that monitor's top row (wrapping to the
  next row, then below all spaces, or top-left on an empty monitor), falling
  back to the click/pointer if no clear slot fits.

- **D11. Undo.** Session-only multi-level Undo/Redo (~50 entries) via
  `Command` restores; session IDs are never reused. Restores verify space
  state (excluding lens items and item facts) and file positions before
  touching disk, rolling back completed steps on partial failure (including
  failed initial space deletes, retaining the space and reporting any
  unrecovered paths). `Ctrl+Z`/`Ctrl+Y` act when a space is current. Space and
  tray menus show a single-click entry for one action and an Undo submenu
  (newest first) for multiple; Redo and the desktop menu stay single-step.

- **D12. Animations.** Three moments (`Startup`, `Delete`, `Fold`) share one
  `EFFECTS` table (`None`, `Roll`, `Fade`, `Pixelate`, `Gradient`, `Dissolve`,
  `Fly`, `CRT` with white flash, `Burn` with uneven spread/embers/ash/smoke,
  `Smoke` debug-only, `Bounce`, `Scroll`, `Magic lamp` Genie S-curves to
  pill/tray, `Black hole` composition-only). Fold allows `None`, `Roll`,
  `Scroll`, and `Magic lamp`. Only startup/exit stagger. Duration is
  100–1000 ms with per-effect pacing, reversible mid-flight, and disabled when
  Windows' `SPI_GETCLIENTAREAANIMATION` is off. The app emits `Play`; the
  platform runs per display refresh using `Content`/`Overlay`. Composition
  spaces mask host-backdrop blur via D2D AlphaMask; accent fallback steps blur
  when unavailable or when Windows transparency is off. Config key `rolled_up`
  is preserved. Built-in Fade, Roll, Fly, Gradient, and Pixelate play from
  declarative `Recipe` rows, and `.plinth-effect.toml` effect packs load from
  `effects/` (stored by file name, falling back to `Fade`/`Roll` with a
  warning if missing, excluded from Fold unless Roll-compatible; examples in
  `assets/effects/`). On Windows 11 composition spaces, Burn renders flames on
  the GPU onto a click-through `WS_EX_LAYERED | WS_EX_TRANSPARENT |
  WS_EX_NOREDIRECTIONBITMAP` composition overlay (verified click-through via
  `WindowFromPoint` on Win11) in smoke → flames (+ sparks + 6×scale 60%
  Gaussian bloom) → ash order and applies a `CLSID_D2D1DisplacementMap` heat
  haze over burning space contents (peaking 20 px above the burning edge, gone
  past 60 px, scale 4×scale px), keeping the CPU `LayeredOverlay` fallback on
  Windows 10 and accent spaces.

- **D13. Graceful startup and exit.** Startup plays Startup's In staggered;
  exit plays Startup's Out in reverse reading order, capped at `EXIT_LIMIT`
  (2 s), before teardown restores Explorer's icons. A second Exit quits at
  once; Windows shutdown/sign-out/Ctrl+C skip the animation.

- **D14. The debug window.** Hidden `--debug` flag opens a modeless,
  data-driven `DebugPanel` with a live 10,000-line ring log console (panics
  logged in every build). Actions call existing app paths with no undo entry
  (Animation and Shadow settings boxes are exceptions that save immediately).
  Destructive actions confirm with the config path and real-config warning.
  See the [debug control recipe](TASKS.md#recipe-a-debug-control).

- **D15. Drawn shadows.** Each composition space (and unrounded accent
  space) casts its own layered, click-through shadow window directly below it.
  Clear spaces, rounded accent spaces (DWM shadow), hosted spaces, and the
  desktop layer cast none. Per-space look settings control visibility, size,
  and opacity (black's own alpha; blur peaks ~75% below / ~50% beside).
  Shadows hide while clipped or transformed (Fly, Bounce, Black hole).

- **D16. Space icons.** Table-driven Iconify JSON packs (`ICON_SETS`, Fluent
  UI System Icons first), keyed by prefix and signed-downloaded on demand only
  after user consent (default declined; disabled without a signing key). Pure
  word/stem matching runs against curated terms and pack names. Saved as
  `automatic`, `none`, or `<prefix>:<name>` (names never dropped). Display-only
  on the desktop except during rename; Settings headers allow double-click at
  any time.

- **D17. Views, sort rules, and lens settings.** `VIEW_MODES` (Settings icon
  size plus Explorer's eight views) live per space on `SpaceView`, not
  `SpaceLook`. Order-placed views (`SmallIcons`, `List`, `Details`, `Tiles`,
  `Content`) never overwrite `Item.position`. File/folder sizes follow
  Explorer's adaptive units and precision. `SortRule` serves both spaces
  (optional Keep sorted) and lenses (always kept sorted). Status bar is
  per-space chrome (off for new spaces, on for new lenses). Lens titles follow
  `folder`, `profile`, `full`, or `custom` (manual rename sets `custom`).

- **D18. Lens and view extras.** In-place subfolder browsing is session-only,
  never leaves the lens root, and holds the watch handle on the root so
  renaming it still works. Group by works on every space (folded groups are
  session-only and unselectable). Ctrl+wheel view stepping is unified with
  D52. Lens `Show only` (files only) and `Hide` (files + folders) use capped
  linear wildcards. Extensions (`Automatic`/`Show`/`Hide`), Details column
  choice/width/order (+ Date created), Compact view, and title path hover tips
  are per space. F-40 closes with no desktop view-mode mapping.

- **D19. A lens follows its folder.** Same-volume renames/moves update the
  lens via one undo entry and show a ~3 s `SpaceScene::notice` ("Folder
  moved:"). Moves into the Recycle Bin or storage folder are never followed.
  If a browsed subfolder moves, the lens returns to its root. F2 remains a
  nickname.

- **D20. Translation format.** Fluent (`fluent-bundle`) with embedded
  catalogs so the portable zip stays single-file, guarded by a test verifying
  every key has English text.

- **D21. Measuring guides and snapping.** Moving/resizing snaps to sibling
  edges/centers, work-area centers/margins, and the inferred median gutter
  before falling back to the uniform grid (`snap_to_spaces`). Live guide lines
  and pixel gap badges (`show_measuring_guides`) render in a click-through
  overlay. `Alt` bypasses snapping and cell fitting.

- **D22. Resizing follows the view's grid.** `GridSpec::fit_to_grid` fits
  edges to the active view's cells (Details/Content fit rows only; width uses
  `snap`), bounded by the space's monitor work area. Dead zone is half the
  shorter item side (min half `snap`). Edges aligned to another space stay
  unrounded.

- **D23. Fit to contents.** Available on space menu, item menu, and View page
  using the space's monitor center. Prompts (Cancel default) if the fit
  exceeds 30% of usable area or overflows either dimension; Continue shifts
  inward, caps to the work area, and scrolls.

- **D24. Details scrolls sideways.** Session-only horizontal offset clamped by
  `details_max_scroll`, scrolled via Shift+wheel/tilt wheel. All scroll bars
  support thumb drag and track paging with priority over items/resize edges.

- **D25. Measuring labels.** `Ui::measure_label_widths` uses DirectWrite on
  the longest 64 candidate strings with no worker or cache; never called per
  scene or wheel notch.

- **D26. Settings window polish.** Scopes split into `Plinth` (app/Windows),
  `All spaces` (shared defaults/look), and per-space/lens pages. Closed
  drop-downs keep native wheel stepping. Highlight outline fades (150/250 ms).
  Space headers pair icon + name (double-click to pick/rename); long names
  scroll slowly with tooltips. Fields sit on grouped cards with plain-language
  scope banners; only space fonts are configurable. Window is resizable and
  maximized-capable (session-only size) with adaptive stacking.

- **D27. Draw a space on the desktop.** Right-dragging empty desktop draws a
  lasso offering "New space here", "New lens here…", and (if icons enclosed)
  "New space with these N items" as one undo, fitted to the grid unless off
  and greyed under desktop lock. Works on both the taken-over desktop and
  Explorer's desktop (shared non-swallowing `WH_MOUSE_LL` hook when takeover
  is off, reading enclosed paths via `IFolderView` + `ClientToScreen`).

- **D28. Items hug like Explorer.** Icon-view highlights wrap the icon and its
  actual wrapped label lines; rows tighten to a 1 px gap (custom spacing under
  Custom). The desktop layer keeps Explorer's cell step. Spaces put check
  boxes in the highlight corner; the desktop layer puts them on the icon.

- **D29. A lens keeps its size.** Lenses do not auto-resize on folder changes
  by default (`resize_to_fit` opt-in, off). Manual Fit is available on
  unlocked Details lenses only, fitting columns and width in batches while
  keeping height.

- **D30. Smart lenses.** `limit` ("Show at most") and modified-within-N-days
  window apply to files and folders alike. Order: filter/window, sort, limit.
  Window cutoff refreshes hourly without re-reading disk.

- **D31. OneDrive status icons outside Details.** On OneDrive lenses,
  non-Details views draw a 12 px `CloudStatus` glyph + 3 px gap inline before
  line 1 (Grid left-aligns and narrows wrapping to match; hidden during
  rename). Local lenses and normal spaces are untouched.

- **D32. Peek overlay.** Configurable hotkey + tray entry (plus opt-in
  `Win+Space` hook toggle, warning it overrides input switching) promotes
  visible spaces into a dedicated topmost band below foreign topmost windows
  (keeping taskbars clickable). Dismisses on hotkey, `Esc`, outside click,
  launching a non-folder, or drag out. Temporarily shows hidden spaces and
  never clears `--on-top`.

- **D33. Inline search/filter bar.** `Ctrl+F` (and space menu "Filter
  items…") opens a session-only title-bar filter box without shifting content.
  Optional `type_to_filter` opens it on typing. Matches displayed labels
  case-insensitively via pure `FilterProjection` composed with `ViewLayout`
  and `Grouping` (50,000-item safe). Uses `EDITING | FILTERING` hook mode.

- **D34. Privacy mode and capture exclusion.** Per-space saved switches plus a
  session-only global toggle blur icons (D2D Gaussian blur, CPU pixelate
  fallback), redact names/details/optional titles as word bars, and suppress
  info tips until hover/keyboard/rename (400 ms leave grace). Companion switch
  applies `WDA_EXCLUDEFROMCAPTURE` to spaces, shadows, and overlays (`F-98`).

- **D35. Quick-hide.** Empty-desktop double-click (layer or shared hook),
  tray, or hotkey hides spaces and loose desktop icons together. Global
  "Keep loose icons visible" and per-space `never_hide` ("Keep visible in
  Quick-hide") exempt items. Idle auto-hide (`F-11`) shares the same path.

- **D36. Fold open modes and compact bar.** Per-space `FoldSettings` overrides
  `new_space_fold`: `open_mode` (`Manual`/`Hover`/`Click`), `hover_delay_ms`,
  `idle_fold_secs`, `compact`, and `anchor` (`Left`/`Center`/`Right`).
  `Theme::fold_button` controls the chevron (`OnHover`/`Always`/`Hidden`).
  Hover/click/drag-over unfold is session-only (400 ms leave grace; paused
  by menus/rename/filter/drag); "Unfold (keep open)" pins it open.

- **D37. Acrylic, Blur, Mica, icon tint, and wallpaper tint.** On composition,
  `Backdrop::Acrylic` adds frosted grain and luminosity over live blur;
  `Backdrop::Blur` stays clean. `Backdrop::Wallpaper` (**Mica**) samples a
  shared 1/4-res Gaussian-blurred wallpaper cache (never other windows).
  Icon tint shades item icons only (solid color or per-monitor wallpaper
  average), keeping thumbnails, title icons, and the desktop layer untinted.
  Wallpaper tint derives a softened WCAG-readable background color under each
  space and follows drags.

- **D38. Multi-monitor resilience.** Identifies monitors stably via
  `QueryDisplayConfig` IDs with fallback. Spaces store monitor affinity and
  logical 96-DPI work-area-relative home rects; disconnected monitors park
  spaces in session state and restore them on reconnect without drift.
  Exact pixels survive unchanged reconciles and each edge scales separately.

- **D39. Snapshots.** `.plinth-snapshot.toml` packs store layout plus a
  managed-store manifest (no file copies). Bulk operations keep the last 10
  automatic snapshots. Restore never deletes or overwrites user files and
  reports missing items. Combines optionally with D50 as a Full backup.

- **D40. Multi-page layouts and virtual desktops.** Per-monitor named pages
  share the single store, with `Pin to all pages`, floating switcher bar,
  hotkeys, menus, optional empty-desktop swipe/tilt, and Instant/Fade/Fly
  transitions (`C28`). Windows Virtual Desktop assignment (`F-94`) is
  deferred: an empirical Windows 11 spike against two live virtual desktops
  showed that `IVirtualDesktopManager` returns `TYPE_E_ELEMENTNOTFOUND`
  (`0x8002802B`) for Plinth's `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` space
  windows (both accent and `WS_EX_NOREDIRECTIONBITMAP` composition), returns
  `GUID_NULL` for windows hidden from the taskbar via hidden-tool ownership
  or `ITaskbarList::DeleteTab`, and treats `MoveWindowToDesktop` as a no-op
  with `DWMWA_CLOAKED = 0` on all of them. Only live taskbar
  `WS_EX_APPWINDOW` windows are managed and cloaked by `IVirtualDesktopManager`,
  which would pollute the taskbar/Alt+Tab and break `Win+D` exclusion.
  Revisit only if Windows adds a public virtual-desktop API for tool windows
  or desktop-pinned apps.

- **D41. Event-driven auto-consolidate rules.** Ordered first-match-wins
  rules (extension, wildcard glob, age) route incoming desktop files using D3
  semantics (moves into lenses, shortcuts into spaces) even with takeover off.
  Skips partial downloads, locked files, and recent returns; existing files
  require manual review. Takes an automatic snapshot, records undo, and shows
  `SpaceScene::notice`.

- **D42. Multi-space selection.** Ctrl+click title bars (plus marquee on the
  taken-over desktop) selects multiple spaces with a steady accent outline.
  `Command::MoveSpaces` refuses locked spaces, integrates snapping/guides,
  and records one undo. Batch Lock, Fold, and Delete act on the selection.

- **D43. Clickable lens breadcrumbs.** DirectWrite cluster rects make
  ancestor segments (and leading `…` for root) clickable jump targets with
  underline/hand cursor and drop targets for moving/copying into ancestors.

- **D44. Single-click to open.** `Automatic` (follows Explorer via
  `SHGetSetSettings`), `SingleClick`, or `DoubleClick`. Hover selects after
  system delay and underlines labels while keeping drags, marquee, multi-select,
  and rename working. Desktop layer follows.

- **D45. Tabs in spaces.** Phase 1 adds per-space pagination (`Fit` /
  `ByGroup`) inside each space. Phase 2 merges spaces/lenses into shared
  frames via `TabMembership`: each member keeps its own window, items, watch,
  and look; only the active tab shows. Equal-width title tabs leave a free
  drag grip; wheel switches tabs; dragging merges/reorders/detaches (detached
  space fits contents up to 30% area). Filter tabs (`F-102`) are same-folder
  lenses with `Show only` patterns, marked by a magnifier icon.

- **D46. Packs, colour schemes, and scripting verbs.** `pack.rs` provides
  `PackHeader`, `read_capped`, and `PackKind`. `ColorScheme` stores
  `.plinth-colors.toml` packs. Scripting verbs run over `WM_COPYDATA`
  (`SendMessageTimeoutW`, 4 KiB UTF-8, same-session + UIPI check) via `Verb` /
  `VERBS` (`show`, `hide`, `new-space`, `settings`, `apply-theme`,
  `export-settings`, `import-settings`).

- **D47. Item presets and table-driven settings.** `Compact` and `Spacious`
  live in `Preset` on `Theme`, seeding `Custom` on switch. Settings fields
  use `Setting<T>` row tables (with `Env` context and shared `const fn`
  helpers); session-driven fields and `ANIMATION_CARDS` stay hand-written.
  Committed menu edits override only that option in an open Settings preview.

- **D48. Workplace policies, templates, and cleanup.**
  - *Policies (`F-83`):* `HKLM\SOFTWARE\Policies\Plinth` over `HKCU`, pure
    `Policy` overlay without writing user config, ADMX/ADML + completeness
    test, `"Set by your organization"` states, `Command` enforcement.
  - *Layout templates (`F-84`):* `.plinth-layout.toml` pack with known-folder
    tokens, `Locked`/`Flexible`/`Unlocked` modes, UNC cached fallback, and
    `apply-layout`/`export-layout` verbs.
  - *Shared-device cleanup (`F-85`):* logon/age/`clean-desktop` triggers,
    space/archive/policy-gated Recycle Bin routing (never permanent delete),
    pre-run snapshot, dry-run preview, single undo, per-file log.

- **D49. OneDrive Shared status icon deferred.** No documented Win32 Shell or
  Cloud Files API exposes sharing status to unpackaged callers; revisit when
  Windows/OneDrive exposes one.

- **D50. Settings import/export and reset.** `.plinth-settings.toml` pack
  (256 KiB cap) covers global look, grid, typography, animations, hotkeys,
  defaults, and `recent_colors`, excluding `last_update_check` and
  `skipped_version`. UI Import/Reset stages into Settings preview, writes a
  `.bak` on Apply, confirms `start_with_windows`/`take_over_desktop` changes
  (verbs keep them unchanged), and keeps the draft on Apply failure. Ordinary
  saves never commit previews.

- **D51. File and folder thumbnails.** Uses `IShellItemImageFactory::GetImage`
  across lenses, normal spaces, and the desktop layer in icon views >=32 px
  and `Tiles` (smaller/row views keep icons). Per-space `SpaceView.thumbnails`
  (`Automatic`/`Show`/`Hide`) follows Explorer's icon-only setting. Thumbnails
  stay untinted, preserve aspect ratio with a 1 px opaque frame, load via a
  two-phase async pipeline (`plinth-icons` cached + `plinth-thumbs` STA
  worker) capped at 64 MiB soft budget, and pass `SIIGBF_INCACHEONLY` for
  `OnlineOnly` cloud placeholders.

- **D52. Per-space zoom and view crossing.** Keyboard zoom targets the active
  surface; `Ctrl+Scroll` prefers the focused space, else hovered, else desktop
  layer. Per-space size lives on `SpaceView.icon_size` (16–256 px, never
  detaches `SpaceLook`). With `zoom_switches_views` (default on), zooming past
  16 px crosses into `SmallIcons`..`Content` and back; `Ctrl+0` resets.
  Zooming pins outer size (`keep_size_on_zoom`) and shows a space-anchored
  zoom bar with the elided title.

- **D53. Selection item menu and merged Properties.** Right-clicking a
  selected or ticked item opens Explorer's menu for the whole set (right-clicked
  item first; falls back to single item if shell cannot merge). `Alt+Enter`
  opens Explorer's merged Properties dialog for the set.

- **D54. Auto desktop cleanup.** Available anytime via **Organize desktop…**;
  on first run offers once (No default) if >10 eligible loose files exist.
  Routes images → Pictures, documents → `Documents\Plinth Bin`, audio → Music,
  video → Videos; leaves folders, shortcuts, installers, archives, and unknown
  files loose. Review window shows a live scaled desktop preview with Shelf,
  Sidebar, Grid, and Spotlight layouts and optional lens toggles (reusing
  existing lenses). Apply takes a snapshot, skips conflicts, never
  deletes/overwrites, and records one undo. Never enables rules (D41).

- **D55. Standardized theming engine and OS-era presets.** Orthogonal
  `#[serde(default)]` chrome primitives (`theme/chrome.rs`) plus per-space
  `title_height` and optional `Typography` let Direct2D render distinct eras
  simultaneously without theme-name branches. Compiled-in `BUILTIN_THEMES`
  (Windows 11/10/8/Vista/XP/95-98 plus modern presets) list ahead of user
  `.plinth-theme.toml` files and resolve by name in `--verb apply-theme`.

- **D56. First launch and appearance.** Only a missing profile after legacy
  migration is a first launch. Welcome starts with unchecked Start with
  Windows and update opt-ins and an optional starter layout (no file moves or
  icon downloads). `Config::fresh_install` holds fresh defaults so upgraded
  configs and shared themes stay stable.

- **D57. Desktop lock.** Saved with the layout (`Win+Alt+L` or tray; no undo,
  excluded from backups and Cancel). Refuses user arrangement, edits, and
  drops before touching files (allowing background refreshes and display
  reflows), shows the lock glyph briefly on toggle or blocked attempt, and
  greys blocked menu entries. Distinct from per-space Lock position (`F-05`).

- **D58. Collections.** **New collection…** opens a three-pane review window
  grouped by theme (`COLLECTIONS`), showing only installed apps (Start menu
  plus Steam, Epic Games Store, and GOG; offline tables only). Creates shortcuts
  only in one undo, sized to its shortcuts (except Spotlight), using each
  theme's default view (games in List, others in icons).

- **D59. Shorter space menu.** Top level focuses on the clicked space (Undo/Redo,
  Fold/Rename/Filter/Fit, lens actions + New shortcut, View/Sort/Group/Appearance/
  Tabs/Position/Privacy, Space settings/Delete, and `Plinth ▸`). Icon size
  moves to `View`. `Keep visible in Quick-hide` replaces "Never hide" in UI.
  Desktop menu leads with Undo/Redo only when available.

- **D60. App suggestions for a new space.** Off by default. When enabled, asks
  once on the first telling title of an empty session-created space (never
  drops, lenses, or locked desktop) without auto-renaming. Uses D54's review
  window without layout tabs; adds shortcuts as one undo.

- **D61. A space sizes itself in every view.** Unsized spaces auto-fit their
  items in every view (capped to work area, shrinking back and moving inside
  as needed). Sized, locked, grouped, lens, and empty non-icon spaces keep
  their size; zooming pins it. View + size change is one undo.

- **D62. User's folders in New collection.** Final `Folders` theme offers
  Downloads, Documents, Pictures, Music, and Videos as lenses (Content for
  docs/downloads/music, Large icons for pictures/videos) at a fixed scrolling
  size, with a note instead of a checklist and async real-file preview that
  never downloads online-only files.

- **D63. Hover opacity.** `Theme::inactive_opacity` (`10..=100%`, default
  `100%` = off) dims an entire unhovered space (backdrop, tint, chrome, items,
  and shadow) and fades it smoothly back to 100 % on `frame_clock` (~150 ms in,
  ~250 ms out; instant when Windows animations are off). Composition spaces use
  `ContainerVisual::SetOpacity` + `ShadowWindow` alpha; accent/hosted spaces
  fade through D2D layer opacity + `ShadowWindow` alpha. Stays at 100 % while
  hovered, focused/selected, highlighted in Settings, dragging/dropping,
  renaming, filtering, or holding a menu.

- **D64. Title bar visibility and alignment.** `Theme::title_bar_visibility`
  (`Always`, `OnHover`, `Hidden`, default `Always`) joins `title_alignment`
  (`Left`, `Center`, `Right`) and `SpaceLook::title_height` on `Theme` /
  `SpaceLook`. Both `OnHover` and `Hidden` automatically reveal the title bar
  whenever needed (folded, grouped in tabs, renaming title, open inline filter
  bar, or lock flash). `OnHover` reserves `title_height` so items never shift
  vertically when the pointer enters or leaves, filling the idle strip cleanly
  with body backdrop/tint and fading the title bar in on hover/focus. `Hidden`
  collapses `title_height` to 0 px when unfolded and ungrouped, allowing space
  drags from the top interior margin (outside items/resize edges), `Alt`+drag
  on empty space, or the Overview map.

- **D65. Include/exclude filters for normal spaces.** Normal spaces carry a
  non-destructive `ItemFilter { include, exclude }` (`*`/`?` wildcards, capped
  with `clamp_patterns` and matched with `wildcard::matches`, zero UI-thread
  IO) edited via `Command::SetSpaceFilter` and a Filter card on the space's
  Items page. Patterns match case-insensitively against either the item's
  displayed label or its filename (files and folders alike), hiding unmatched
  items through `FilterProjection` (composing with `Grouping`, `ViewLayout`,
  and inline `Ctrl+F`) without touching managed-store `.lnk` files. Shows
  `"No items match the filter"` when empty and the magnifier title glyph when
  `Show only` is set; the Settings Items preview continues listing all stored
  items.

- **D66. Cross-space keyboard navigation.** Keeps Plinth's zero-idle-hook
  guarantee: an optional global hotkey (**Focus desktop spaces**) focuses the
  desktop and active/first space from anywhere to arm the keyboard watch.
  While any surface is current, `F6` / `Shift+F6` cycles visible active-page
  spaces in reading order and the taken-over desktop layer (never stealing
  Windows' plain desktop `Tab`), `Ctrl+Tab` / `Ctrl+Shift+Tab` switches tabs
  in a grouped or paginated space (or cycles spaces when ungrouped), and
  `Ctrl+Shift+Arrows` jumps spatially to the nearest space in that direction
  (avoiding `AltGr` = `Ctrl+RightAlt`). Focused spaces draw a subtle keyboard
  focus outline; `Enter` unfolds a folded focused space; first `Esc` clears
  item selection and second `Esc` releases space focus.

- **D67. Desktop overview map.** A native topmost Direct2D floating overlay
  opened from the tray (**Desktop overview…**), `Plinth ▸` submenu, or a
  global hotkey (**Desktop overview**). Displays connected monitors in true
  virtual-desktop layout (plus a Parked strip for disconnected-monitor spaces),
  per-monitor page pills when multi-page is active, and scaled miniature spaces
  with titles and fold/lock/lens/tab-group badges. Clicking a space switches
  its monitor to its page (if needed), focuses/reveals it, and dismisses the
  map; clicking a page pill switches pages live; dragging an unlocked miniature
  space repositions it (including across monitors) in one Undo; `Arrows`/`Tab`
  + `Enter` navigate by keyboard; `Esc` or clicking outside dismisses.

## 3. Guiding principles

- **Keep the domain pure.** All model mutations go through `Command` in
  `plinth-core`; platform code never mutates the model directly.
- **Keep rendering and UI data-driven.** The app emits `SpaceScene`,
  `SpaceStyle`, `MenuEntry`, and `SettingsForm`; the platform renders them.
- **Make destructive operations recoverable.** File moves and layout changes
  pair with undo and snapshot/restore.
- **Degrade gracefully.** Failed takeover or blur falls back to plain tinted
  top-level windows rather than crashing.
- **Verify before release.** Remaining on-screen checks collect in
  `TASKS.md` section V without blocking ongoing work.
- **Readable, maintainable, extensible first.** Plug new features into
  existing extension points; split files past ~800 non-test lines as part of
  the change (see `TASKS.md`'s file-splitting recipe).

## 4. Where we are

**Current release:** `v0.5.1` (2026-12-27; pre-release `v0.6.0-rc.1`,
2027-01-01; see [CHANGELOG.md](../CHANGELOG.md) and section 6).

**Completed milestones:** `M0` (foundations), `M1` (renderer & Win11 look),
`M2` (desktop items, takeover, stored-file watch), `M4` (lenses), and `M10`
(workplace; on-screen checks pending in `TASKS.md` section V).

**Active tracks:** `M3` (Send-to deferred behind `R16`/`R11`), `M5` (corner
blur beyond 8 px; hover opacity, title bar visibility, GPU flames/heat haze,
Smoke, and item glide built with checks pending), `M6` (overview map built with
check pending; virtual desktops deferred per D40), `M7` (accessibility, perf,
verb expansion; normal-space filters and cross-space keyboard nav built with
checks pending), `M8` (signing, Win11 menu, docs, winget, clean-VM & ARM64
checks), and `M9` (translation, IME).

**Next priorities:**
1. On-screen verification in `TASKS.md` section V and clean-VM checks (`O12`,
   `R12`), plus picker/idle measurements (`B49`, `O11`).
2. Code signing (`R10`) once SignPath approves the project.
3. Open engineering and feature tasks in `TASKS.md` (sections `C`, `T`, `P`,
   `D`, `O`).

### Reliability and extensibility across milestones

Most costly bugs happen when one action interrupts another (a save capturing a
preview, a refresh leaving stale search results, or a partial failure losing
recovery state). Prioritize in this order:

1. **Protect the last recoverable state.** Preserve the original file before
   any downgrade save; account for every completed file op on a failed space
   delete (D3, D11).
2. **Make Settings predictable across entry points.** Keep previews isolated
   from unrelated saves, share one success boundary across Apply/OK/import,
   and leave prior settings recoverable on write/hotkey failure (D47, D50).
3. **Keep derived state current.** Ensure views, hit tests, and keyboard
   actions agree after same-length list changes, release input when hiding a
   space, and never repeat one-shot launch actions on installer recovery (D6,
   D33, D35, D45, D46).
4. **Target real test boundaries without mocking Win32.** Test pure decisions
   through `Command`, table-driven settings, and `app/effect.rs`, using small
   substitutes for writers, hotkey registrars, and file ops to inform `R20`
   (splitting pure UI/math below Win32). Pair with `R19` (safe space-window
   handle) and `O10` (short observable Windows regression checks).

## 5. Milestones

### M0 - Foundations and guardrails  **[done]**

Goal: CI gates, honest events, work-area bounds, error boundaries, and
debounced autosave.

### M1 - Direct2D renderer and Windows 11 look  **[done]**

Goal: native Direct2D rendering, accent blur with DWM corners, and per-monitor
DPI (mixed-DPI on-screen check in `TASKS.md` section V).

### M2 - Desktop items and takeover  **[done]**

Goal: Plinth owns the desktop icon layer, items act like Explorer items, and
stored files refresh live (`F-01`..`F-06`, `F-36`..`F-43`, `F-50`, `F-105`,
sleep/wake z-order resilience). On-screen checks collect in `TASKS.md`
section V.

Exit criteria: Explorer icons hidden while running; moves/deletes undoable;
exit or crash restores Explorer; Show Desktop leaves spaces visible.

### M3 - Control center: tray, context menus, settings  **[partial]**

Goal: every runtime setting is editable in the UI.

Done/built: tray (`F-16`), space/item/desktop menus (`F-14`, `F-52`, `D59`),
Settings window (`F-17`, `F-18`, `F-46`, `F-68`, `D26`), dark chrome (`F-30`),
color picker (`F-51`), zoom pop-up (`F-57`), shortcuts/paste/add-files
(`F-53`..`F-55`), theme files & OS-era presets (`F-58`, `D55`), draw-a-space
lasso (`F-69`, `D27`), settings backup/reset (`F-99`, `D50`), per-space zoom
(`F-101`, `D52`), single-click (`F-81`, `D44`), welcome (`F-104`, `D56`), and
desktop lock (`F-106`, `D57`).

Remaining:
1. Explorer "Send to" / "Add to a Plinth space" (`F-56`), deferred behind verb
   review (`R16`) and Windows 11 menu packaging (`R11`).

Exit criteria: every runtime setting is editable in UI; tray toggles spaces
and opens Settings.

### M4 - Lenses (folder views)  **[done]**

Goal: live folder mirrors with Explorer views, sort rules, status bar,
browsing, grouping, Details columns, filters, smart lenses, OneDrive status,
and folder-move tracking (`F-07`..`F-09`, `F-63`..`F-65`, `F-67`, `F-72`,
`F-73`, `F-75`, `F-76`).

### M5 - Visibility and flow

Goal: instant hide, reveal, peek, and animations.

Built: folding & compact bars (`F-04`, `F-78`), Quick-hide & idle auto-hide
(`F-10`, `F-11`, `F-77`), Peek (`F-13`), Startup/Delete/Fold animations
(`F-33` partial), space icons (`F-62`), Privacy & capture exclusion (`F-70`,
`F-98`), Mica/Acrylic/Blur & icon/wallpaper tint (`F-79`, `F-80`, `F-91`),
what's new dots (`F-88`), step aside while presenting (`F-89`), theme pairs
(`F-90`), Undo history menu (`F-92`), shake to tidy (`F-96`), and thumbnails
(`F-100`).

Remaining:
1. Title bar style (`F-28`: `Always`/`OnHover`/`Hidden`, `Left`/`Center`/`Right`
   alignment, height/style/colors) is built (D64; on-screen check pending).
2. Remaining animation & visibility work: Hover opacity (`F-32`), GPU flames &
   heat haze (Win11), Smoke (debug-only), and item glide (`F-95`) are built
   (on-screen checks pending).
3. Blurred spaces beyond DWM's 8 px corners (evaluating `T1` composition and
   `T22` own-blur spikes).

Exit criteria: hide-all and peek are instant and reversible; fold policy is
configurable per space.

### M6 - Multi-monitor, snapshots, pages

Goal: layouts survive hardware changes and can be saved and switched.

Built: multi-monitor & topology resilience (`F-19`, `D38`), snapshots & full
backups (`F-20`, `D39`), named pages & switcher (`F-12`, `D40`), snapping &
measuring guides (`F-35`, `F-66`, `D21`), multi-space selection (`F-74`,
`D42`), and tabs/tab groups/filter tabs (`F-49`, `F-102`, `D45`).

Remaining:
1. Desktop overview map (`F-47`) is built (D67; check pending).
2. Spaces per Windows Virtual Desktop (`F-94`): deferred per D40 (`IVirtualDesktopManager`
   ignores `WS_EX_TOOLWINDOW` and any taskbar-hidden window).

Exit criteria: layouts survive monitor changes, pages switch instantly, and
snapshots restore layouts and store manifests.

### M7 - Rules, keyboard, accessibility, performance

Goal: automated organization, full keyboard/accessibility support, and low
overhead.

Built: auto-consolidate rules & manual review (`F-21`, `D41`), scripting verbs
(`F-59`, `D46`), inline filter bar (`F-71`, `D33`), Find anything (`F-87`),
auto desktop cleanup (`F-103`, `D54`), collections + Steam/Epic/GOG + Folders
(`F-107`, `D58`, `D62`), and app suggestions (`F-108`, `D60`).

Remaining:
1. Include/exclude filters for normal spaces (`F-22`) is built (D65; check pending).
2. Keyboard navigation between spaces and onto the desktop layer (`F-23`) is built (D66; check pending).
3. Accessibility: keyboard focus (Settings header & Shortcuts preview built, check pending), screen-reader providers
   (`R22`), and high-contrast/text-size support (`R23`).
4. Performance measurements and follow-ups (`B49`, `O11`).
5. Out-of-process verb review before adding new callers (`R16`).

Exit criteria: new icons file themselves by rule, and core workflows work
without a mouse.

### M8 - Release engineering

Goal: signed installer, clean install/update/uninstall, and winget delivery.

Done/built: `cargo-packager` per-user NSIS installers, embedded `.ico` &
version info, `RELEASING.md` & reproducible release workflow for x64 and ARM64
(`F-82`; ARM64 device/VM check pending), signed multi-architecture auto-update
+ pre-release channel (`F-45`, `F-97`), and portable mode (`F-93`).

Remaining:
1. Code signing via SignPath Foundation (`R10`).
2. Windows 11 top-level `IExplorerCommand` context menu (`R11`; needs `R10`).
3. Clean-VM dry run (`R12`) and user/troubleshooting guide.
4. winget manifest automation (`R13`) after signed stable release.

Exit criteria: signed installer installs, updates, and uninstalls cleanly on
fresh Windows 10 and 11 machines.

### M9 - Translation

Goal: Plinth follows the Windows display language with contributor-friendly
catalogs (`F-60`, `D20`).

Remaining:
1. Finish design (`R18`: platform/core strings, locale, fallbacks, sizing).
2. Extract strings with missing-key test and platform-supplied text.
3. Follow `GetUserPreferredUILanguages` with a Language override setting.
4. Adapt layout for longer labels and verify via pseudo-locale (`qps-ploc`).
5. Plurals, named placeholders, first contributor languages, and NSIS pages.
6. Later: RTL layout, locale-aware sort, and IME text entry (`R21`).

Exit criteria: every Plinth string displays translated without clipping at
100 % and 150 %; pseudo-locale shows no English.

### M10 - Workplace  **[built; checks pending]**

Goal: offline managed desktop deployment, policy locking, and shared-device
cleanup (`D48`, `D6`).

Built: registry workplace policies (`HKLM` over `HKCU`), live reload, `Command`
lock enforcement, Settings `"Set by your organization"` greying, and ADMX/ADML
templates (`F-83`; Group Policy / registry UI check pending); `.plinth-layout.toml`
layout templates with known-folder tokens, `Locked`/`Flexible`/`Unlocked` modes,
UNC read-only cached fallback, and `apply-layout` / `export-layout` verbs
(`F-84`; check pending); shared-device desktop cleanup with logon, age-threshold,
and `clean-desktop` verb triggers, archive/space/policy-gated Recycle Bin
routing, dry-run reports, pre-run snapshot, single undo, and per-file logging
(`F-85`; check pending); machine-wide x64 WiX MSI packaging with all-users
startup, automatic read-only/Program Files self-update disable, and
[`docs/DEPLOYMENT.md`](DEPLOYMENT.md) (`F-86`; clean-VM check pending).

Exit criteria: silent machine-wide install applies a shared template, enforces
policy locks, and cleans shared desktops with report and undo.

## 6. Release mapping

| Release | Theme | Highlights |
|---------|-------|------------|
| `v0.2` (`v0.2.0`–`v0.2.4`) | Take the desktop | `M0`, `M1`, most of `M2`/`M3` (takeover opt-in), update checking (`F-45`), shortcuts/add-files/right-drag, animations, debug window (`F-61`). |
| `v0.3` (`v0.3.0`–`v0.3.2`) | Lenses | `M4` lenses, undo (`D11`), drawn shadows (`D15`), theme files (`F-58`), space icons (`D16`), Settings polish (`D26`), signed update feed (`D6`), Win+D/Peek fixes. |
| `v0.4` (`v0.4.0`–`v0.4.2`) | Flow & themes | Tabs & filter tabs, guides, thumbnails, per-space zoom, Peek, `Ctrl+F` filter, OneDrive status, smart lenses, Magic lamp/Black hole, Quick-hide, Fold modes, Mica/Acrylic, Privacy/capture exclusion, verbs, backup/reset, shortcuts-first spaces, pre-release feed, Plinth rename, takeover default, `D55` OS-era/modern themes. |
| `v0.5` (`v0.5.0`–`v0.5.1`) | Rooms | Multi-monitor (`F-19`), snapshots (`F-20`), live store watch (`F-105`), desktop lock (`F-106`), double-click Quick-hide (`F-10`), presenting auto-hide (`F-89`), Settings search/resize, welcome (`F-104`), new-item dots (`F-88`), auto rules (`F-21`), Undo menu (`F-92`), Organize desktop (`F-103`), New collection (`F-107`), app suggestions (`F-108`), icon/wallpaper tint (`F-80`, `F-91`), shorter menu (`D59`), auto-size in every view (`D61`). |
| `v0.6` (`v0.6.0-rc.1`) | Workplace & reach | `M10` workplace (registry policies + ADMX/ADML `F-83`, layout templates `F-84`, shared-device cleanup `F-85`, machine-wide x64 WiX MSI `F-86`), Windows on ARM64 (`F-82`), Desktop overview map (`F-47`), cross-space keyboard nav (`F-23`), normal-space filters (`F-22`), multi-page layouts (`F-12`), right-drag lasso (`F-69`), Find anything (`F-87`), clickable lens breadcrumbs, multi-space drag (`F-74`), theme pairs (`F-90`) & colour schemes, single-click (`F-81`), portable mode (`F-93`), title bar visibility (`F-28`), hover opacity (`F-32`), item glide (`F-95`), GPU Burn flames/heat haze, custom `.plinth-effect.toml` packs, Epic/GOG collections (`F-107`). |
| `v1.0` | Release readiness | `M8` (signed installer, Win11 menu if needed, winget, clean-VM & ARM64 checks, docs). |
| Unassigned | Extensions | `M9` (Translation; extraction can land anytime). |

## 7. Feature index

Single parity and status index. "Check pending" means implemented and
unit-tested/smoke-tested, awaiting on-screen confirmation in `TASKS.md`
section V.

| Id | Feature | Milestone | Status |
|----|---------|-----------|--------|
| F-01 | Spaces / icon groups | M2 | Done (takeover default on, D8; check pending) |
| F-02 | Create / rename / delete space | M2 | Done (undo check pending) |
| F-03 | Resize space | M2, M4 | Done (per-view fit D22, auto-size D61) |
| F-04 | Fold spaces | M2, M5 | Built (D36; check pending) |
| F-05 | Lock space | M2 | Done |
| F-06 | Drag icons in / out / between spaces | M2 | Done (layer check pending) |
| F-07 | Lenses (folder portals) | M4 | Done (check pending) |
| F-08 | Lens sort rules | M4 | Done (check pending) |
| F-09 | Lens show-as / icon size | M4 | Done (check pending) |
| F-10 | Hide all on desktop double-click | M5 | Built (D35, D27; check pending) |
| F-11 | Auto-hide after idle | M5 | Built (D35; check pending) |
| F-12 | Multi-page desktop layouts | M6 | Built (D40; check pending) |
| F-13 | Quick peek overlay | M5 | Built (D32; check pending) |
| F-14 | Right-click context menu | M2, M3 | Built (D53, D59; checks pending) |
| F-15 | Snap to grid / auto-arrange | Core | Done |
| F-16 | System tray | M3 | Done (pause-takeover & Arrange built; check pending) |
| F-17 | Settings window | M3, M4 | Done (check pending) |
| F-18 | Hotkeys | M3 | Done (check pending) |
| F-19 | Multi-monitor & topology resilience | M1, M6 | Built (D38; check pending) |
| F-20 | Layout snapshots / backup / restore | M6 | Built (D39; check pending) |
| F-21 | Auto-consolidate desktop rules | M7 | Built (D41; check pending) |
| F-22 | Exclude rules / filters | M7 | Built (D65; check pending) |
| F-23 | Keyboard navigation | M7 | Built (D66; check pending) |
| F-24 | Appearance: color, blur, OS-era chrome | M1, M3 | Done (D15, D55; checks pending) |
| F-25 | Icon size | M3 | Done (D9, D52; check pending) |
| F-26 | Grid density | M3 | Done |
| F-27 | Label style | M3 | Done |
| F-28 | Title bar style | M5 | Built (D64; check pending) |
| F-29 | Windows accent color | M3 | Done (check pending) |
| F-30 | Settings and menu theme override | M3 | Done (check pending) |
| F-31 | Sort items in normal spaces | M3, M4 | Done (check pending) |
| F-32 | Hover opacity | M5 | Built (D63; check pending) |
| F-33 | Animations | M5 | Built (D12, D13; checks pending) |
| F-34 | Start with Windows | M3, M8 | Done (check pending) |
| F-35 | Snap to other spaces | M6 | Built (D21; check pending) |
| F-36 | Explorer-parity drag & right-drag | M2 | Done (D9; check pending) |
| F-37 | Drag image | M2 | Done (check pending) |
| F-38 | Clipboard cut / copy / paste | M2 | Done (check pending) |
| F-39 | Delete to Recycle Bin | M2 | Done (check pending) |
| F-40 | Explorer icon size and view mode | M2, M4 | Done (Win10 check pending) |
| F-41 | Independent item check boxes | M2 | Done (check pending) |
| F-42 | Rubber-band, Ctrl+A, multi-item drag | M2 | Done (check pending) |
| F-43 | Info tips, NTFS colors, Explorer spacing | M2 | Done (check pending) |
| F-44 | Title bar style (duplicate) | - | Merged into F-28 |
| F-45 | Auto-update from GitHub Releases | M8 | Done (D6; clean-VM update check pending) |
| F-46 | Per-space looks in Settings | M3 | Done (check pending) |
| F-47 | Desktop overview map | M6 | Built (D67; check pending) |
| F-48 | Item display presets | M3, M6 | Built (D47; check pending) |
| F-49 | Tabs in spaces & tab groups | M6 | Built (D45; checks pending) |
| F-50 | Non-file shell drags as shortcuts | M2 | Done (L1/L2 checks pending) |
| F-51 | Modern color picker | M3 | Done (check pending) |
| F-52 | Desktop background context menu verbs | M3 | Done (check pending) |
| F-53 | New shortcut (apps / custom) | M3 | Done |
| F-54 | Paste shortcut | M3 | Done (check pending) |
| F-55 | Add files… (lenses) | M3 | Done (check pending) |
| F-56 | Explorer Send to / Add to space | M3, M8 | Deferred (needs R16, R11) |
| F-57 | Zoom pop-up | M3 | Built (D52; check pending) |
| F-58 | Theme files & built-in presets | M3 | Done (D55; checks pending) |
| F-59 | Scripting verbs (`--verb`) | M7 | Built (D46; checks pending) |
| F-60 | Translation | M9 | Open (D20; design in R18) |
| F-61 | Debug window (`--debug`) | Tooling | Built (D14; checks pending) |
| F-62 | Space icons | M5 | Built (D16; checks pending) |
| F-63 | Details columns & Date created | M4 | Done (check pending) |
| F-64 | Browse subfolders in a lens | M4 | Done (check pending) |
| F-65 | Group by (every space) | M4 | Done (check pending) |
| F-66 | Live measuring guides | M6 | Built (D21; check pending) |
| F-67 | Lens follows renamed/moved folder | M4 | Done (D19; check pending) |
| F-68 | Settings window polish | M3 | Built (D26; checks pending) |
| F-69 | Draw a space/lens lasso | M3 | Built (D27; checks pending) |
| F-70 | Privacy mode | M5 | Built (D34; check pending) |
| F-71 | Inline search/filter bar | M7 | Built (D33; check pending) |
| F-72 | Smart lenses (limit / modified window) | M4 | Built (D30; check pending) |
| F-73 | OneDrive Status column | M4 | Built (check pending; Shared icon deferred, D49) |
| F-74 | Multi-space selection & move | M6 | Built (D42; check pending) |
| F-75 | Clickable lens breadcrumbs | M4 | Built (D43; check pending) |
| F-76 | Show sync status toggle (per lens) | M4 | Built (check pending) |
| F-77 | Quick-hide exceptions | M5 | Built (D35; check pending) |
| F-78 | Fold open modes | M5 | Built (D36; check pending) |
| F-79 | Mica-style backdrop | M5 | Built (D37; check pending) |
| F-80 | Icon tint | M5 | Built (D37; check pending) |
| F-81 | Single-click to open | M3 | Built (D44; check pending) |
| F-82 | Windows on ARM builds | M8 | Built (D6; ARM64 device/VM check pending) |
| F-83 | Workplace registry policies & ADMX | M10 | Built (D48; Group Policy / registry UI check pending) |
| F-84 | Layout templates | M10 | Built (D48; template deployment & mode check pending) |
| F-85 | Shared-device cleanup | M10 | Built (D48; check pending) |
| F-86 | Managed install (MSI + guide) | M10, M8 | Built (D6; clean-VM MSI check pending) |
| F-87 | Find anything global search | M7 | Built (check pending) |
| F-88 | What's new in a lens | M5 | Built (check pending) |
| F-89 | Step aside while presenting | M5 | Built (check pending) |
| F-90 | Light and dark theme-file pairs | M5 | Built (check pending) |
| F-91 | Tint from the wallpaper | M5 | Built (D37; check pending) |
| F-92 | Undo history menu | M5 | Built (D11; check pending) |
| F-93 | Portable mode (`plinth.portable`) | M8 | Built (check pending) |
| F-94 | Spaces per Windows Virtual Desktop | M6 | Deferred (D40; `IVirtualDesktopManager` skips tool windows) |
| F-95 | Items glide on sort / arrange / refresh | M5 | Built (check pending) |
| F-96 | Shake to tidy | M5 | Built (check pending) |
| F-97 | Pre-release update channel | M8 | Built (D6; check pending) |
| F-98 | Hide from screen capture | M5 | Built (D34; check pending) |
| F-99 | Settings import/export & reset | M3, M6 | Built (D50; checks pending) |
| F-100 | File and folder thumbnails | M5 | Built (D51; check pending) |
| F-101 | Per-space zoom & view crossing | M3 | Built (D52; check pending) |
| F-102 | Filter tabs | M6 | Built (D45; check pending) |
| F-103 | Auto desktop cleanup | M7 | Built (D54; checks pending) |
| F-104 | Welcome and starter layout | M3 | Built (D56; check pending) |
| F-105 | Refresh stored items on external change | M2 | Built (D3; check pending) |
| F-106 | Desktop lock | M3 | Built (D57; checks pending) |
| F-107 | Collections (apps, Steam/Epic/GOG, Folders) | M7 | Built (D58, D62; checks pending) |
| F-108 | App suggestions for new spaces | M7 | Built (D60; check pending) |

## 8. Open questions

All previously raised questions (`M2` takeover/blur/undo, `M4` folder moves,
`M9` translation format) are resolved in section 2 (`D8`, `D11`, `D19`, `D20`).

### Ideas waiting for a decision

Deferred ideas not ready to build. Approved ideas move to an `F-xx` row (and
`Dx` decision if needed) and `TASKS.md`.

- **Y4. Shell-folder lenses.** *Deferred (2026-12-07).* Lenses on Recycle Bin,
  This PC (with free-space bars), and Quick access via `IShellFolder` on the
  watch worker; needs per-source D3 rules. Large; seniors only.
- **Y8. Colour labels.** *Deferred (2026-12-07).* Coloured dot tag per item
  (lenses keyed by path, capped): `Item` field, `Command`, scene field, and
  menu entry. Medium.
- **Y14. Peek into a folded space.** *Deferred (2026-12-07).* Hover pop-up
  showing a folded space's items without unfolding or shifting neighbours;
  deferred in favour of D36's unfold-on-hover. Medium.

## 9. Risks

- **Takeover fragility.** Hiding Explorer's icon layer is undocumented and
  varies across Windows builds; mitigated by the watchdog and restore path.
- **Data loss on relocation.** Mitigated by managed-store moves, undo,
  no-overwrite, and pre-operation snapshots.
- **Uninstall deleting user data.** Mitigated by installing into
  `%LocalAppData%\Plinth.App` separate from `%LocalAppData%\Plinth` (D6) plus
  a path-safety test.
- **Composition complexity.** DirectComposition + per-monitor DPI + animation
  is the largest technical investment.
- **Undocumented blur API.** `SetWindowCompositionAttribute` is isolated in
  `win32/dwm.rs`; failure degrades to flat tint.
- **Undocumented drag sources.** Start/taskbar drag formats vary by build;
  mitigated by effect-based drop decisions and "New shortcut ▸ From installed
  apps…" (`F-53`).
- **Scope.** Milestone gates keep each release shippable.
