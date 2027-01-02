# Changelog

Notable changes to Plinth, newest first. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/) as described in
[`RELEASING.md`](RELEASING.md).

## [Unreleased]

### Added

- Offline or unreachable normal-space items (on a disconnected drive or network share) now dim to ~50% opacity with a crisp lower-right offline badge across all views and note `"Location not available (offline)"` in hover info tips, recovering automatically and reloading their shell icon once reachable again.

### Fixed

- Spaces marked **Exclude from screen capture** now also exclude their Plinth-owned companion pop-ups from captures: internal drag ghost, hover info tips, per-space zoom pop-up, and measuring guides while moving or resizing (OS-owned shell OLE drag-out images and native `#32768` menus remain OS-owned).
- Previewing **Keep sorted** or another sort rule in Settings no longer overwrites a normal space's saved item order on Cancel or during an unrelated save; Cancel restores the original order and positions (including after toggling **Keep sorted** on and back off), while committed reorders outside Settings survive Cancel.
- Post-drag, post-lens-drop, clipboard-cut, shell-menu, and debug missing-item checks now verify files on the background worker instead of calling `Path::exists` / `file_is_gone` on the UI thread, preventing stalls when a network share drops.
- Measuring guides now wait 80 ms before appearing on a drag or resize so quickly double-clicking a title bar to fold never flashes them.

## [0.6.0-rc.1] - 2027-01-01

### Known issues

- The builds are not code-signed yet (SignPath Foundation application pending),
  so Windows SmartScreen warns before the first run.
- Pre-release tags omit the machine-wide x64 WiX MSI (WiX requires strictly
  numeric versions); the MSI ships on stable `v0.6.0`.

### Added

- **Interactive Desktop overview map (`F-47`):** open a native topmost Direct2D overview of all connected monitors (in true virtual-desktop layout, plus a **Parked** tray for disconnected-monitor spaces) from the tray menu (**Desktop overview…**), the space `Plinth` submenu, or a configurable **Desktop overview** global hotkey under **Settings → Plinth → Hotkeys**. Click per-monitor page pills to switch desktop pages live, click (or navigate with `Arrows`/`Tab` + `Enter`) any miniature space to reveal, unfold, and focus it, or drag an unlocked miniature space within or across monitors in a single **Undo** (respecting desktop, space, and template locks); press `Esc` or click outside to close.
- **Cross-space keyboard navigation and Focus hotkey (`F-23`):** navigate entirely across spaces without a mouse using `F6` / `Shift+F6` (cycling visible active-page spaces in reading order plus the taken-over desktop layer without stealing plain desktop `Tab`), `Ctrl+Tab` / `Ctrl+Shift+Tab` (switching tabs in grouped or paginated spaces, or cycling spaces when ungrouped), `Ctrl+Shift+Arrows` (spatial jumps across monitors), `Enter` to unfold a folded focused space, two-step `Esc` (first clears selected items while keeping space focus, second releases focus), a subtle keyboard focus outline, and an optional **Focus desktop spaces** global hotkey under **Settings → Plinth → Hotkeys**.
- **Normal-space include/exclude filters (`F-22`):** added a non-destructive **Filter** card (**Show only** and **Hide** semicolon-separated `*`/`?` wildcard patterns matching displayed label or filename case-insensitively) on every normal space's **Settings → Items** page. Unmatched items stay safely in the space and in the Items preview while being hidden from display, hit-testing, selection, and Delete; filters compose cleanly with inline `Ctrl+F`, show `"No items match the filter"` when all stored items are hidden, and display a magnifier title icon when **Show only** is active.
- **Title bar visibility and right alignment (`F-28`):** added **Title bar visibility** (**Always**, **On hover**, **Hidden**) and **Right** title alignment under **Settings → Theme & colors → Title bar** (globally, per space, and in `.plinth-theme.toml` themes). **On hover** reserves the title bar's height so items never shift and smoothly fades the bar in on hover, focus, drag, rename, filter, fold, tab group, or lock flash; **Hidden** collapses unfolded, ungrouped title bars to 0 px while allowing unlocked spaces to be dragged from their top interior margin or via `Alt`+drag on empty content (and temporarily showing the bar during fold, tab group, rename, filter, or lock flash).
- **Hover opacity (`Inactive opacity`, `F-32`):** configure an **Inactive opacity** (`10%–100%`, default `100%` = off) globally under **Settings → All spaces → Background** or per space (and in `.plinth-theme.toml` themes) to dim unhovered spaces and fade them smoothly back to 100% on hover, focus, drag, rename, filter, or menu (using `ContainerVisual::SetOpacity` on Windows 11 composition spaces and D2D layer opacity on accent spaces, synced with drawn shadows, respecting Windows' **Animation effects** setting).
- **Pause desktop takeover and Arrange menus:** added a session-only **Pause desktop takeover** toggle to the tray menu (restoring Explorer's icons temporarily without changing saved settings, disabled when takeover is off or policy-locked), an **Arrange** submenu in the tray and space `Plinth` menus (**Snap all spaces to grid**, **Auto-arrange all spaces**, **Fold all spaces**, **Unfold all spaces**, each in one Undo), and **Arrange items** inside a normal space's **Sort by** submenu.
- **Item glide animations on sort, Arrange, and lens updates:** items now glide smoothly into their new slots when sorting, running Arrange (including shake to tidy), or receiving live lens updates, while newly appearing items gently scale in and deleted items crumple away. Respects Windows' **Animation effects** setting and automatically stays instant during scrolling, space resizing, view-mode switches, and on the desktop layer.
- **Smoke animation effect (experimental, `--debug` only):** ported the Smoke transition onto `LayeredOverlay` with tinted rising plumes and flying title/item sprites that settle into place without a handoff blink; marked `debug_only` so it is selectable in `--debug` while staying out of Settings unless already chosen.
- **Epic Games Store and GOG discovery in Collections:** **New collection…** and app suggestions now discover installed Epic Games Store titles (via `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item` manifests, skipping incomplete installs, DLC, and Unreal Engine/plugins) and GOG / GOG Galaxy titles (via `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games` and `HKLM\SOFTWARE\GOG.com\Games`, skipping DLC via `dependsOn` and preserving launch parameters, working directories, and icons), alongside Start menu apps and Steam libraries.
- **Managed machine-wide WiX MSI and deployment guide:** stable x64 releases now publish a machine-wide WiX MSI (`plinth_<version>_x64_en-US.msi` + `.sha256`, `packaging/wix/main.wxs`) installing into `C:\Program Files\Plinth` (separate from per-user config and storage) with an optional all-users `HKLM` startup entry (`STARTWITHWINDOWS=1`) and opt-in Public Desktop shortcut (`DESKTOPSHORTCUT=0`). Running from Program Files or any read-only install directory automatically disables in-app self-updates (`InstallKind::ManagedReadOnly`). Administrator setup for Intune, Group Policy/ADMX, layout templates, and shared-device cleanup is documented in [`docs/DEPLOYMENT.md`](docs/DEPLOYMENT.md).
- **Shared-device desktop cleanup (`--verb clean-desktop`):** administrators and shared-workstation deployments can now configure automatic logon/start, age-threshold (`older_than_days`), or scripted `--verb clean-desktop` cleanup (in `plinth.toml` or `.plinth-layout.toml` templates) routing loose desktop files to a clash-numbered archive folder (with known-folder tokens), an existing space or lens, or the Recycle Bin only when workplace policy `AllowCleanupRecycleBin = 1` is active (never permanently deleting). Supports `dry_run` preview reports, mandatory automatic pre-run layout snapshots, single-step **Undo**, and per-file log entries.
- **Workplace layout templates (`.plinth-layout.toml`):** administrators and scripts can now export and deploy portable desktop layouts with known-folder tokens (`{Documents}`, `{Downloads}`, `{OneDrive}`, `%USERPROFILE%`, and standard user folders), optional global theme and consolidation rules, `Locked`/`Flexible`/`Unlocked` space enforcement modes, automatic application on first run, revision change, or every start, read-only UNC share loading with last-good local cache fallback, and `--verb apply-layout <file>` / `--verb export-layout <file>`.
- **Workplace policies and ADMX/ADML templates:** administrators can now manage Plinth via `HKLM\SOFTWARE\Policies\Plinth` (winning over `HKCU`), overlaid at runtime without modifying the user's `plinth.toml` and reloaded live on Group Policy updates (`WM_SETTINGCHANGE` `"Policy"`). Supported policies govern desktop takeover, Start with Windows, update checks/auto-install/pre-release channel, space icon downloads, desktop rules, disabling Settings, locking spaces and layout at the command layer, layout templates (`LayoutTemplatePath` / `LayoutTemplateMode`), and shared-device cleanup options. Locked Settings rows are greyed with `"Set by your organization"`, and Group Policy templates ship in `packaging/policy/Plinth.admx` and `packaging/policy/en-US/Plinth.adml`.
- **Windows on ARM64 builds:** tagged releases now publish native Windows on ARM64 (`aarch64-pc-windows-msvc`) installers (`arm64-setup.exe`) and portable ZIPs alongside x64, with multi-architecture `latest.json` update feeds (`windows-x86_64` and `windows-aarch64`), ARM64 host guards in the NSIS installer, target/feed readouts in Debug Diagnostics, and CI ARM64 cross-build checks.
- **Draw a space with a right-drag lasso:** right-drag on empty desktop space (with takeover on or off) to draw a rectangle and open **New space here**, **New lens here…**, or (when icons were enclosed) **New space with these N items** at that exact spot, fitted to the grid and undoable in one step.
- **Multi-page desktop layouts:** create named pages per monitor (for example Work, Gaming, and Media) in **Settings → Plinth → Pages**, move spaces via **Position → Page** or **Settings → This space → View → Desktop page**, and pin spaces across all pages with **Pin to all pages**. Switch pages from the floating bottom-center switcher bar, the tray **Pages** submenu, configurable next/previous page hotkeys, or optional empty-desktop swipe/tilt gestures, with **Instant**, **Fade**, or **Fly** transitions and full **Undo** / snapshot support. No files move on disk when switching pages.
- **Custom animation effect packs (`.plinth-effect.toml`):** place declarative effect recipe files in the `effects` folder beside `plinth.toml` to select them alongside built-in effects in **Settings → Animations** (and in `--debug`), stored by file name with automatic fallback to **Fade** (or **Roll** for Fold) if a file is removed. Roll-compatible recipes also appear in **Fold**; example files ship in `assets/effects/`.
- **Find anything:** bind a global hotkey in **Settings → Plinth → Hotkeys** to open a search pop-up over any app and filter items across all spaces, inactive tabs, folded spaces, and loaded lenses. Press `Enter` (or click) to open the selected item, or `Shift+Enter` (or `Shift`+click) to reveal, scroll to, and select it.
- **Clickable lens breadcrumbs:** while browsing subfolders inside a lens (`Title › Sub › Sub2`), hover any ancestor segment (or the leading `…` when truncated) for an underline and hand cursor, click to jump straight to that folder, or drop files onto a segment to move or copy them there.
- **Select and move several spaces:** `Ctrl`+click space title bars (or drag a marquee around whole spaces on the taken-over desktop) to select several spaces with an accent outline. Drag them together with snapping, measuring guides, and work-area clamping as one **Undo** step, or right-click to batch **Lock**, **Fold**, or **Delete** them together.
- **Light and dark theme pairs** in **Settings → Theme & colors** (All spaces and per space): choose optional **Light theme** and **Dark theme** entries to switch automatically when Windows changes between light and dark mode.
- **Save colors…** and **Load colors…** in **Settings → Theme & colors** save and load colour schemes (`.plinth-colors.toml`) that change only a space's colours without touching layout, backdrop, or chrome.
- **Single-click to open** (**Settings → Plinth → General → Open items with**): defaults to **Match Explorer**, following Windows' "Single-click to open an item" option, with overrides for **Single-click** and **Double-click**. In single-click mode, hovering selects an item after Windows' hover delay, underlines its label, and shows a hand cursor while preserving dragging, Ctrl/Shift selection, marquee, and rename on both spaces and the desktop layer.
- **Portable mode:** placing a `plinth.portable` marker file beside `plinth.exe` keeps configuration, storage, icons, and packs beside the executable, skips DeskSpace AppData migration, and writes no Run-key or desktop-menu registry entries.
- **Use Win+Space for Peek** in **Settings → Plinth → Hotkeys** (off by default). Turning it on lets `Win+Space` toggle Peek from anywhere, overriding Windows' input language switcher while Plinth is running.
- **Shake to tidy:** shake an unlocked, unfolded space left and right by its title bar while dragging to arrange its items onto the grid as one **Undo** step.
- **Compact** and **Spacious** item presets in **Settings → All spaces → Icons & labels** (and per space). Choosing either applies built-in icon size, spacing, and padding values and greys those sliders; switching to **Custom** seeds them from the active preset.
- **Auto-hide after idle** in **Settings → Plinth → General → Visibility** (off by default). When set above 0 seconds, Plinth automatically Quick-hides spaces (except those marked **Keep visible in Quick-hide**) and loose desktop icons after that long without desktop or space activity.
- Lenses show indexed folder sizes in Details, Tiles, and Content when
  Everything 1.5 is running. Unknown sizes stay blank, including the
  Size line in Content.

### Changed

- **GPU-accelerated Burn flames and heat haze on Windows 11:** on Windows 11 composition spaces, Burn now renders its flames overlay on the GPU onto a click-through DirectComposition surface using Direct2D teardrop tongues, seeded scrolling turbulence noise, a fire-ramp `TableTransfer` shader, additive blending, and a Gaussian bloom pass (preserving smoke → flames → ash draw order), and shimmers the burning space's contents above the flame edge via a `CLSID_D2D1DisplacementMap` heat-haze pass (peaking 20 px above the burning edge and gone past 60 px), while keeping the CPU `LayeredOverlay` fallback on Windows 10 and accent-blur spaces.
- The icon picker now rasterizes glyphs on a background thread using `LVN_ODCACHEHINT` prefetching, keeping opening, searching, and fast scrolling responsive.
- Faster startup and animation response: startup now builds and reflows each space in a single pass, skips desktop item enumeration while desktop takeover is off, creates DirectWrite label-size steps on demand, and delays background Start-menu catalog indexing until initial reveal settles; overlay animations pre-warm blurred wallpaper buffers off the UI thread and reuse offscreen snapshot targets and layered overlay windows.
- List view now sizes its columns to fit the longest item name, shrinking for short names and growing up to Explorer's width cap for long ones.
- Settings now creates each page's controls on demand instead of building all 25 pages upfront, making the Settings window open much faster.
- File sizes, folder sizes, and selection totals now use the units and
  precision Windows chooses for each value.
- Settings space headers and the Shortcuts preview on a space's Items page are now keyboard-accessible: Tab reaches the header icon slot, space title, and preview grid with focus outlines; Enter/Space opens the icon picker, Enter/F2 starts inline rename (with Esc keeping focus on the title), and arrow keys, Delete, and Enter navigate, remove, and add shortcuts in the preview.

### Fixed

- **Taskbar right-clicks no longer open the desktop menu:** prevented the `Win+D` z-order shield from promoting the desktop layer above a non-topmost primary or secondary taskbar (such as after fullscreen apps or shell transitions), dropped desktop-layer presses that land over a taskbar rectangle, and refused to open the desktop background menu inside any taskbar while re-anchoring the layer underneath.
- **Settings scope clicks stay in sync:** reconciled Settings session scope/kind before building forms or handling events, moved focus onto the scopes list before tracking a click so pending inline edits commit prior to list refill, reconciled `WM_LBUTTONUP` if a mid-click refill skipped `LBN_SELCHANGE`, and ensured scope switches always refresh the header, categories rail, and visible page.
- **Responsive lenses and immediate exit when a network share drops:** isolated UNC and mapped-drive folder watches onto a lazy network worker (`plinth-folder-watch-net`) with exponential retry backoff and bounded shutdown (`FolderWatch::stop`), eliminated redundant SMB stats in `Folder::moved`, moved `ShellExecuteExW` (`Ui::open_path`) off the UI thread, made hover info tips (`info_tip::describe_item`) pure with zero disk/network IO, skipped lenses and unrelated spaces in post-drag missing-file pruning, and guarded uncached network drag-image icons.
- Space animations now pace at the full refresh rate of high-refresh displays (120/144/240 Hz) instead of falling back to 16 ms sleeps on sub-4 ms composition waits, and Magic lamp clears only vacated row spans and renders scanlines in fixed-point integer math for smoother high-refresh motion.
- Magic lamp animations no longer flicker at handoff, notch title-bar bottom corners while attached, lose Acrylic/Blur wallpaper blur during travel, or shimmer as narrowed lines shrink, and upload only the changed bounding rectangle each frame.
- Explorer's compressed/encrypted filename color and protected OS file
  options are now read from the correct `SHELLSTATE` bit positions.
- Newly installed, updated, or uninstalled Microsoft Store / MSIX apps now refresh automatically in the installed-apps picker, New collection, and app suggestions without waiting for a second use or restart.
- Spaces and the desktop layer now scale Explorer's 96-DPI desktop icon size by the monitor's DPI under **Match Explorer's display** (and scale desktop-layer icons on high-DPI displays under custom presets too), so icons match Explorer at 125 % and higher and per-space zoom starts from the current size.

## [0.5.1] - 2026-12-27

### Known issues

- The builds are not code-signed yet, so Windows SmartScreen warns before the
  first run.

### Added

- Lenses now highlight newly arrived files with a small dot that fades away once you see them. When a lens is folded, hidden, or masked, its folded title shows how many new items arrived (for example `Downloads · 3 new`).

- **Settings → Plinth → Rules** can now sort incoming desktop files automatically, even with desktop takeover off. Send files to lens folders or add shortcuts to spaces. **Run rules now** lets you review existing files and choose what to organize. Plinth saves a layout snapshot first and groups the changes into one Undo.

- **Undo** in the tray and space menus now lists recent changes when there are several. Pick a change to undo it and everything above it. **Redo** brings them back one at a time.

- **Organize desktop…** in the tray menu sorts loose files off your desktop: pictures, documents, music, and videos go to their own folders, each with a lens if you like. Pick the files, compare four layouts in a preview of your desktop, and choose **Apply**. Nothing is deleted or replaced, and one **Undo** puts it all back. After the welcome window, Plinth offers this once if more than ten files could move.

- **New collection…** in the tray menu makes a space from the apps you have installed. One window lists about a hundred collections in eight themes, from Games, Productivity, and Web browsers to Photo editing, Developer tools, and Smart home, and shows the space each would open. It lists only those you have apps for. Games in your Steam libraries are found even without a Start menu entry. Check the apps you want, pick a view and a layout, then choose **Apply**. Games start as a list and other apps as icons. The space opens just large enough for its shortcuts, or large with the **Spotlight** layout. The last theme, **Folders**, opens a lens on your Downloads, Documents, Pictures, Music, or Videos folder instead, in a view that suits it, with a preview of your real files.

- Plinth can suggest apps for a new space from its name. Turn on **Suggest apps for a new space** on the New spaces page in Settings, then name a new space Games, Photo editing, or School, and pick from the apps you have installed. It is off until you turn it on, and never asks about lenses.

- **Icon tint** draws the icons in your spaces in light and dark shades of one color, so apps that look nothing alike match. Pick a color or let it follow your wallpaper, one color for each monitor, and set how strong it is. Find it in Settings under **Icons & labels**, for all spaces or just one. Thumbnails and the icons on the desktop itself keep their own colors.

- Spaces can take their background color from the wallpaper. Turn on **Tint the background with the wallpaper's color** in Settings under **Theme & colors**, and each space picks up the part of the picture it is over, even as you drag it. The color is softened so text stays easy to read.

### Changed

- A space's right-click menu is shorter. New space, New lens, Settings, Hide spaces, and Exit are under **Plinth**; Lock position, Monitor, and **Keep visible in Quick-hide** (it was **Never hide**) are under **Position**; and Add to group and Detach tab are under **Tabs**. **Space settings…** is now in the menu itself, and **Icon size** is under **View**.

- A space you never resized now fits its items in every view. In List, Small icons, Details, Tiles, and Content it used to keep its old size when you switched views or added and removed items, so such spaces may change size once after this update. A space you resized keeps its size until you choose **Fit to contents**, and zooming with `Ctrl` + mouse wheel still keeps it too.

- The desktop's right-click menu now offers **Undo** and **Redo** when Plinth has something to undo or redo, so you can undo **Organize desktop…** where you started it.

- **Add files…** is now only in a lens's menu, where it moves files into the folder. On a space, use **New shortcut** or drop files on it.

- The Settings window now fits your screen. It opens at a sensible size on any display, and you can resize or maximize it. In a small window the lists stack and labels move above their controls, and in a large one the page stays easy to read. It keeps the size you give it until Plinth closes. Moving it to a display with another scale now resizes its text and controls too.

- Settings pages waste less space: related buttons share a row, long texts wrap instead of being cut off, and the Hotkeys page no longer leaves a gap under every shortcut.

### Fixed

- Magic lamp draws folds and trips to the tray faster. Thin lines change more smoothly as the space narrows, and the space stays visible until the first animation frame is ready.

- Magic lamp now keeps the full space body during fold animations, keeps its overlay above the desktop layer and in the right z-order band when spaces appear or sit on top, avoids redundant snapshot rebuilds while folding, and keeps the overlay up until the space finishes redrawing at the end.

- List view now keeps a small margin between its top and bottom rows and the space border (5 px at 100 %, scaled with display DPI) so rows no longer sit flush against the title bar and bottom edge, reserves room for the horizontal scroll bar when overflowing, and keeps its row count intact without leaving an empty row across vertical and horizontal resizes.

- Desktop shortcuts from apps installed for all users now appear at once, and go at once when the app is removed. With takeover on, they used to wait until something else on the desktop changed or Plinth restarted.

- A desktop app you just installed is offered the first time you open **New shortcut → From installed apps…**, a new collection, or app suggestions, and one you removed is not. The list used to catch up only after you had used it once. Apps from the Microsoft Store still do.

- **Undo** takes back a change of view together with the size it gave the space. It used to say that the space had changed since.

- A space that once filled the screen shrinks again when you remove items, and a space that grows near the edge of the screen stays on it.

- Resizing a space now lines it up with a nearby space even when **Snap resized spaces to whole columns and rows** is on. It used to jump back to a whole row, a few pixels off its neighbor. A short drag is enough to correct it.

- Spaces that line up stay lined up. At 125 %, 150 %, and similar display scales, restarting Plinth could move an edge by a pixel.

- Dragging a space's edge now goes to the nearest whole column or row instead of always the smaller one, so a small slip no longer costs a row. Dragging back to where you started restores the size.

- Pulling a space's edge past the end of a screen no longer moves the space to the next monitor.

- Spaces hidden by **Quick-hide** no longer attract the ones you move or resize.

- Ticked apps in **New shortcut → From installed apps…** show their check marks again.

- **Ctrl+C**, **Ctrl+X**, and **Ctrl+V** now copy, cut, and paste text while you rename something or type in the filter bar. These keys and **Ctrl+Z** used to go to the desktop instead. The older **Ctrl+Insert** and **Shift+Insert** work too.

- Changing a space's opacity or colors from its menu keeps the fonts its theme gave it.

- Accents typed with a dead key, such as ^ then e for ê, no longer lose a character or carry over between Plinth and other apps.

- Characters typed with AltGr, such as ą, @, €, and } on many keyboards, now work in names, the filter bar, and type-to-select. AltGr used to end the rename, and with a space selected it could undo, cut, or zoom instead.

## [0.5.0] - 2026-12-22

### Known issues

- The builds are not code-signed yet, so Windows SmartScreen warns before the
  first run.

### Added

- Automatically hide spaces during full-screen apps or presentations and bring them back when you leave with **Hide spaces while presenting** in **Settings → Plinth → General** (off by default).

- Double-click an empty spot of the desktop to toggle **Quick-hide** (with desktop takeover on or off). Double-clicking an icon still opens it.

- Keep spaces on their home monitor across mixed-DPI display changes, monitor unplug/replug, primary swaps, and sleep/wake cycles. Spaces on a disconnected monitor park cleanly without losing their saved position and return when reconnected. Move a space to another display from its **Monitor** submenu or **Settings → This space → View → Monitor**.

- Export and restore **Layout snapshots** (and **Full backups** that include settings) from the tray **Snapshots** submenu or **Settings → Plinth → Backup & reset**. Restores never delete or overwrite user files, report and omit missing stored items, and undo in one step. Plinth also saves automatic safety snapshots before restores and bulk debug deletes, keeping the newest 10.

- Spaces refresh stored shortcuts and files live when they are edited or deleted outside Plinth (such as changing a shortcut's target or icon in Explorer), without needing a restart.

- Lock the desktop with **Win+Alt+L** or **Lock desktop** in the tray menu. While it is locked, spaces, lenses, and the items in them stay where they are. Actions it blocks are greyed in menus, and trying one briefly shows a lock beside the title. Change the shortcut in **Settings → Plinth → Hotkeys**.

- Choose whether to keep your desktop layout or start with an Apps space and a live Downloads lens. The welcome window offers startup and update checks as separate opt-ins.

- Search Settings with **Ctrl+F**. Type a setting or choice, then click a result or use the arrow keys and Enter to jump to it.

### Changed

- Fresh profiles start with larger spaces, compact folded bars, scroll bars that hide when idle, and a fade when spaces appear or disappear. Folding still rolls. Existing profiles keep their settings.
- Plinth leaves desktop files in place on first launch. Removing your last space now leaves the layout empty after a restart.

- Moved shared space and lens controls into **All spaces**. Choose **Folding** for compact bars and hover opening, or **Animations** for effects. Each space can customize either independently of its appearance. Saved folding choices carry over.

- Standardized pack save/load dialogs: **Save theme…** and **Load theme…** now open in Plinth's `themes` folder (`%APPDATA%\Plinth\Plinth\config\themes`, or `themes` beside `--config`), **Export settings…** and **Import settings…** open in its `backups` folder, file-open dialogs for themes and backups use single-select, saving a theme immediately refreshes the **Theme** drop-down in Settings, and `--verb apply-theme` accepts saved user theme names and file stems in addition to built-in names and file paths.

### Fixed

- Shortcuts that use **Alt** or **Win** no longer type their letter into a space, which opened the filter or jumped to an item.

- Holding a global shortcut down now runs it once instead of over and over.

- Automatic space icons wait for you to use Plinth before asking to download a set. Pressing Enter defaults to **No thanks**.

- Give visible icons and folder listings up to 150 ms to load before startup animations begin, reducing flashes of generic file icons.

- Keep spaces in place while using Win+D or the taskbar’s Show Desktop button, let Explorer restore your windows on the second press, and open single-item Properties above its space.

- Stop spaces flickering when another app, such as a fullscreen game, keeps moving windows over the desktop. Plinth stops moving its spaces back for 30 seconds and tells you once per session in a notification that never takes focus.

- Restore transparent edges on desktop menu icons that Explorer supplies with an opaque black background.

- With desktop takeover on, Plinth's desktop menu no longer repeats its commands in the Explorer section.
- `--verb apply-theme` now preserves bare built-in and user theme names instead of resolving them against the caller's working directory.

- Changing a space from its menu while Settings is open now keeps that change alone. Settings you are still previewing stay previews until you apply them, and **Cancel** or **Undo** no longer mixes the two.

- Switching **Get pre-release updates** on or off now takes effect at once. An update already downloaded from the other channel is dropped instead of installing later, and Plinth checks the new channel within about a minute. Turning off **Check for updates automatically** also stops a waiting update from installing by itself.

## [0.4.2] - 2026-12-16

### Known issues

- The builds are not code-signed yet, so Windows SmartScreen warns before the
  first run.

### Added

- **Standardized theming engine and Windows OS-era themes (D55)**:
  - Exposed orthogonal look primitives across title bars, outer frames, top-only vs all-corner rounding, surface sheen, control styles, selection highlight rounding, and tracked/classic scroll bars (`Theme` and `.plinth-theme.toml`, with Settings controls under Theme & colors, Background, and Border & shadow).
  - Added built-in Windows OS-era themes (**Windows 11**, **Windows 10**, **Windows 10 (non-accent)**, **Windows 8**, **Windows 8 (non-accent)**, **Windows Vista** with non-accent 2007 Aero Glass styling, **Windows XP**, **Windows XP (Frutiger Aero)**, and **Windows 95–98**) plus six modern Win11/Linux-inspired themes (**Obsidian Glass**, **Nord Frost**, **Catppuccin Mocha**, **Adwaita Dark**, **Paper Light**, and **Matcha Mist**) listed first in Settings > Look > Theme and accepted by `--verb apply-theme`.
  - Added classic and tracked scroll bar styles with clickable end arrow buttons and a **Classic** width preset.
  - Added `title_height` and optional per-space `Typography` to `SpaceLook` so spaces with different era themes render simultaneously with their own title bar heights and fonts, and extended `.plinth-theme.toml` with optional `animations` and workspace `defaults`.
- Drag a space's vertical or horizontal scroll bar, or click along its
  track to move one page without selecting the item underneath.
- **Auto-hide scroll bar**: a new toggle under Settings > Look > Background >
  Scroll bar hides a space's scroll bar until the pointer is over the space,
  or a click gives the space focus. It is off by default, a space can
  override it, and themes save it.
- **Scroll bar style**: the same Scroll bar card sets the bar's width (Thin,
  Medium, or Wide), its ends (Rounded or Square), its color (the text color,
  the Windows accent color, or a custom color), and its opacity. The defaults
  keep today's thin, rounded bar in the text color.
- **Seasonal holiday icon switching**: added a calendar-driven icon schedule (`SEASONAL_ICONS`) that automatically swaps the tray, Settings, and Debug window icons to a diagonal ROYGBIV rainbow column plinth during Pride Month (June 1–30), updating live at midnight and on system clock changes.
- **Type to filter items**: added an optional **Type to filter items** toggle under Settings > Plinth > Desktop (off by default to preserve Windows type-to-select). When enabled, typing in a space or lens opens and types directly into the inline filter bar.

### Changed

- Renamed the project, executables (`plinth.exe`, `plinth-watchdog.exe`), config paths, and pack extensions (`.plinth-theme.toml`, `.plinth-settings.toml`) from DeskSpace to Plinth. Existing DeskSpace configurations, stored shortcuts, cached icons, and packs are copied non-destructively on first launch, and legacy `.deskspace-theme.toml` / `.deskspace-settings.toml` files remain readable. Installing Plinth, including through DeskSpace's in-app update, uninstalls DeskSpace and keeps its settings and stored files.
- Plinth now draws desktop icons by default. An existing choice to leave
  icons with Explorer is preserved. Turn off **Take over the desktop** in
  Settings > Plinth > Desktop to use Explorer's icons.
- Replaced the application icon (`assets/plinth.ico`) and README logo (`docs/media/logo.png`) with a larger, bolder freestanding flat Roman Pompeian blue Doric column plinth.
- Moved the inline search/filter bar into the space's title bar (beside the title or tabs on wide spaces, spanning the title slot on narrow spaces) so filtering no longer shifts items down.
- **Unified modal dialog and tooltip theme**: updated Plinth's modal dialogs (`Add apps`, `Choose an icon`, `Custom shortcut`), Debug window chrome, `InfoTip` hover tooltips, and confirmation/choice/alert prompts (`confirm`, `alert`, `choose`) to share Mica captions, a Fluent bottom command bar with primary actions left of `Cancel`, subtle rounded edit borders, dark disabled push buttons, and themed Fluent checkboxes (with full-row click toggling in `Add apps`).
- In Settings and Debug, rolling the wheel over a closed drop-down now
  selects the previous or next item one notch at a time.
- Detaching a tab from a tab group (by dragging it off the bar or via **Detach tab**) now fits the standalone space to its contents up to 30 % of the monitor's usable work area.
- **Fit to contents** fits a Details lens and its columns horizontally,
  keeping the height fixed. Other lens views leave Fit unavailable. Both
  spaces and lenses ask before a large resize and stay clear of the taskbar.
- The list views (List, Details, Tiles, and Content) now run to a space's
  edges, as Explorer's do: in Details the first row sits right under the
  column header, and the files start at the left edge. The icon views keep
  the **Edge padding** setting.
- A space's scroll bar keeps the same gap at both ends. In Details it starts
  below the column header instead of running across it, and sits as far
  below the header's line as above the bottom or the status bar's line.

### Fixed

- Switching multiple spaces to a Mica theme such as Adwaita Dark or Paper
  Light could skip a repaint and log `space paint failed` (`0x80131509`).
- **Fit to contents** no longer reserves empty icon columns; auto-sized icon
  spaces grow and shrink as items are added or removed.
- Right-clicking the title or status bar of a scrolled lens or space opens
  its space menu. Hidden rows no longer intercept clicks on either bar.
- **Space and lens title renaming**: switched inline title renaming to a Fluent rounded field with equal spacing around the title icon and click-to-caret positioning (`IBeam`), fixed tab-group box overlap when renaming an iconless active tab, and added horizontal scroll for long titles.
- **Icon download consent timing**: ask for icon download consent before opening the icon picker rather than after an empty picker closes.
- **Acrylic frosted texture**: replaced the coarse 1-bit grain on Windows 11 Composition with a fine, high-pass continuous micro-texture at low opacity, eliminating the grainy appearance while keeping **Acrylic (frosted)** distinct from smooth **Blur**.
- Two hotkeys can now swap keys in one Apply. If one hotkey cannot be registered, Apply leaves every hotkey as it was, instead of keeping the ones changed before it. Keys given to two actions are reported under the field you changed.
- If saving settings fails on Apply or OK, Plinth keeps Settings open with your edits intact, restores the previous hotkeys, skips external changes until the save succeeds, and lets you retry or cancel.
- Ordinary saves while Settings is open (such as dropping a file or moving a space) no longer write unapplied global previews or staged imports/resets to disk or into the pre-Apply backup, and pending system preferences wait for Apply before taking effect.

## [0.4.1] - 2026-12-13

### Known issues

- The builds are not code-signed yet, so Windows SmartScreen warns before the
  first run.

### Added

- **Pre-release updates**: "Get pre-release updates" on Settings > Updates & About offers pre-releases as well as stable releases, for every check, automatic or not. Off by default.
- **Quick-hide**: the tray's **Quick-hide** entry and a configurable hotkey under **Settings > Hotkeys** hide spaces and loose desktop icons together (with your Startup animations), leaving **Hide spaces** spaces-only. Choose **Settings > DeskSpace > Desktop > Keep loose icons visible** to keep desktop icons visible, or **Never hide** in a space's menu or **View** page to keep chosen spaces on screen; **Peek spaces** temporarily reveals hidden spaces without disturbing Quick-hidden desktop icons, and exiting or crashing restores Explorer's icons cleanly.
- **Fold open modes, compact bar, and title fold button**: folded spaces can now stay closed (**Manual**), unfold temporarily on **Hover** (with configurable delay) or **Single click**, unfold briefly when dragging files over them (~400 ms), and optionally auto-fold after idle inactivity; an open context menu, inline rename, open filter bar, or active drag pauses auto-refold, while right-clicking offers **Unfold (keep open)**. **Compact when folded** shrinks the folded bar into a pill anchored **Left**, **Center**, or **Right**, expands during inline rename, and drags smoothly; title bars show a fold chevron button (`On hover`, `Always`, or `Hidden` under Look > Window > Fold button).
- **Mica backdrop**: added **Mica** (`"wallpaper"`) in Background material settings, sampling and blurring the monitor's desktop wallpaper with light/dark luminosity stabilization and the space's Tint color and opacity on both Windows 11 and Windows 10 (falling back to solid theme tint when Transparency effects are off), updating live on move, resize, display change, or wallpaper change.
- **Distinct Acrylic and Blur backdrops**: on Windows 11 Composition, **Acrylic (frosted)** now adds a subtle frosted noise grain and luminosity veil over the live blur, keeping **Blur** clean and grain-free.
- **Privacy mode and Hide from screen capture**: a space's right-click menu has a **Privacy** submenu, and its View page in Settings a Privacy card. **Privacy mode** blurs the space's icons and shows its names, Details columns, and group headers as plain bars until the pointer is over it; moving into a menu, renaming, or working with the keyboard keeps it revealed, and it hides again shortly after the pointer leaves. No item tooltips show while it is hidden. **Privacy mode for all spaces** (tray menu, Settings > General, or a hotkey) does the same for every space and lens until DeskSpace exits; the desktop's own icons are never hidden. Settings > General also chooses what Privacy mode hides: **Blur icons**, **Hide item names and details**, **Hide titles and tabs** (off by default), and whether pointing at a space shows it. **Hide from screen capture** keeps a space, its shadow, and its animations out of screenshots and screen sharing while it stays on your screen (Windows 10 version 2004 or later; not for desktop-hosted spaces, `--placement desktop-background` or `desktop-foreground`).
- **Scripting verbs**: `deskspace --verb show`, `--verb hide`, `--verb new-space`, and `--verb settings` ask the running DeskSpace to show or hide its spaces, open a new space, or open Settings, so scripts and hotkey tools can drive it; with none running, DeskSpace starts and does it, starting hidden for `hide`. An unknown verb, or a running DeskSpace that refuses or does not answer, ends the command with an error instead of starting a second copy. `--show`, `--new-space`, and `--settings` work as before. `--verb apply-theme <file>` gives All spaces the look in a theme file and keeps it; a space with its own look keeps that. `--verb export-settings <file>` writes DeskSpace's settings to a file, replacing it, and `--verb import-settings <file>` applies a settings file at once, keeping a `.bak` of the previous configuration and leaving Start with Windows and Take over the desktop as they are; a file that does not load ends the command with an error before anything changes.
- **Settings backup and reset**: Settings > DeskSpace > General has a **Backup and reset** card. **Export settings…** saves DeskSpace's settings (theme, grid, fonts, recent colors, hotkeys, animations, and preferences, never your spaces) to a `.deskspace-settings.toml` file; **Import settings…** and **Reset to defaults** preview at once and Cancel undoes them. Apply keeps a timestamped `.bak` of the previous configuration and asks before an import or reset turns Start with Windows or Take over the desktop on or off.

### Changed

- **Spaces hold shortcuts**: a file or folder dropped on a space, or on the taken-over desktop, now gets a shortcut there and stays where it was; a dropped shortcut file still moves in. `Shift` or `Alt` keeps every original, and a right drop on a space offers **Move here** and **Create shortcuts here**. Paste and **Add files…** on a space keep every original too, cut files included. Lenses still take the files themselves. Files already in a space keep working.
- **Edit several items at once**: right-clicking an item that is part of a selection now shows Explorer's menu for every selected item, as Explorer does, so Open, Cut, Copy, Delete, Send to, and Properties act on all of them. Properties opens one merged dialog where shared settings such as Read-only and Hidden change every item at once. `Alt+Enter` opens the same dialog for the selection.
- **Magic lamp** animation effect for Startup/Exit, Delete, and Fold: upgraded with per-scanline cosine Genie S-curve funnels, 3-tap horizontal supersampling, un-squished compact title shrinking with smooth bottom-corner rounding, smooth tail taper without bottom flattening, and tight overlay bounds—compact fold smoothly shrinks the title bar into its anchored pill while the body pours into it, full-width fold pinches the body through a centered genie waist (~24%) into the title bar, and Hide/Show/Delete streams continuously along a curved funnel straight into DeskSpace's tray icon (with primary-taskbar and bottom-edge fallbacks).

### Fixed

- The Debug window's table column headers now follow dark mode.
- Hiding a space releases its filter’s keyboard focus and keeps the query. A space left visible by Quick-hide keeps its focus.
- If the update installer cannot start, DeskSpace restarts with the same configuration and launch options without repeating startup commands.
- Filters stay current when a lens replaces items without changing the count. Enter opens only a visible match.
- If deleting a space stops partway through, DeskSpace keeps the space, tries to return each moved or recycled file, and reports any it cannot put back.
- If DeskSpace cannot back up a newer configuration, it explains the backup failure and stops before it can overwrite settings it does not recognize.

## [0.4.0] - 2026-12-09

### Known issues

- The builds are not code-signed yet, so Windows SmartScreen warns before the
  first run.

### Added

- **Tab groups**: Merge multiple spaces into a single shared frame by dragging
  a title bar onto another space's title bar, or by choosing **Add to group**
  from the space menu. Click tabs or scroll the mouse wheel over the tab bar to
  switch views, drag a tab along the bar to reorder it or pull it off to detach
  it (or choose **Detach tab**), and undo merges, reorders, or detaches with
  `Ctrl+Z`.
- **Filter tabs**: Right-click a folder lens and choose **New filter tab** to
  add a preset tab for Pictures, Documents, Videos, Music, Archives, or
  Installers, or choose **Custom…** to enter your own **Show only** filename
  patterns.
- **Per-space pagination tabs**: Enable an optional tab strip along the
  **Top**, **Bottom**, **Left**, or **Right** edge of any space or lens
  (**Settings > This space > Tabs** or **Tabs** in the space menu) to split
  items across pages automatically or one tab per group without moving files.
- **Smart alignment, auto-gap spacing, and live measuring guides**: Dragging or
  resizing spaces now snaps edges and centers to neighboring spaces, workspace
  margins, and the spacing rhythm already established on your monitor, with live
  alignment lines and pixel gap badges (highlighting matched gaps). Hold `Alt`
  while dragging or resizing to place freely, and toggle snapping or guides in
  **Settings > DeskSpace > Desktop**.
- **Per-space zoom and Explorer view switching**: `Ctrl`+wheel, `Ctrl++`,
  `Ctrl+-`, and `Ctrl+0` zoom the focused space independently from 16 px to
  256 px, can cross smoothly past 16 px through Small icons, List, Details,
  Tiles, and Content views (toggleable under **Settings > DeskSpace > Desktop >
  Zoom**), and display a compact zoom bar anchored above the space.
- **File and folder thumbnails**: Inline Explorer-style previews for images,
  videos, documents, and folders across lenses, normal spaces, and desktop
  takeover in icon views and Tiles. By default this follows Windows Explorer's
  *"Always show icons, never thumbnails"* setting and can also be switched on or
  off per space under **View ▸ File thumbnails** or **Settings > This space >
  View > Thumbnails**.
- **Peek overlay**: Bind a hotkey under **Settings > Hotkeys** (or click
  **Peek spaces** in the tray menu) to bring all spaces above open windows so
  you can launch items or drag files out, then press the hotkey, `Esc`, or click
  outside to return them behind normal windows.
- **Inline search and filter (`Ctrl+F`)**: Press `Ctrl+F` (or choose **Filter
  items…** from the space menu) to filter a space or lens live from a compact
  search bar below the title bar without moving files or altering saved
  arrangements, with arrow-key navigation and `Esc` to restore everything.
- **OneDrive sync status across all views**: Lenses inside a OneDrive folder now
  offer a **Status** column in Details (shown automatically on new OneDrive
  lenses) as well as inline cloud availability icons next to item labels in all
  other views, without downloading online-only files. Inline icons can be
  toggled per lens under **Settings > Folder > Show sync status**.
- **Smart lenses**: Filter a lens to show only items modified within the last
  day, week, 30 days, or year and optionally limit it to the top 10–500 items,
  making it easy to keep a "newest downloads" lens that updates automatically.
- **Go to lens folder**: When browsed into a subfolder inside a lens,
  right-click the space and choose **Go to lens folder** to jump straight back to
  the lens's root folder.
- **Clearer missing and offline folder states**: Lenses pointing at deleted
  folders or disconnected network shares now display distinct Explorer warning
  icons and clearer `"Folder not found"` / `"Network location not available"`
  messages.
- **Magic lamp and Black hole animations**: Added two new effects for
  Startup/Exit, Delete, and (for Magic lamp) Fold.

### Changed

- Lenses with **Show only** filter patterns and no custom icon now display a
  magnifier icon in the title bar so filtered views are easy to tell apart from
  regular folder lenses (missing or offline folders still show their warning
  icon).

### Fixed

- Window grid snapping now scales consistently by monitor DPI rather than
  per-space icon size, so spaces with different views or zoom levels align cleanly
  on the same desktop grid.
- Deleting a tab inside a tab group now updates the surviving tabs immediately
  without playing a delete animation over the group, active tab icons and labels
  stay clipped cleanly inside scrolling tab bars, active tabs have sharper
  contrast and borders in light mode, and hidden tabs no longer affect new-space
  placement or keep stale hover highlights.
- Clicking a scope in Settings now refreshes the categories rail, page header,
  and banners immediately without requiring an extra click.
- OneDrive folders set to **Free up space** now reliably report as online-only
  rather than available on this device, without triggering file downloads.
- Drop-down lists in Settings and the Debug window stay open reliably during
  refreshes and wheel scrolling, and long drop-down lists now include a vertical
  scrollbar.
- Eliminated brief flickering on spaces during `Win+D` (Show Desktop) and
  ensured spaces, shadows, and desktop takeover re-anchor cleanly when waking
  from sleep.
- Holding `Shift` while dragging files over a folder lens now accurately switches
  to the "not allowed" drop cursor.
- Update prompts and confirmation dialogs now stay centered on the active monitor
  even when Settings is closed or minimized, or after moving across displays.

## [0.3.2] - 2026-12-01

### Known issues

- The builds are not code-signed yet, so Windows SmartScreen warns before
  the first run.

### Fixed

- Spaces, their shadows, animation overlays, and the Takeover desktop layer now stay anchored above the desktop across `Win+D` (Show Desktop), taskbar Show Desktop clicks, and Aero Peek (`Win+,` / corner hover), instead of falling behind the raised desktop window or turning into glass outlines.
- Update and prompt dialogs now open centered on screen when Settings is closed, instead of at the top-left corner.

## [0.3.1] - 2026-12-01

### Known issues

- The builds are not code-signed yet, so Windows SmartScreen warns before
  the first run.

### Added

- A new Scroll animation effect curls a space's body into a shaded roll along
  an edge on Startup, Delete, and Fold.
- Hovering a long space or lens name in Settings' scopes pane shows its full
  name in a tooltip when the row ends in an ellipsis.
- Right-clicking a Details header now offers "Size all columns to fit", sizing
  each shown column to fit its header and values in one undoable step.
- Settings > General's "Suggest icons" gives every space without an icon the
  best match for its name, after asking once. Automatic icons also find more
  names now: "Email & Communication" gets a mail icon, "Artcraft" a paint
  brush, and "Web Browsing" a globe, while a title that already had an icon
  keeps it.
- Deleting a space that holds shortcuts or files you dropped in asks where
  they go: "Move to the desktop", as before and still the default, or
  "Delete them", which sends them to the Recycle Bin. Files shown in place
  stay where they are either way, and Ctrl+Z brings the space back with its
  items.

### Changed

- Burn scales with the display, so on a 150 % or 200 % monitor its edge is as
  ragged as at 100 % and its flames as tall, rather than a finer edge with
  smaller flames.
- Burn plays like real paper catching fire: the burn spreads upward along an
  uneven front with spot holes that open ahead and join in; the glowing rim,
  winking embers, and warm firelight on the paper ahead shimmer with the
  clock; the char edge lifts slightly; turbulent additive flames carry a soft
  halo and throw cooling, flaring spark streaks; tumbling ash flakes lift off
  the edge; and wispy smoke plumes rise behind the fire and fade out above
  the flames.
- CRT plays like a monitor switching on: the line's light fades as the
  raster opens, and the whole space flashes white as it finishes filling
  before the picture settles. Hiding plays it backwards, so a space flashes
  white as it starts to collapse.
- Burn plays more smoothly when several spaces burn at once: each frame now
  writes and uploads only the cells its edge reached, and draws only the band
  of char and scorch it made, instead of the whole space twice. A space
  1200 × 900 burned in a quarter of the time it took, and its flames shade
  with less work per pixel. A burn looks exactly as it did.
- An item's rename box in the icon views is the width of the item's label,
  as Explorer's is, with the name centered in it, instead of hugging the
  name. A long name still wraps inside it and grows the box downward.
- The title bar's rename field keeps a small margin around the name, so the
  box no longer starts flush against the first letter.
- An item's highlight in the icon views is the size of Explorer's: it hugs
  the icon and the label, so it is shorter around a one-line name than
  around one that wraps, and no longer fills the whole cell. Rows sit
  closer together to match. On upgrade, a space that sizes itself gets
  shorter, and a space you sized keeps its size and fits more rows.
- Settings is grouped by what a setting changes. Global is now two scopes:
  DeskSpace, for the program itself, and All spaces, for the look and defaults
  that spaces share. Everything about a border, a background, or the icons is
  on one page: Theme & colors, Background, Border & shadow, and Icons & labels
  replace Appearance, Labels, Layout, Colors, and Advanced. The three animation
  pages are one, and Fit to contents is on a space's View page. Greyed
  settings say why, and actions that Cancel does not undo say so.
- Settings' header names the page as well as the scope, and a line under it
  says what the page applies to. On a space's look pages that line says
  whether the space follows All spaces, with a Customize or Follow All spaces
  button in place of the "Customize this space" check box. A customized space
  has a dot in the list, and one that is not is no longer dimmed. "Delete
  space" is plainer and shows only on the space's own pages.
- The "Settings icon size" view is now "Custom icon size", and a space's "Use
  global appearance" is "Follow All spaces".
- Settings no longer offers fonts for DeskSpace's own windows and dialogs, and
  any chosen in 0.3.0 go back to the defaults. The spaces' fonts stay.
- A lens keeps its size when files are added to or removed from its folder,
  and scrolls instead. It used to resize itself in the icon views until you
  had sized it. "Resize to fit when contents change", off by default, brings
  that back: per lens on its Folder page, and for new lenses on the New lenses
  page. A new lens opens at the New spaces page's default size.
- A lens's "Folder moved:" notice is drawn as plain text along the bottom of
  the lens, like its other messages, instead of on an opaque bar.

### Fixed

- A click on the taskbar or another program's window is no longer taken by a
  space or the taken-over desktop when an earlier click's release was missed.
- Several spaces burning at once burn all the way. The spaces used to freeze
  partway while their flames kept rising, and other effects could stall the
  same way when many spaces played them together.
- A space's items show and sort by their files' current size and dates
  after a restart. DeskSpace kept what a file had when it was added, so a
  file edited since sorted, grouped, and showed in Details by its old size
  and date, and an item added before 0.3.0 had no Date created at all. A
  lens was not affected.
- An item whose drive is unplugged, or whose network share is down, stays
  in its space. Starting DeskSpace without the drive used to remove the item
  for good; now only a file that is really gone takes its item with it.
- DeskSpace no longer checks every item's file before it shows the spaces,
  so a slow or sleeping drive does not hold up the start. Items whose files
  were deleted while DeskSpace was closed disappear a moment after the
  spaces appear.
- A new shortcut never replaces a file. If another program put a file of
  the same name in a lens's folder at the moment the shortcut was written,
  the shortcut replaced it; it now takes the next free name, "name (2)".
- In dark mode the rename box's border is Explorer's thin white line,
  instead of a grey one.
- Keys on spaces (F2, Delete, the arrows, Ctrl+C, typing to select) keep
  working after DeskSpace stalls for a second or more. They used to stop
  until every space was left; this was a known issue of 0.3.0. The pointer
  and the keyboard also no longer wait for DeskSpace while it is busy.
- In Settings, Tab and Shift+Tab on a page taller than the window scroll the
  focused control into view.
- Text in spaces and lenses, and on the taken-over desktop, is as large as
  Explorer's on a display scaled above 100 %. It was drawn at its 100 % size
  on every display, so at 125 % a label was 12 px beside Explorer's 15 px.
- An item's check box is the size of Explorer's. In the Custom icon size view
  and on the taken-over desktop it grew and shrank with the icons, and at
  125 % with Explorer's 48 px icons it was 13 px beside Explorer's 16 px. An
  unchecked box drew a pixel larger than a checked one, with a blurred border.
- An item's check box is where Explorer's is: in a space, in the highlight's
  top-left corner in the icon views and at its left edge in the others, as in
  an Explorer window; on the taken-over desktop, on the icon's corner.
  On such a display rows are a little taller to match: a space that sizes
  itself grows, and one you sized keeps its size and fits fewer rows.
- In Settings, "Restore default look" (it was "Restore default appearance")
  also restores icon spacing and edge padding, and leaves the color mode of
  Settings and menus alone. It used to do the opposite.
- A new lens takes "Show hidden files" and "Title shows" from the New lenses
  page. It ignored both, and a custom title now starts as the folder's name.
- Settings tidying: cards have room above their first row, a greyed check box
  or button looks greyed in dark mode, the corner slider's first mark is no
  longer cut off, every typed value's unit is shown, and a space's name lines
  up with its icon and scrolls when it is too long.
- Choosing a font for Item labels in Settings now applies to the icon views
  too, and rows grow with larger font sizes instead of clipping labels.
- A lens's folder path on its Settings page is shown in a read-only box
  instead of a one-line note, so long paths are not cut off, with "Folder not
  available" on its own line below it.
- Pressing Esc or closing a prompt dialog cancels it instead of choosing its
  third button.
- Running DeskSpace with `--config` alongside `--settings`, `--show`, or
  `--new-space` signals or starts only the instance for that settings file,
  instead of waking another running copy.
- Scrolling Details sideways moves each row's check box, icon, and name with
  the Name header, clips rows and header labels at the side padding, keeps
  check-box clicks aligned with where they are drawn, and scrolls back to
  Name when renaming an item.
- When a missing or deleted item returns (for example on Undo), its icon
  reloads instead of staying blank.

## [0.3.0] - 2026-11-13

"Lenses": a space can show a folder's live contents, and every space gets
Explorer's eight views. It follows `0.3.0-alpha.1` (2026-11-05); the first
seven entries under "Fixed" are new since that pre-release.

### Upgrading from 0.2.x

- v0.2.4 has no update feed, so install v0.3.0 by hand, from the installer
  or the zip. Your spaces and settings carry over. From v0.3.0 on, the
  in-app updater can find and install new releases.

### Known issues

- After a stall of a second or more, keys on spaces can stop working until
  every space is left.
- The builds are not code-signed yet, so Windows SmartScreen warns before
  the first run.

### Added

- A redesigned settings window: each page lays its fields out on cards under
  headings; the categories pane groups its pages under titles that fold, and
  each scope shows its kind's symbol (or the space's own icon); a space lists
  its own pages before its look; a page taller than the window scrolls; and
  the highlight fades in and out. A space's page shows its icon and name in
  the header, where a double-click changes the icon or renames the space, and
  a long name scrolls to show the rest.
- Fonts: Settings chooses a font for each kind of text (titles, labels, and
  the rest), and the choice is saved.
- An icon picker: while a space's title is renamed, its icon becomes a button
  that opens a searchable grid of the icon set.
- Details scrolls sideways when its columns are wider than the space:
  Shift+wheel or a tilt wheel scroll it, the header follows, and a bar shows
  where you are.
- A redesigned color picker: a color square with hue and opacity sliders,
  hex, RGB, or HSL text, copy and paste, an eyedropper that samples any pixel
  on screen, and recent colors that survive a restart and a settings Cancel.
  On Windows 11 22H2 and later it is acrylic, as Explorer's own picker is.
- Space icons: a space can show a Fluent UI glyph left of its title, matched
  from its title or named in the config (`icon = "fluent:games"`). New spaces
  can start with one (Settings > New spaces), and the icon set is downloaded
  once from DeskSpace's releases after asking (Settings > General); nothing
  about you or your files is sent. The icon takes the title's color, so it
  follows a dark and light switch, and a space without one keeps its old
  title bar. Settings > About credits the icon sets.
- Theme files: Settings > Colors saves a space's whole look to a
  `.deskspace-theme.toml` file and loads one from any file or from the Themes
  list, which reads the `themes` folder beside the settings file. A load is a
  preview, so Cancel puts the old look back.
- DeskSpace entries on the desktop's right-click menu: New space, DeskSpace
  Settings, and Show spaces while the spaces are hidden. Each opens the
  running app's window or adds the space there, without starting a second
  copy.
- Lenses: a space that shows a folder's live contents. "New lens…" in a
  space's menu, the tray, and the desktop menu asks for a folder and shows it;
  files dropped, pasted, or added as shortcuts go into that folder, and
  deleting a lens never touches it. A lens keeps its sort rule as files come
  and go, has Open folder and Change folder… entries, and shows its folder's
  icon and name in its title bar.
- A lens whose folder is gone says "Folder not available" instead of looking
  empty; a very large folder stops at the screen edge and scrolls; Change
  folder… to the folder a lens already shows keeps its items; and clearing a
  typed title makes the title follow the folder again. A lens cannot point
  into DeskSpace's storage.
- Dragging an item from a lens onto a normal space moves the file there, as
  from Explorer. Shift (keep in place) is refused over a lens, where it cannot
  work.
- Explorer's eight views for every space: Extra large, Large, Medium, and
  Small icons, List, Details, Tiles, and Content, from the View menu,
  Ctrl+Shift+1..8, or the status bar's buttons. Details has Explorer's
  columns and sortable headers, Tiles its type and size, and Content its
  separators.
- A status bar for a space, on for new lenses: Explorer's item counts, the
  selected files' size, and its two view buttons. Settings > View toggles it.
- Settings > Lens for a lens (folder, title, and hidden files), Settings >
  View for every space (view, status bar, and sort rule), and Settings >
  Lenses for the defaults a new lens starts with.
- Sort by now has Explorer's shape: Name, Date modified, Type, and Size;
  Ascending or Descending; Folders first; and Keep sorted, which holds a
  space's order as items change.
- Browsing inside a lens: double-click a folder to show it in place, and go
  back with the title bar's Back button, Backspace, Alt+Left, Alt+Up, or the
  mouse's back button. A lens never goes above its own folder.
- Group by for every space, with Explorer's keys and group names, and groups
  that fold.
- Lens filters: "Show only" and "Hide" lists of `*` and `?` wildcards on
  Settings > Lens.
- A lens follows its folder when it is renamed or moved on the same volume,
  says where it went, and Ctrl+Z points it back.
- Details columns: choose them from the header's menu, drag a divider to
  resize, and drag a header to reorder. Date created joins as a column and a
  sort key.
- A compact view per space, file name extensions per space (Automatic, Show,
  or Hide), and a default view for new spaces on Settings > New spaces.
- Ctrl+wheel and Ctrl+Plus/Minus step through the views on a space set to one
  of them, and Ctrl+0 goes back to "Settings icon size".
- Hovering a lens's title shows its folder's path.
- "Fit to contents" on an item's menu in a space.
- A Bounce animation: a space drops in from beyond an edge of its monitor's
  work area and settles in shrinking bounces, and hides the same way
  backwards. It plays at twice the chosen duration, so each bounce can be
  seen. Settings > Animations offers it for Startup and Delete, with its own
  edge.

- Undo and redo for layout changes, file moves, item renames, item removal,
  space creation and deletion, copies, pastes, new shortcuts, a space's view,
  and a lens's sort, hidden files, folder, and creation. Undoing a delete
  brings the file back from the Recycle Bin. Ctrl+Z and Ctrl+Y act while a
  space is current, and the space menu and the tray name the action ("Undo
  Move 3 items"). Undo and redo last for the session. Shift+Delete and edits
  in the settings window are not undone.
- Drawn shadows on Windows 11: DeskSpace draws each space's shadow, so it
  follows the space's corners and fades with an animation where Windows casts
  none. Settings > Appearance adds "Show shadow" (on by default), "Shadow
  size", and "Shadow opacity".
- A border thickness, a border color (the Windows accent or a custom color),
  and its own opacity in Settings > Appearance and Settings > Colors.
- With the desktop takeover on, a loose desktop icon renames in place, as an
  item in a space does.

### Changed

- The window border is white in dark mode and black in light mode, as
  Explorer's borders are. "Use Windows accent color" now colors the selection
  only, unless "Border color" is set to the Windows accent.
- "Snap resized spaces to whole columns and rows" fits the current view's
  cells: Details and Content snap to rows only.
- Fit to contents never makes a space larger than its monitor's work area; a
  space that is capped scrolls.
- Bounce plays slower, with fewer and softer rebounds.
- Settings pages switch in one paint, without a flicker.
- Names sort the way Windows does, so `file2` comes before `file10`.
- Changing a space's view keeps its sort rule, direction, Keep sorted, and
  status bar.
- An older DeskSpace reads a settings or theme file written by a newer one,
  keeping the defaults for anything it does not know, instead of refusing it.

### Fixed

- Medium, Large, and Extra large icons now lay items out in columns as wide
  as Explorer's, so three Extra large columns fit where Explorer's do. Before,
  each cell grew with the icon, and three Extra large columns needed about
  1,500 pixels. As in Explorer, an Extra large icon stays 256 pixels on a
  high-DPI display.
- Windows' "Replace or Skip Files", progress, and error windows for a drop,
  paste, delete, or rename that DeskSpace started now open in front of other
  apps. Before, one could open behind the app in use, and DeskSpace looked
  frozen until it was found and answered.
- On Windows 11 with transparency effects on, clicking an item no longer
  leaves a space showing an old picture of itself, another space's items, or
  nothing. Selected items now show as selected again.
- Ctrl+clicking or Shift+clicking an item in a second space starts a new
  selection there, as clicking in another Explorer window does. Before, the
  first space's items stayed selected out of sight, and Delete, Copy, or Cut
  acted on them too. Check-box ticks also stay with their space.
- Starting DeskSpace while it is already running, for example from the Start
  menu, shows the running copy's spaces instead of starting a second copy over
  it. Each settings file is one instance, so a scratch `--config` still runs
  beside the real one.
- If the settings file exists but cannot be read when DeskSpace starts
  (another program holds it open, or a roaming profile has not synced yet),
  DeskSpace waits a moment, then shows a message naming the file and does
  not start, rather than start with a new layout that could later be saved
  over yours. The file is left unchanged.
- Moving a file into DeskSpace's storage, back out to the desktop, or back
  again with Undo never replaces a file that appears at the same name at the
  same moment. A drop picks the next free name instead, and Undo says it
  cannot undo.
- A lens on a very large folder no longer stalls every space when it refreshes
  or when its sort or filters change: its list is built in the background.
- A locked lens places its items instead of stacking them.
- A slow or network folder no longer stalls every space while its icons load.
  An item shows a generic icon at once, and its own fills in, as in Explorer.
- Renaming an item in a big lens, grouping one by Type for the first time, and
  opening the Shortcuts page on it no longer stall the spaces.
- An undo that cannot finish puts back every file it already moved and says
  so, instead of leaving a half-done change. Undoing an item rename in a lens
  keeps it selected, and a file added to or removed from a lens's folder no
  longer makes its undo entries stale.
- Changing Sort by on a space that keeps sorted re-sorts it at once.
- A Details or Content space stops at one whole row when resized; rows in the
  order-placed views grow with a large label size instead of clipping; and
  Fit to contents counts group headers and leaves out folded items.
- After browsing into a lens's subfolder, the keys keep reaching the lens,
  Change folder… returns to the lens's own folder, and a long title with
  accents or emoji is cut cleanly.
- A lens on an unreachable share no longer freezes every space while
  DeskSpace checks the storage folder.
- With the desktop takeover on: a taskbar that ended up under the desktop
  layer takes clicks again; Delete removes loose desktop icons; New › Folder
  opens a visible rename box; an icon updates when its file changes in place,
  without a restart; moving the Desktop folder (for example with OneDrive
  backup or the Location tab) re-points the layer; and Ctrl+click and
  Shift+click extend a selection on it.
- A right drag shows DeskSpace's drag image rather than the shell's, and each
  entry in the right-drop menu is greyed when the source cannot do it.
- The settings window's selection follows a change to the Windows accent
  color.
- DeskSpace no longer deletes a file named `deskspace.ico` beside its
  settings file.
- The settings file is written durably, so a crash or power cut right after a
  save cannot leave it empty.
- Animations step once per display refresh, so they no longer stutter; Burn's
  flames stay behind the windows in front of the space and follow a space that
  moves while it burns; Pixelate's last row and column are no longer pale; and
  an animation leaves no ghost of the window's shadow behind.
- Every scroll bar is dark in dark mode, and the settings highlight follows
  the window's rounded corners.
- The settings window no longer crashes on an empty text field.
- The settings and debug windows show DeskSpace's icon on the taskbar.
- Spaces follow an accent color change at once.
- Commands from an item's shell menu run where it was clicked.
- Ctrl+C, Ctrl+Break, and Exit no longer hang when a folder is watched.
- The Back button no longer folds or resizes a lens, and the mouse's back
  button finishes a rename before going back; Alt with Home, End, PageUp, or
  PageDown scrolls again.
- Fly and Bounce leave no empty outlined shadow box as they cross the screen's
  edge, and no bright line is left where a space was.
- Icons load for paths written with forward slashes, and the icon picker
  leaves out icons marked hidden or deprecated.
- The hover tip goes when a rename starts.
- `--new-space` starts DeskSpace when it is not running, and `--config`
  leaves the per-user registry entries alone.

## [0.2.4] - 2026-10-18

### Added

- Hiding and showing the spaces, folding one, a new space appearing (at
  startup too, one after another), deleting one, and exiting DeskSpace are
  animated, a roll by default. Settings > Animations has a page each for
  Startup, Delete, and Fold. Among the effects, Burn burns the space up like
  a sheet of paper, with flames licking up around its frame. Settings >
  Animations picks the effect (roll, fade, pixelate, gradient, dissolve, fly,
  CRT, or burn) and its speed, and DeskSpace follows Windows' "Animation
  effects" switch.
- "Install updates automatically" in Settings > General: the installed version
  downloads a new release in the background and installs it after you have
  been away for 10 minutes, or when you choose "Restart to update" in the tray
  menu. Off by default. If an update cannot be installed, DeskSpace starts
  again on the current version and tells you why.
- "Create shortcuts here" in the menu a right drag shows on a space, as in
  Explorer: the files stay where they are and the space gets a shortcut to
  each.
- A zoom pop-up at the top of the screen shows the icon size as a percentage,
  with zoom out, zoom in, and Reset. Ctrl+Plus, Ctrl+Minus, and Ctrl+0 zoom
  as well as Ctrl+wheel.
- With the desktop takeover on, dropping something on the desktop (a file, a
  Start or taskbar app, or an item from a space) opens a new space holding it.
- With the desktop takeover on, right-clicking an empty spot of the desktop
  shows New space, DeskSpace settings, and Hide/Show spaces above Explorer's
  own desktop menu. The Menu key and Shift+F10 open it too.
- DeskSpace tells you once when it cannot save its settings, for example when
  the config file is read-only, instead of losing changes silently.

### Changed

- "Roll up" is now called "Fold" (and "Roll down" "Unfold") in the space
  menu, so it no longer sounds like hiding. Nothing else changes.
- A new space opens beside the row of spaces at the top of the monitor,
  with the same gap as the others, instead of on top of whatever is under the
  pointer.
- Under "Match Explorer's display", Ctrl+wheel changes the desktop's own icon
  size, as it does on the desktop, and spaces follow it.
- Changing the icon size keeps every space's size and its title bar; use
  "Fit to contents" to fit a space to its items.

### Fixed

- Turning on "Check for updates automatically" now takes effect at once
  instead of after a restart.
- Installing an update shuts DeskSpace down cleanly first, so the desktop
  icons are restored and the settings saved before the installer runs.
- With the desktop takeover on, a space could slip under the desktop layer
  after Show desktop or a task switch and stop taking clicks and drops.
- The takeover desktop's icons follow an icon-size change.
- Sorting or arranging a space that another space overlaps lays its icons on
  its own grid.
- Ctrl+wheel, Ctrl+click, and Shift+click in a space see the Ctrl and Shift
  keys, so they no longer act as a plain scroll or click.
- The update controls are greyed out in builds that cannot check for updates.
- The release now publishes its update feed as `latest.json`, the name the
  updater reads.
- The settings window fails to build loudly instead of silently skipping a
  page that cannot be created.

## [0.2.3] - 2026-10-14

### Added

- A right-button drag of an item starts a shell drag, and a right drag onto a
  space opens a menu to move, copy, or just show the files.
- "Add files…" in the space menu moves files you pick into the space.
- "Paste shortcut" in the New shortcut submenu adds a shortcut to what you
  copied in Explorer.

### Fixed

- The desktop takeover hides every desktop icon list view, not only a direct
  child of the desktop window.

## [0.2.2] - 2026-10-14

### Added

- A per-space Shortcuts page in Settings, with a preview of the space.
- A New shortcut submenu with an installed-apps picker (Store apps included)
  and custom shortcuts to any file, folder, program, or web address.
- Apps dragged from the Start menu or the taskbar, and other drags that carry
  no file, become shortcuts.

### Changed

- The item menu no longer has "Remove from space": Delete sends the item to
  the Recycle Bin, and dragging it onto the desktop takes it out of the space.

### Fixed

- Every drag a space sees is logged, to diagnose drag sources.

## [0.2.1] - 2026-10-13

### Added

- In-app update checking and installation, on demand or about once a day when
  turned on in Settings.

### Fixed

- The release binaries run without a console window.

## [0.2.0] - 2026-10-13

The first public release (preceded by `0.2.0-alpha.1` the same day).

### Added

- Spaces: movable, resizable, lockable boxes for desktop icons, with title
  bars, roll-up, translucent blurred backgrounds, and rounded corners.
- Real files: dropping into a space moves the file into a private store, and
  items move between spaces without being duplicated.
- Explorer-like item controls: selection, drag and drop, cut, copy, paste,
  delete to the Recycle Bin, rename in place, and hover details.
- The optional desktop takeover, with `deskspace-watchdog` restoring the
  desktop icons if DeskSpace crashes.
- Shared themes with per-space overrides.
- A tray icon, context menus, keyboard shortcuts, global hotkeys, and a
  settings window with live preview.
- A portable zip and an NSIS installer.

[Unreleased]: https://github.com/generalchad/Plinth/compare/v0.6.0-rc.1...HEAD
[0.6.0-rc.1]: https://github.com/generalchad/Plinth/compare/v0.5.1...v0.6.0-rc.1
[0.5.1]: https://github.com/generalchad/Plinth/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/generalchad/Plinth/compare/v0.4.2...v0.5.0
[0.4.2]: https://github.com/generalchad/Plinth/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/generalchad/DeskSpace/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/generalchad/DeskSpace/compare/v0.3.2...v0.4.0
[0.3.2]: https://github.com/generalchad/DeskSpace/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/generalchad/DeskSpace/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/generalchad/DeskSpace/compare/v0.2.4...v0.3.0
[0.2.4]: https://github.com/generalchad/DeskSpace/compare/v0.2.3...v0.2.4
[0.2.3]: https://github.com/generalchad/DeskSpace/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/generalchad/DeskSpace/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/generalchad/DeskSpace/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/generalchad/DeskSpace/releases/tag/v0.2.0
