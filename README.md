<div align="center">
  <img src="docs/media/logo.png" width="84" height="84" alt="Plinth logo">
  <h1>Plinth</h1>
  <p><strong>Native desktop spaces, live folder lenses, multi-page layouts, and instant search — right on your Windows desktop.</strong></p>
  <p>
    <a href="LICENSE"><img alt="License: Apache 2.0" src="https://img.shields.io/badge/license-Apache%202.0-236548?style=flat-square"></a>
    <a href="https://github.com/generalchad/Plinth/releases"><img alt="Latest release" src="https://img.shields.io/github/v/release/generalchad/Plinth?include_prereleases&amp;style=flat-square&amp;label=release&amp;color=4154ab"></a>
    <img alt="Platform: Windows 10 and 11, x64 and ARM64" src="https://img.shields.io/badge/platform-Windows%2010%20%2F%2011%20x64%20%26%20ARM64-0067b8?style=flat-square">
    <img alt="Offline and zero telemetry" src="https://img.shields.io/badge/telemetry-none%20%C2%B7%20offline--first-2d6a4f?style=flat-square">
  </p>
  <p>
    <a href="#download-for-windows"><strong>Download for Windows</strong></a> ·
    <a href="#key-features">Features</a> ·
    <a href="#pages-overview-and-keyboard-flow">Pages &amp; Overview</a> ·
    <a href="#animations">Animations</a> ·
    <a href="#theme-showcase">Themes</a> ·
    <a href="#workplace-deployment">Enterprise</a> ·
    <a href="#usage--shortcuts">Shortcuts</a> ·
    <a href="#build-from-source">Build</a>
  </p>
  <!-- Hero media slot. Keep the light and dark captures at the same aspect ratio. -->
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/plinth-dark.png">
    <img src="docs/media/plinth-light.png" width="100%" alt="Plinth on Windows with Apps and Quick access spaces beside a live project folder with tabs for documents and recent files">
  </picture>
</div>

<br>

**Plinth** *(formerly DeskSpace)* is a free, open-source desktop organizer for Windows 10 and 11 written in native Rust on Win32, Direct2D, and DirectWrite — no browser engine, no background runtime, no account, and zero telemetry.

| | |
| --- | --- |
| **Native & tiny** | `plinth.exe` is ~6 MB with GPU-accelerated Direct2D rendering and a sub-1 MB watchdog that restores Explorer icons automatically if anything ever stops unexpectedly. |
| **Spaces & live lenses** | Group shortcuts into movable **spaces**, or pin live **lenses** directly to real folders with Explorer views, clickable breadcrumbs, filter tabs, and indexed folder sizes. |
| **Pages, overview & keyboard flow** | Switch named desktop pages per monitor, drag miniature spaces across monitors in the interactive **Desktop overview map**, search everything with **Find anything**, or navigate entirely by keyboard. |
| **Personal to enterprise** | Run portable from a USB drive, restyle your desktop from Windows 95 to Windows 11 Acrylic, or deploy silently across shared PCs with the machine-wide x64 MSI, ADMX policies, and layout templates. |

---

## Key Features

### Spaces that fold, snap, stack, and fade

Double-click a title bar to fold any space down to its header, or shrink folded spaces into compact pills that unfold on hover and tuck back away when you move on (**Settings → All spaces → Folding**).

<table>
  <tr>
    <td width="50%"><img src="docs/media/fold.gif" alt="Three spaces: Apps, Quick access, and a Projects folder in Details view. The Projects and Apps spaces roll up to their title bars and roll back down."></td>
    <td width="50%"><img src="docs/media/fold-hover.gif" alt="Three compact pills along the top of the desktop. Pointing at each one unfolds it to show apps, photo thumbnails, and recent documents, then it folds away."></td>
  </tr>
  <tr>
    <td align="center"><strong>Double-click to fold</strong></td>
    <td align="center"><strong>Compact hover pills</strong></td>
  </tr>
</table>

Drag a space by its title bar and resize it from any edge — neighbors snap cleanly with live pixel measuring guides (hold `Alt` to place freely). Drop one title bar onto another to stack spaces as tabs, `Ctrl`+click (or drag a marquee) to move, lock, fold, or delete multiple spaces together, or right-drag on empty desktop space to draw a new space or lens right where you want it. Shake an unlocked title bar side to side to tidy its icons, use the **Arrange** submenu to snap/fold/unfold all spaces in one **Undo**, or toggle **Pause desktop takeover** from the tray whenever you want Explorer's icons back temporarily.

<table>
  <tr>
    <td width="50%"><img src="docs/media/snap.gif" alt="A Projects space is dragged beside Apps and snaps level with it while a guide reads 32 px, then Quick access snaps under Apps."></td>
    <td width="50%"><img src="docs/media/tabs.gif" alt="Documents and Pictures are dragged onto the Projects title bar and become tabs of one space."></td>
  </tr>
  <tr>
    <td align="center"><strong>Snap with measuring guides</strong></td>
    <td align="center"><strong>Stack spaces as tabs</strong></td>
  </tr>
</table>

Keep your wallpaper front and center with **Inactive opacity** (under **Settings → All spaces → Background**) and **Title bar visibility** (**Always**, **On hover**, or **Hidden**, plus **Left**, **Center**, or **Right** title alignment). Dimmed spaces stay out of the way until you glide over or focus them, then fade smoothly back to full clarity and reveal their title bar.

<p align="center">
  <img src="docs/media/hover-fade.gif" width="760" alt="Three spaces dimmed over a vivid wallpaper smoothly illuminate to full opacity and reveal their title bars as the pointer glides across Apps, Developer, and Tools.">
</p>

---

### Live lenses, filtering, smooth zoom, and item glide

Point a **lens** at Downloads, a project folder, or any directory. It updates live as files arrive and leave, highlights newly arrived files with a subtle dot, opens subfolders in place with clickable (and drop-friendly!) `Workspace › Design › Mockups` breadcrumbs, and goes back with `Backspace`.

Press `Ctrl+F` in any space or lens to filter as you type (`Esc` clears, second `Esc` closes), or `Ctrl` + mouse wheel to glide seamlessly across icon sizes and Explorer's views (**Large icons**, **Small icons**, **List**, **Details**, **Tiles**, **Content**, and `Ctrl+Shift+1`–`8`). When Everything 1.5 is running, lenses also show indexed folder sizes in Details, Tiles, and Content without ever scanning subfolders on disk.

<table>
  <tr>
    <td width="50%"><img src="docs/media/filter.gif" alt="A Downloads lens with sixteen files. Typing jpg leaves four pictures, and typing pdf leaves two PDFs. Pressing Esc brings every file back."></td>
    <td width="50%"><img src="docs/media/zoom.gif" alt="Ctrl and the mouse wheel zoom a Projects lens from large icons down to small icons, then through List, Details, Tiles, and Content views."></td>
  </tr>
  <tr>
    <td align="center"><strong>Instant inline <code>Ctrl+F</code> filtering</strong></td>
    <td align="center"><strong>Smooth zoom across every Explorer view</strong></td>
  </tr>
</table>

Normal spaces also support non-destructive **Show only** and **Hide** wildcard filters (under **Settings → Items** — hiding unmatched shortcuts from view without moving or deleting them), custom **Icon tint** (monochrome shades of your color or your wallpaper), and **Wallpaper-tinted backgrounds**.

<p align="center">
  <img src="docs/media/v06-highlights.png" width="100%" alt="Three side-by-side spaces: a normal space with an active wildcard filter and magnifier title badge, a monochrome cyan icon-tinted space, and a folder lens showing Workspace > Design > Mockups clickable breadcrumbs with thumbnails.">
</p>

Sorting, running **Arrange**, shaking to tidy, or receiving live folder updates smoothly glides items into their new slots while respecting Windows' **Animation effects** setting:

<p align="center">
  <img src="docs/media/item-glide.gif" width="760" alt="A Projects folder lens in Details view sorting by Type and Name as file and folder rows smoothly glide into their new order.">
</p>

---

### Pages, overview, and keyboard flow

#### Multi-page desktop layouts

Keep separate layouts — such as **Work**, **Tools**, and **Media** — on each monitor without duplicating or moving a single file on disk. Manage pages in **Settings → Plinth → Pages**, pin shared spaces across every page (**Position → Pin to all pages**), and switch with the floating bottom-center switcher bar, tray menu, hotkeys, or optional empty-desktop swipe/tilt gestures using **Instant**, **Fade**, or **Fly** transitions.

<p align="center">
  <img src="docs/media/pages.gif" width="760" alt="A pinned space stays anchored on the left while desktop pages fly smoothly between Work, Tools, and Media with the floating bottom-center page switcher pill.">
</p>

#### Interactive Desktop overview map

Open the native Direct2D **Desktop overview** from the tray menu, any space's `Plinth` submenu, or a configurable global hotkey. View every connected monitor in true virtual-desktop proportions (plus a **Parked** strip for disconnected-monitor spaces), click page pills to switch pages live, drag unlocked miniature spaces within or across monitors in a single **Undo**, or jump straight to any space with a click or `Arrows`/`Tab` + `Enter`.

<table>
  <tr>
    <td width="50%"><img src="docs/media/overview-map.png" alt="Plinth's native Direct2D Desktop overview map displaying Display 1, Work/Tools/Media page pills, and miniature Apps, Quick access, Projects, and folded Archive spaces."></td>
    <td width="50%"><img src="docs/media/overview.gif" alt="Opening the Desktop overview overlay via hotkey, navigating across miniature spaces with the keyboard, and jumping directly to a space."></td>
  </tr>
  <tr>
    <td align="center"><strong>Full monitor &amp; page overview</strong></td>
    <td align="center"><strong>Live jump, switch &amp; rearrange</strong></td>
  </tr>
</table>

#### Find anything & cross-space keyboard navigation

Bind a global **Find anything** hotkey to search across every space, inactive tab, folded space, and loaded lens from above any app (`Enter` opens, `Shift+Enter` reveals and selects). Or drive your entire desktop without touching the mouse: bind **Focus desktop spaces**, cycle visible spaces and the taken-over desktop with `F6` / `Shift+F6`, switch tabs with `Ctrl+Tab`, jump spatially across monitors with `Ctrl+Shift+Arrows`, unfold a focused space with `Enter`, and press `Esc` twice to clear selection and release focus.

<table>
  <tr>
    <td width="50%"><img src="docs/media/find-anything.gif" alt="Find anything global search pop-up filtering live across spaces and lenses as 'plan' and 'calc' are typed."></td>
    <td width="50%"><img src="docs/media/keyboard-nav.gif" alt="Keyboard focus ring moving from Apps to Tools to a folded Utilities space via F6, then unfolding Utilities with Enter."></td>
  </tr>
  <tr>
    <td align="center"><strong>Global <code>Find anything</code> search</strong></td>
    <td align="center"><strong>Mouse-free cross-space keyboard navigation</strong></td>
  </tr>
</table>

---

### Collections, desktop cleanup, and auto-sort rules

- **Make a space from your apps (`New collection…`):** pick from ~100 curated offline collections across eight themes — discovering Start Menu apps plus installed **Steam**, **Epic Games Store**, and **GOG / GOG Galaxy** titles automatically, or open ready-made **Folders** lenses on Downloads, Documents, Pictures, Music, and Videos. Turn on **Suggest apps for a new space** in **Settings → All spaces → New spaces** to get suggestions as soon as you name a new space.
- **Organize your desktop (`Organize desktop…`):** clear loose files into Pictures, Documents (`Plinth Bin`), Music, and Videos with matching lenses. Compare four live layout previews before clicking **Apply** — nothing is deleted or overwritten, and one **Undo** puts everything back.
- **Automatic desktop rules (`Settings → Plinth → Rules`):** route incoming files like `Invoice-*.pdf` by wildcard, extension, or age into lenses or spaces (or mark exceptions **Leave on desktop**), even with desktop takeover off. Use **Run rules now** to preview and sort existing files with an automatic pre-run safety snapshot and single-step **Undo**.
- **Multi-step Undo history & Snapshots:** **Undo** in the tray and space menus lists recent changes so you can roll back several steps at once; export and restore full layout snapshots and settings backups anytime.

---

### Privacy mode and presentation guard

Blur icons and replace labels with clean bars before screen sharing or stepping away. Point at any masked space to reveal it momentarily, hide spaces completely from screen capture (`Exclude from screen capture`), double-click empty desktop space to **Quick-hide** (or auto-hide after idle), and turn on **Hide spaces while presenting** to step aside automatically during fullscreen apps and presentations.

<table>
  <tr>
    <td width="50%"><img src="docs/media/privacy.png" alt="Apps, Pictures, and Documents spaces with blurred icons and every name replaced by a gray bar."></td>
    <td width="50%"><img src="docs/media/privacy.gif" alt="The pointer moves over each masked space in turn, and only that space shows its names and icons."></td>
  </tr>
  <tr>
    <td align="center"><strong>Masked for screen sharing</strong></td>
    <td align="center"><strong>Point to reveal</strong></td>
  </tr>
</table>

---

## Animations

Customize how spaces appear and disappear, how deleted spaces exit, and how spaces fold (**Settings → All spaces → Animations**, globally or per space). On Windows 11 composition spaces, **Burn** renders GPU-accelerated DirectComposition flames, bloom, and rising heat haze above the burning edge. You can also drop declarative `.plinth-effect.toml` recipe files into the `effects` folder beside your settings file (examples ship in `assets/effects/`). All animations respect Windows' **Animation effects** preference and pace smoothly on high-refresh 120/144/240 Hz displays.

<table>
  <tr>
    <td align="center"><img src="docs/media/effect-roll.gif" width="260" alt="A space rolls up into its title bar and rolls back down."><br><strong>Roll</strong></td>
    <td align="center"><img src="docs/media/effect-fade.gif" width="260" alt="A space fades out and back in."><br><strong>Fade</strong></td>
    <td align="center"><img src="docs/media/effect-pixelate.gif" width="260" alt="A space breaks into coarse pixels and rebuilds."><br><strong>Pixelate</strong></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/media/effect-gradient.gif" width="260" alt="A soft gradient wipes the space away and back."><br><strong>Gradient</strong></td>
    <td align="center"><img src="docs/media/effect-dissolve.gif" width="260" alt="A space dissolves into scattered specks and reforms."><br><strong>Dissolve</strong></td>
    <td align="center"><img src="docs/media/effect-fly.gif" width="260" alt="A space slides down out of view and flies back up into place."><br><strong>Fly</strong></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/media/effect-crt.gif" width="260" alt="A space collapses to a bright line like an old CRT screen turning off, then on."><br><strong>CRT</strong></td>
    <td align="center"><img src="docs/media/effect-burn.gif" width="260" alt="A space burns away behind GPU-accelerated flames and rising heat haze on Windows 11, then burns back in."><br><strong>Burn</strong> *(GPU Win11)*</td>
    <td align="center"><img src="docs/media/effect-bounce.gif" width="260" alt="A space lifts away, then drops back in and settles with a bounce."><br><strong>Bounce</strong></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/media/effect-scroll.gif" width="260" alt="A space scrolls up into its header like a window blind."><br><strong>Scroll</strong></td>
    <td align="center"><img src="docs/media/effect-magic-lamp.gif" width="260" alt="A space bends and pours into a corner like a genie into its lamp, then flows back out."><br><strong>Magic lamp</strong></td>
    <td align="center"><img src="docs/media/effect-black-hole.gif" width="260" alt="A space spins into a black hole that shrinks to a point, then spins back out."><br><strong>Black hole</strong></td>
  </tr>
</table>

---

## Theme Showcase

Style every space at once from **All spaces** or give individual spaces their own distinct look. In **Settings**, press `Ctrl+F` to jump to any control by name, pair optional **Light theme** and **Dark theme** presets that follow Windows automatically, share full themes (`.plinth-theme.toml`) or colour-only schemes (`.plinth-colors.toml`), or apply any preset from a script with `--verb apply-theme`.

<p align="center">
  <img src="docs/media/settings-themes.png" width="760" alt="Plinth Settings window with Ctrl+F search, dark Mica chrome, Light and Dark theme pairs, wallpaper tinting, and the built-in OS-era and modern Themes dropdown open.">
</p>

### Built-in Windows era & modern presets

Plinth ships with **15 built-in themes** spanning Windows history and modern glass palettes — all selectable directly in **Settings → Theme & colors**:

![Windows Vista 2007 Aero Glass theme with translucent glass title bars and diagonal sheen across Workspace, Utilities, and Development spaces.](docs/media/theme-windows-vista.png)
<p align="center"><sub><strong>Windows Vista</strong> — 2007 Aero Glass with top highlight and diagonal sheen</sub></p>

![Windows XP Frutiger Aero theme with glossy blue gradient title bars and crisp borders across Workspace, Utilities, and Development spaces.](docs/media/theme-windows-xp.png)
<p align="center"><sub><strong>Windows XP (Frutiger Aero)</strong> — Glossy Luna gradient title bars and bright glass body</sub></p>

![Windows 95-98 classic theme with 3D beveled borders, solid blue title bars, and white sunken content wells.](docs/media/theme-windows-95.png)
<p align="center"><sub><strong>Windows 95–98</strong> — Classic 3D beveled frames and sunken content wells</sub></p>

![Obsidian Glass built-in theme with deep dark translucent Acrylic panels over the dark bloom wallpaper.](docs/media/theme-obsidian-glass.png)
<p align="center"><sub><strong>Obsidian Glass</strong> — Deep dark translucent Windows 11 Acrylic</sub></p>

![Nord Frost built-in theme with cool slate-blue glass panels.](docs/media/theme-nord-frost.png)
<p align="center"><sub><strong>Nord Frost</strong> — Arctic slate-blue frosted panels</sub></p>

![Catppuccin Mocha built-in theme with warm dark Mocha glass panels over a colorful wallpaper.](docs/media/theme-catppuccin-mocha.png)
<p align="center"><sub><strong>Catppuccin Mocha</strong> — Warm dark developer palette</sub></p>

![Matcha Mist built-in theme with soft sage-green light panels.](docs/media/theme-matcha-mist.png)
<p align="center"><sub><strong>Matcha Mist</strong> — Soft sage light theme</sub></p>

### Custom theme gallery

Mix backdrops (**Acrylic**, **Blur**, **Mica**, **Clear glass**, **Solid**), custom fonts, corner radii, borders, scroll bars, and shadows to build your own look:

![A pale frosted Basecamp space of apps beside six folded pills: Trail maps, Gear list, Permits, Photos, Weather, and Contacts.](docs/media/theme-glacier.png)

![A green-on-black terminal look in Cascadia Mono: a /usr/bin list of tools beside a ~/projects folder in Details view.](docs/media/theme-phosphor.png)

![Clear glass with magenta borders over a vivid wallpaper: Play, Make, and Talk spaces in Bahnschrift capitals.](docs/media/theme-neon.png)

![Three red spaces with dark title bars for Workspace, Utilities, and Development.](docs/media/plinth-crimson.png)

<details>
<summary><strong>Explore 12 more custom theme banners</strong> (Spectral Silver, Moonlight Black, Sakura, Cobalt, Gold, Amethyst, Paper, Ember, Aurora, Dusk, Lagoon, Copper)</summary>
<br>

![A light silver Acrylic look with Bahnschrift titles: Studio, Notes, and Web and mail spaces of app icons.](docs/media/theme-spectral-silver.png)

![Near-black Acrylic with pale blue text: a Launch space of developer tools beside a Documents folder in Details view.](docs/media/theme-moonlight-black.png)

![Soft pink Acrylic with Candara titles: a Pictures folder of photo thumbnails beside a Create space.](docs/media/theme-sakura.png)

![Deep blue panels with large icons: Work and System spaces.](docs/media/theme-cobalt.png)

![A gold reading list in Details view beside three folded spaces with pale gold headers.](docs/media/plinth-gold.png)

![Purple panels in Constantia: a Favorites list beside a lens with Projects, Documents, and Downloads tabs.](docs/media/theme-amethyst.png)

![Cream paper panels in Palatino: a Desk space beside a Manuscripts folder in Details view.](docs/media/theme-paper.png)

![Red and amber Blur in Rockwell: a Now playing music folder in Content view beside a Tools space.](docs/media/theme-ember.png)

![Clear teal glass in Trebuchet: an Everyday list of small icons beside a Music folder in Tiles view.](docs/media/theme-aurora.png)

![Warm rose-brown panels in Sitka: an Evening reading folder in Tiles view beside an Unwind space.](docs/media/theme-dusk.png)

![A translucent blue-green desktop with small app icons and a folder lens in Tiles view.](docs/media/plinth-lagoon.png)

![Dark copper panels in Book Antiqua: a Ledger folder sorted by size beside a Workshop space.](docs/media/theme-copper.png)

</details>

---

## Workplace Deployment

Plinth is built for managed workstations, classrooms, kiosks, and shared Windows fleets — completely offline with standard Windows administration primitives. See the full [Deployment Guide](docs/DEPLOYMENT.md) for step-by-step Intune, MECM/SCCM, and Group Policy setup.

| Capability | Details |
| --- | --- |
| **Machine-wide x64 MSI** | Stable x64 releases publish `plinth_<version>_x64_en-US.msi` (`packaging/wix/main.wxs`) installing into `C:\Program Files\Plinth` with `STARTWITHWINDOWS=1`, opt-in `DESKTOPSHORTCUT=0`, and automatic in-app self-update disable on Program Files / read-only roots. |
| **Group Policy & Intune ADMX** | Ship `packaging/policy/Plinth.admx` and `packaging/policy/en-US/Plinth.adml` to manage `HKLM\SOFTWARE\Policies\Plinth` with live reload, command-level locking, and `"Set by your organization"` indicators in Settings. |
| **Layout templates** | Deploy `.plinth-layout.toml` templates (including from read-only UNC shares with local cache fallback) using known-folder tokens (`{Documents}`, `{Downloads}`, `{OneDrive}`) and `Locked`, `Flexible`, or `Unlocked` enforcement modes. |
| **Shared-device cleanup** | Route loose desktop files on logon, by file age, or via `--verb clean-desktop` to an archive folder, space, lens, or policy-gated Recycle Bin — with dry-run reports, automatic pre-run snapshots, and single-step **Undo**. |

---

## Installation & Quick Start

### Download for Windows

On **Windows 10 or 11 (x64 or ARM64)**, open the [latest release](https://github.com/generalchad/Plinth/releases/latest) (or [all releases](https://github.com/generalchad/Plinth/releases) for pre-releases) and choose the package for your PC under **Assets**:

- **Per-user installer:** Run `x64-setup.exe` (Intel/AMD) or `arm64-setup.exe` (Windows on ARM64), then open Plinth from Start. Installs into `%LocalAppData%\Plinth.App` (separate from your config and stored shortcuts) with optional opt-in updates.
- **Enterprise MSI:** Stable x64 releases also include a machine-wide WiX MSI (`x64_en-US.msi` + `.sha256`) for silent Intune, SCCM, and Group Policy deployment; see the [Deployment Guide](docs/DEPLOYMENT.md).
- **Portable ZIP:** Extract `x86_64-pc-windows-msvc.zip` (x64) or `aarch64-pc-windows-msvc.zip` (ARM64) and run `plinth.exe` with `plinth-watchdog.exe` beside it. Place an empty `plinth.portable` file beside `plinth.exe` to keep settings, storage, icons, and packs beside the executable with zero registry writes.

Free code signing provided by [SignPath.io](https://signpath.io), certificate by
[SignPath Foundation](https://signpath.org) *(pending approval; releases are
currently unsigned, so Windows SmartScreen may warn on first launch)*. See the
[code signing policy](CODE_SIGNING_POLICY.md) and
[download verification guide](CODE_SIGNING_POLICY.md#verifying-a-download).

**Coming from DeskSpace?** DeskSpace was renamed Plinth in version 0.4.2. The
installer and DeskSpace's in-app update replace DeskSpace cleanly, copying your
existing settings and stored shortcuts non-destructively on first launch. See the
[changelog](CHANGELOG.md) for full release history.

### Set up your first desktop

On first launch, **Keep my layout** leaves your desktop icons in place, while
**Create starter layout** adds an empty **Apps** space and a live **Downloads**
lens (neither choice moves files). Starting with Windows and checking for
updates are separate opt-ins.

1. Right-click the tray icon and choose **New space** (or right-drag a lasso directly on empty desktop space). Right-click the title bar to **Rename** it.
2. Right-click inside the space and choose **New shortcut → From installed apps…**, or open **New collection…** from the tray menu to build themed app spaces in one click.
3. Choose **New lens…** from the tray menu and pick **Downloads** or any project folder. Right-click inside the lens to add **Filter tabs** such as Pictures or Documents.
4. Click in any space or lens, press `Ctrl+F`, and type part of a file name — use `↑` / `↓` and `Enter` to open it.

> [!IMPORTANT]
> **Where do dropped files go?** A normal **space** creates shortcuts to files and folders you drop on it and moves existing `.lnk` shortcut files into Plinth's managed storage. A **lens** mirrors a real folder live, so dropping files there moves them into that folder. Drag with the right mouse button anytime to choose **Move here**, **Copy here**, or **Create shortcuts here**.

On a fresh install, Plinth draws loose desktop icons outside your spaces. To
hand them back to Explorer temporarily, use **Pause desktop takeover** in the
tray menu; to turn it off permanently, clear **Take over the desktop** in
**Settings → Plinth → Desktop integration** and click **Apply**.

*Accessibility note:* If you use a screen reader, clear **Take over the desktop** so screen readers can continue reading Explorer's desktop icons (UI Automation support for spaces is tracked on the roadmap).

### Build from source

Plinth builds only on Windows.

**Prerequisites**

- Windows 10 or Windows 11 (x64 or ARM64)
- [Rust](https://rustup.rs/) (`rust-toolchain.toml` selects the pinned toolchain automatically)
- Visual Studio Build Tools with the **Desktop development with C++** workload and a Windows 10/11 SDK

```powershell
git clone https://github.com/generalchad/Plinth.git
cd Plinth
cargo build --release --locked -p plinth-app
.\target\release\plinth.exe
```

Pass `--config <path>` to try Plinth with a throwaway profile without touching
your real settings, storage, or Windows startup entries.

---

## Usage & Shortcuts

| Action | Result |
| --- | --- |
| Double-click a title bar | Fold or unfold a space. |
| Drag a title bar onto another | Stack spaces into one tabbed group. |
| Drag a space (hold `Alt` to disable snap) | Move with snapping and measuring guides. `Ctrl`+click titles to drag several spaces together. |
| Right-drag on empty desktop | Draw a lasso to create a space or lens right there (or gather enclosed icons). |
| Double-click empty desktop | Toggle **Quick-hide** for spaces and loose desktop icons. |
| `Ctrl` + mouse wheel in a space | Zoom icons smoothly and step through Explorer views. |
| `Ctrl+Shift+1` – `Ctrl+Shift+8` | Jump straight to Large icons, Medium icons, Small icons, List, Details, Tiles, or Content. |
| `Ctrl+F` in a space or lens | Open the inline filter bar (`↑`/`↓` + `Enter` opens; `Esc` clears, second `Esc` closes). |
| `F6` / `Shift+F6` | Cycle keyboard focus across visible spaces and the taken-over desktop layer. |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Switch tabs in a grouped or paginated space (or cycle spaces when ungrouped). |
| `Ctrl+Shift+Arrows` | Jump keyboard focus spatially to the nearest space in that direction across monitors. |
| `Enter` on a folded focused space | Unfold it (two-step `Esc` clears item selection, then releases space focus). |
| Double-click a folder in a lens / `Backspace` | Browse into subfolders / return to parent (or click any breadcrumb segment). |
| `Ctrl+A`, `Ctrl+C`, `Ctrl+X`, `Ctrl+V` | Select all, copy, cut, and paste items (or text inside rename / filter boxes). |
| `Delete` / `Shift+Delete` | Move selection to Recycle Bin / delete permanently. |
| `F2` / `Alt+Enter` / `F5` | Rename item or space / open Properties or Settings / refresh all spaces. |
| `Ctrl+Z` / `Ctrl+Y` | Undo or redo layout and file changes (tray **Undo** menu rolls back multiple steps at once). |

Scripts and automation can drive a running Plinth instance with `--verb` (starting Plinth first if needed):

```powershell
plinth.exe --verb new-space
plinth.exe --verb apply-theme "Windows Vista"
plinth.exe --verb apply-theme .\sunset.plinth-theme.toml
plinth.exe --verb apply-layout .\workstation.plinth-layout.toml
plinth.exe --verb export-settings .\backup.plinth-settings.toml
plinth.exe --verb clean-desktop
```

Run `plinth.exe --help` to list every CLI option and verb.

---

## Architecture & Tech Stack

Plinth is a Windows-only Rust workspace (edition 2024) built on the
[`windows`](https://crates.io/crates/windows) crate, Direct2D, DirectWrite, and
DirectComposition. When you move or edit a space, [`plinth-app`](crates/plinth-app)
turns the gesture into a `Command`, [`plinth-core`](crates/plinth-core) applies it
to the pure desktop model and computes the layout, and
[`plinth-platform`](crates/plinth-platform) renders the updated scene.

| Crate | Role |
| --- | --- |
| [`plinth-core`](crates/plinth-core) | Pure desktop model, layout, themes, pages, rules, overview math, and commands — zero Windows calls, fully unit-tested. |
| [`plinth-config`](crates/plinth-config) | Versioned TOML config, schema migrations, theme/color/effect/layout packs, snapshots, and workplace policies. |
| [`plinth-platform`](crates/plinth-platform) | Win32, DWM, Direct2D/DirectComposition rendering, shell integration, and native UI. The only crate allowing `unsafe`. |
| [`plinth-update`](crates/plinth-update) | Opt-in multi-architecture update checks, minisign verification, and managed-root self-update guards. |
| [`plinth-app`](crates/plinth-app) | `plinth.exe` and `plinth-watchdog.exe`: event loop, menus, Settings, CLI verbs, and workspace guard tests. |

The [architecture guide](docs/CONTEXT.md#3-architecture) traces an event from
input to screen, and [engineering rules](docs/ENGINEERING.md) document the
invariants every contribution keeps.

---

## Contributing & License

[Report a bug or suggest a feature](https://github.com/generalchad/Plinth/issues/new/choose).
For code contributions, start with the [contributing guide](CONTRIBUTING.md), pick an
[open task](docs/TASKS.md), and read the [engineering rules](docs/ENGINEERING.md).
The [roadmap](docs/ROADMAP.md) tracks milestones and locked design decisions.

Please follow the [Code of Conduct](CODE_OF_CONDUCT.md) and
[report security issues privately](SECURITY.md).

Copyright © 2026–2027 Timothy W. Brown. Plinth is licensed under the
[Apache License 2.0](LICENSE). See [NOTICE](NOTICE) for attribution.
