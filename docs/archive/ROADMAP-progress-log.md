# Verification history

[Section V of TASKS](../TASKS.md#v-human-test-compendium) lists what still
needs checking. Append dated partial passes here with the environment,
what passed and what remains. The commit that closes a row records the
full pass.

See the [changelog](../../CHANGELOG.md) for releases. The original milestone
history is available with
`git show 906d80d1:docs/archive/ROADMAP-progress-log.md`.

## Checks

### 2026-10-11 — Show Desktop

On Windows 11 build 26300, Show Desktop left the spaces visible and
minimized a normal window in the same run. The check covered top-level,
always-on-top, takeover, takeover-layer and both hosted placements.
An isolated window-style test confirmed the behavior.

### 2026-10-16: on-screen confirmations recorded in CONTEXT.md

Moved verbatim from `docs/CONTEXT.md` section 2 ("Verification").
Later confirmations are recorded where their `TASKS.md` section V row is
deleted (the commit says so).

Checked on screen (Windows 11 build 26300): the blur, corners, space
content, and settings layout; inline rename, in-space rearranging, the
Delete key, per-space appearance, sort, grid and label settings, and
cross-space moves (2026-10-03); a multi-item drag out (2026-10-10); the
desktop layer's item interaction (`--takeover-layer`) and the takeover
(`--takeover`: icons hide, return on exit, re-hide after an Explorer
restart, and come back after a kill through the watchdog; 2026-10-11);
inline-rename Shift/Caps, the whole-column and whole-row resize fit, the
resize dead zone, "Fit to contents" in the settings window, and the
accent-colored check boxes (2026-10-12); F-53's New shortcut (2026-10-13).

### 2026-10-16: partial passes recorded in TASKS.md section V

Moved from the section V rows, which now list only what is left to check.

- F9: the on state (resized spaces fit to whole columns and rows) passed 2026-10-12.
- H5, H4 (F-46): the highlight outline is visible on Acrylic.
- Mouse modifiers: Ctrl+wheel reaching a space with Ctrl set was confirmed from a log on 2026-10-16.
- F13 (F-25): the default preset with takeover on (the layer's icons resize and re-space with the spaces, both ways) passed 2026-10-16.
- F-57 zoom pop-up: passed 2026-10-16 at 100 % in dark mode on Acrylic: Ctrl+wheel, the buttons, Ctrl+Plus/Minus/0, the hide timer and hover hold, and no focus steal.
- F15: passed 2026-10-16: zooming keeps a never-resized space's size, re-flows its icons, and leaves its title bar and title text alone.

### 2026-10-21: the desktop layer is never topmost

- `fix: never make the desktop layer topmost` passed on screen: with
  takeover on and `./scripts/dev.ps1 -OnTop`, the layer spanning both
  monitors stayed behind other windows, the spaces sat on top, and other
  apps took clicks (maintainer; the window styles of the running instance,
  read with `GetWindowLongW`, showed only the spaces as `WS_EX_TOPMOST`).

### 2026-10-27: drawn shadows, the structure (O2)

`scripts/onscreen/shadows.ps1` passed here on the composition path (Windows
11, "Transparency effects" on): Acrylic, Blur, Solid, and Clear at radii 0,
4, 8, and 16, with exactly one visible `DeskSpaceShadow` per space that
should cast one; each directly below its space; each with `ShadowLook::rect`
at the space's DPI, including a space with its own `shadow_size` of 40
beside the global 16; each layered, click-through, never activated, and a
tool window; and the bands beside and below each space reach the backdrop.
The desktop layer cast none, and `show_shadow = false` cast none. Not
covered: the desktop-hosted placement (this session had no desktop host),
the pixels (O3), animations, the Settings preview, the debug toggles,
Windows 10, and 150 %.

### 2026-10-27: drawn shadows, the pixels (O3)

`scripts/onscreen/shadows.ps1 -Pixels` passed here at 125 % on the
composition path. Over a white backdrop, against two 300 px Solid spaces
per run: the alpha beside a space is half the `shadow_opacity` setting and
below it three quarters (within 0.09 and 0.10), nothing outside the space
is darker than the setting, both falloff lines only fall and reach 0 at the
shadow's edge, a 16 px corner's diagonal reads 0.008 where a square one
reads 0.035, opacity 0 hides the shadow window and leaves the backdrop
white, and a Solid space's centre is its tint. The harness's backdrop is
now topmost and is created before the spaces (Start-DeskSpace
-BackdropColor), so another application cannot show through where a shadow
is measured; its window procedure moved into C# so a second run in the same
PowerShell session does not re-register the class with a collected
delegate. Not covered: 100 % and 150 %, Acrylic and Blur as a backdrop,
Windows 10, transparency off, the animations, the Settings preview, the
debug toggles, and the desktop-hosted placement.

The run also showed that `shadow_opacity` is the black's own alpha, not the
darkest pixel: the blur leaves the peak at about three quarters of it below
the space and half beside it. The maintainer chose on 2026-10-27 to keep
that look; the theme field's comment and D15 now say so.

### 2026-11-04: settings text on build 26300

On the installed 0.3.0-alpha.1 build (`a2e51c0`), at 100 % in dark and
light mode: the settings window opened on Global, on a plain space, and on
a lens, and stayed up; the rail, scopes, and header labels and the button
text drew as before, and the lens's Folder note showed its path. Not
covered: 150 %.

### 2026-11-04: W2, a lens follows its folder

On a hand-made lens over `C:\Temp\lens-test` with a custom title, at
100 %: creating and deleting files in the folder showed in the lens at
once. Renaming the folder on the same volume was followed, with the
"Folder moved:" notice and every item kept, and the title did not change,
which is what a custom title does (D19; W45 owns the title-following
check). The row's "the lens empties, and fills again when renamed back"
predated D19, so the row is gone and W5 now makes its folder unavailable
by deleting or moving it.

### 2026-11-04: W3b, files into a lens

On a hand-made lens over `C:\Temp\lens-test` with two spaces, from
Explorer and from a normal space: a move landed in the folder and left
the space; a clashing drop showed the shell's Replace or Skip; Ctrl+Z in
Explorer put the file back (the first attempt failed only because the
lens folder's rename sat on top of Explorer's undo stack); a right drop
with "Copy here" kept the original; "Add files…" moved its file into the
folder; and a clashing drop on a normal space became " (2)" with no
dialog. The right drop's clash exposed P46 on the way: the shell's
Replace or Skip window opened behind the editor and looked like a hang.

### 2026-11-04: W5, an unavailable lens

Deleting the lens's folder to the Recycle Bin showed "Folder not
available" and the path, centered and faded, with its items gone; restore
from the Recycle Bin brought every item back within 5 s. Not covered: the
long-path wrap inside the lens, which needs a deeper path than this
session's `C:\Temp\lens-test`.

### 2026-11-04: W6, the lens menu

On a hand-made lens: Open folder opened its folder; Change folder… moved
the lens to another folder and kept it after the storage folder was
refused with a message; Sort by had Explorer's four keys, both
directions, and Folders first, checked the current pair, and reordered at
once; Show hidden files applied at once; a normal space's Sort by looked
the same and sorted once. After a restart the lens came back sorted by
Type, descending, folders first, with hidden files shown, and the saved
config held the same values.

### 2026-11-05: G7, G8, the scrolling settings header

The maintainer reported the section V row passing in full, so the row is
gone: a long name pauses, scrolls to its end, pauses, and returns;
hovering shows the full name; a short name neither moves nor tips;
renaming, a DPI move, and minimize/restore stop or restart it as asked;
with "Animation effects" off it ellipsizes and still tips; and the frame
clock is idle during the pauses.

### 2026-11-07: P35, an unreadable config, scripted part

An agent ran a debug build on a scratch config it held open with no
sharing, without `dev.ps1` and with no other DeskSpace running. A visible
dialog titled "DeskSpace did not start" was the process's only window
besides its console; closing it ended the process with exit code 1, and
the config's bytes were unchanged with no `.bak` beside it. Its wording,
whether it opens in front, and the normal start once the handle closes
stay in section V's row.

### 2026-11-15: Z5a, lens files

The maintainer ran Z5a on Windows 11 (build 26300), 100 %, Transparency
effects on, two monitors, takeover on, with a debug build of `ffa592e`
(v0.3.0 plus later fixes) on a `dev.ps1` scratch config and a hand-made
lens over a throwaway folder. Passed and deleted from section V:

- W7: "New lens…" from a space's menu, the tray, and the taken-over
  desktop's menu each asked for a folder and opened a lens titled with the
  folder's name beside the top row, filled at once; Cancel and the storage
  folder (refused with a message) created nothing.
- W3c, all but its cursor: a Shift-drag onto a lens moved nothing; the
  right-drop menu greyed "Show here without moving" on a lens; on a normal
  space Shift kept the file in place and every right-drop entry was
  enabled. The cursor showed "move", not "no": P54.
- W3d: a lens item dragged onto a normal space left the folder and was
  listed by the space; deleting that space put it on the desktop, not
  back in the folder. It works as specified, but the maintainer then
  decided against the design: C21.
- W3e: Explorer's copy and cut pasted onto a lens copied and moved into
  its folder; an item cut from a normal space moved into the folder; a
  paste on a normal space worked as before.
- W3f: a Start app, "Paste shortcut", and the custom shortcut dialog each
  made a working shortcut in a lens's folder; a Start app on a normal
  space still made a shortcut.
- W3g: Delete on a lens item and the Shortcuts page's X (which named the
  Recycle Bin) both recycled the file.
- P20: a lens item renamed, undone, and redone stayed selected.
- W46: clearing a lens's nickname showed the folder's name, or the full
  path or the folder's name under Global's "Show as" of Full path and
  Custom; Ctrl+Z restored the nickname; clearing a normal space's title
  or a lens already on its folder's name changed nothing.
- W25: started with its share (`\\MINAS-MORGUL\Share`) unreachable, the
  other spaces drew and responded at once and the lens said "Folder not
  available"; Change folder… to a junction into the store was refused
  with a message; a lens hand-edited to that junction showed "Folder not
  available" and listed nothing. Disconnecting the share while DeskSpace
  ran hung it: P52.
- W45 at 100 %: a renamed folder was followed within 5 s with its items,
  its title, and the "Folder moved:" bar (readable on Acrylic, Blur,
  Solid, and Clear); Ctrl+Z pointed it back (unavailable); a move on the
  same drive was followed, one to another drive showed unavailable and
  never the Recycle Bin; a renamed browsed subfolder returned the lens to
  its folder with no bar; a root renamed while browsed two levels down was
  followed and the browse dropped, and Ctrl+Z pointed it back. The 150 %
  part stays in section V. The maintainer asked for the bar as plain
  text: C23.

### 2026-12-11: N5c, verbs to a running instance, agent part

An agent ran a debug build of the N5c change on a scratch config, started
`--hidden --no-icons`, with no other DeskSpace running. Second launches of
`--verb new-space`, `--new-space`, `--show`, and a plain launch each exited
0 within about 50 ms (the first, a cold start, in 555 ms), and the running
instance logged each verb; the config then held the seeded space and two
new ones, and no second process stayed. `--verb nope` and `--verb show
extra` exited 1, logging "unknown verb `nope`; the verbs are show,
new-space" and "wrong number of arguments; usage: show". The desktop
entries, a shortcut, a PowerShell script, and starting with none running
stay in section V's row.

### 2026-12-11: C57c, settings verbs, agent part

An agent ran a debug build of the C57c change on a scratch config (icon
downloads declined), started `--hidden --no-icons`. From the scratch folder,
`--verb export-settings exported` exited 0 and wrote
`exported.deskspace-settings.toml`. With that file edited to turn on Start
hidden and Start with Windows, `--verb import-settings
exported.deskspace-settings.toml` exited 0; the config then had
`start_hidden = true` and `start_with_windows = false`, a
`deskspace.toml.import-<millis>.bak` held the previous file, and the
instance logged the copy, the save, and "imported the settings". An import
of a missing file exited 1. The real config, the window-open path, a hotkey
in use, and starting with none running stay in section V's row.

### 2026-12-11: N5d, the hide verb, agent part

An agent started a debug build on a scratch config with Start hidden off,
as `--verb hide` with none running: it came up with no space window
visible. A second launch of `--verb show` exited 0 and the three spaces'
windows became visible; `--verb hide` then exited 0 and they were hidden
again, the instance logging each verb and the change. The animation, the
tray and desktop entries, and the real config stay in section V's row.

### 2026-12-11: N5d, the settings verb, agent part

An agent started a debug build on a scratch config, hidden. A second
launch of `--settings`, now sent as the `settings` verb, exited 0; the
instance logged the verb and its Settings window was visible. The desktop
entry, bringing an open window forward, and starting with Settings open
stay in section V's row.

### 2026-12-12: N5d, the apply-theme verb, agent part

An agent started a debug build on a scratch config, hidden, and sent
`--verb apply-theme` with the config crate's full reference theme, by a
relative path. The launch exited 0, the instance logged the verb, saved
the configuration, and logged "applied a theme"; the saved config then
held the theme's dark mode, solid backdrop, corner radius 16, gap 4, and
padding 20, with `ui_mode` still `system`. A missing theme file exited 1,
naming the path. The on-screen look, the window-open path, and starting
with none running stay in section V's row.

### 2026-12-20: desktop lock (D57), first look by the maintainer

`Win+Alt+L` is not used by anything else on the maintainer's machine. A file
dropped from Explorer on a locked space showed the "no" pointer and stayed
where it was. The lock sat clear of the titles seen so far; its row stays in
section V. Unlocking opened the filter with type to filter on, which is
fixed and waits for a second look.
