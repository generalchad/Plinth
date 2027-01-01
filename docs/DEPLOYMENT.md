# Deploying Plinth in Managed Environments

An administrator guide for deploying and managing Plinth across work, lab, and
shared Windows 10/11 PCs using Microsoft Intune, Group Policy, layout
templates, and shared-device cleanup (ROADMAP `M10`, `D6`, `D48`).

Plinth runs fully offline with no account, cloud service, or telemetry. Every
managed feature — policies, templates, and desktop cleanup — uses standard
Windows primitives (`msiexec`, Group Policy registry keys, read-only UNC
shares, and scripting verbs).

## 1. Choosing a Package

Stable GitHub releases publish three Windows package formats:

| Package | Architecture | Install root | Best for | Self-update |
|---------|--------------|--------------|----------|-------------|
| `plinth_<ver>_x64_en-US.msi` | x64 (also runs on ARM64 via emulation) | `C:\Program Files\Plinth` | Intune, MECM/SCCM, Group Policy, shared PCs | Disabled automatically |
| `plinth_<ver>_<arch>-setup.exe` | x64, ARM64 | `%LocalAppData%\Plinth.App` | Per-user self-service installs | Opt-in in-app updates |
| `plinth-v<ver>-<triple>.zip` | x64, ARM64 | Any folder | Portable / USB / air-gapped testing | Notify only |

Key separation guarantees:

- **Install root vs. user data:** the MSI installs binaries into
  `%ProgramFiles%\Plinth`, completely separate from each user's configuration
  (`%AppData%\Plinth\Plinth\config`) and stored shortcuts
  (`%LocalAppData%\Plinth\Plinth\data`). Installing, upgrading, or uninstalling
  the MSI never deletes or overwrites user data.
- **Automatic self-update disable:** when Plinth runs from `%ProgramFiles%`,
  `%ProgramFiles(x86)%`, or any read-only install directory,
  `plinth_update::install_kind` classifies the copy as
  `InstallKind::ManagedReadOnly` and disables in-app self-updates
  automatically. Pair this with the `CheckForUpdates` policy (`0`) to suppress
  update checks completely.
- **Watchdog included:** `plinth-watchdog.exe` installs beside `plinth.exe` and
  restores Explorer's desktop icons automatically if Plinth exits unexpectedly.
- **Download verification:** check the matching `.sha256` file published beside
  each MSI and portable ZIP (and Authenticode signatures once signed per
  [`CODE_SIGNING_POLICY.md`](../CODE_SIGNING_POLICY.md)).

> **ARM64 note:** `cargo-packager` 0.11.8 bundles WiX 3.11, which builds x64
> MSIs only. On Windows 11 ARM64 devices, deploy either the x64 MSI (runs
> transparently under x64 emulation) or the native ARM64 NSIS installer /
> portable ZIP.

## 2. Silent MSI Deployment

The MSI template (`packaging/wix/main.wxs`) targets `InstallScope="perMachine"`
and supports standard Windows Installer silent switches and public properties.

### MSI Properties

| Property | Default | Effect |
|----------|---------|--------|
| `STARTWITHWINDOWS` | `1` | Writes `HKLM\Software\Microsoft\Windows\CurrentVersion\Run\Plinth` so Plinth starts for every user at sign-in (removed on uninstall). Pass `STARTWITHWINDOWS=0` to skip. |
| `DESKTOPSHORTCUT` | `0` | Leaves the Public Desktop clean by default. Pass `DESKTOPSHORTCUT=1` to create a shortcut on `C:\Users\Public\Desktop`. |
| `INSTALLDIR` | `C:\Program Files\Plinth` | Overrides the installation directory. Saved in `HKLM\Software\Timothy W. Brown\Plinth` (`InstallDir`) so silent upgrades preserve custom roots. |

### Command-Line Examples

```powershell
# Silent machine-wide install with all-users startup (default) and verbose log
msiexec /i plinth_0.5.1_x64_en-US.msi /qn /norestart /l*v "%TEMP%\plinth-install.log"

# Silent install without all-users auto-start
msiexec /i plinth_0.5.1_x64_en-US.msi /qn /norestart STARTWITHWINDOWS=0

# Silent install with a Public Desktop shortcut and custom install directory
msiexec /i plinth_0.5.1_x64_en-US.msi /qn /norestart DESKTOPSHORTCUT=1 INSTALLDIR="C:\Apps\Plinth"

# Silent upgrade over an earlier MSI version (MajorUpgrade replaces in place)
msiexec /i plinth_0.6.0_x64_en-US.msi /qn /norestart

# Silent uninstall (removes files, Start Menu shortcut, and HKLM Run entry; keeps user data)
msiexec /x plinth_0.5.1_x64_en-US.msi /qn /norestart
```

### Standard `msiexec` Exit Codes

| Exit code | Meaning |
|-----------|---------|
| `0` | Completed successfully. |
| `1641` | Completed successfully; installer initiated a restart. |
| `3010` | Completed successfully; restart required to finish replacing locked files (for example when `plinth.exe` stayed open during an upgrade). |
| `1602` | Installation cancelled. |
| `1603` | Fatal error during installation (inspect `/l*v` log). |
| `1618` | Another installation is already in progress; retry later. |
| `1619` | MSI package could not be opened (bad path or permissions). |

### Microsoft Intune (Win32 App or Line-of-Business MSI)

**Recommended: Win32 app (`.intunewin`)** — gives full control over MSI
properties, detection rules, return codes, and co-packaged layout templates:

1. Wrap `plinth_<ver>_x64_en-US.msi` with the Microsoft Win32 Content Prep Tool
   (`IntuneWinAppUtil.exe`).
2. **Install behavior:** `System`.
3. **Install command:**
   ```text
   msiexec /i plinth_0.5.1_x64_en-US.msi /qn /norestart STARTWITHWINDOWS=1
   ```
4. **Uninstall command:**
   ```text
   msiexec /x "{ProductCode-GUID}" /qn /norestart
   ```
   *(Or wrap a small uninstall script calling `msiexec /x` against the
   installed MSI product code found under
   `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall`.)*
5. **Detection rule (File):**
   - Path: `C:\Program Files\Plinth`
   - File: `plinth.exe`
   - Detection method: `String (version)` → `Greater than or equal to` → `0.5.1`
6. **Return codes:** keep Intune's defaults (`0` Success, `1707` Success,
   `3010` Soft reboot, `1641` Hard reboot, `1618` Retry).

**Alternative: Line-of-Business (LOB) MSI app** — upload the `.msi` directly
and supply command-line arguments such as `STARTWITHWINDOWS=1 /qn /norestart`
(Intune appends `/i` and detects by MSI ProductCode automatically).

> **Tip:** When deploying the MSI with `STARTWITHWINDOWS=1` (machine-wide
> `HKLM` Run key), also set the `StartWithWindows` Group Policy to `0`
> (Disabled) so users do not create a duplicate per-user `HKCU` Run entry.

## 3. Group Policy and Registry Policies (ADMX / ADML)

Plinth reads workplace policies read-only from:

- **Computer Configuration (higher precedence):** `HKLM\SOFTWARE\Policies\Plinth`
- **User Configuration (fallback per field):** `HKCU\SOFTWARE\Policies\Plinth`

`HKLM` wins over `HKCU` field by field. Policies are overlaid onto effective
runtime settings without ever writing policy values into a user's
`%AppData%\Plinth\Plinth\config\plinth.toml` — removing a policy restores the
user's own setting immediately. Settings rows controlled by policy appear
disabled with **"Set by your organization"**. Plinth reloads policies live
whenever Windows broadcasts a Group Policy refresh (`gpupdate` /
`WM_SETTINGCHANGE` `"Policy"`).

### Installing the ADMX / ADML Templates

The repository ships the complete Group Policy templates under
`packaging/policy/`:

- `packaging/policy/Plinth.admx`
- `packaging/policy/en-US/Plinth.adml`

Copy them to:

- **Active Directory Central Store (domain-wide):**
  - `\\<domain>\SYSVOL\<domain>\Policies\PolicyDefinitions\Plinth.admx`
  - `\\<domain>\SYSVOL\<domain>\Policies\PolicyDefinitions\en-US\Plinth.adml`
- **Local Group Policy (`gpedit.msc`, single PC):**
  - `C:\Windows\PolicyDefinitions\Plinth.admx`
  - `C:\Windows\PolicyDefinitions\en-US\Plinth.adml`
- **Microsoft Intune:** import `Plinth.admx` and `en-US/Plinth.adml` under
  **Devices → Configuration → Import ADMX**, then create a Settings Catalog /
  Imported Administrative Templates profile under **Administrative Templates →
  Plinth**.

### Policy Reference

The authoritative registry value names and types live in
`crates/plinth-config/src/policy.rs` (`POLICIES`) and are verified 1-to-1
against `packaging/policy/Plinth.admx`. Summary of common workplace controls:

| Registry value | Type | Recommended managed setting |
|----------------|------|-----------------------------|
| `CheckForUpdates` | `REG_DWORD` (`0`/`1`) | `0` — disables automatic and manual GitHub update checks. |
| `InstallUpdates` | `REG_DWORD` (`0`/`1`) | `0` — disables in-app automatic installs (already off on MSI installs). |
| `PreReleaseUpdates` | `REG_DWORD` (`0`/`1`) | `0` — keeps managed endpoints off pre-release feeds. |
| `IconDownloads` | `REG_SZ` (`ask` / `allowed` / `declined`) | `declined` — prevents online icon-pack downloads and prompts. |
| `TakeOverDesktop` | `REG_DWORD` (`0`/`1`) | `1` (or `0` for environments requiring Explorer's native desktop icons / screen readers). |
| `StartWithWindows` | `REG_DWORD` (`0`/`1`) | `0` when using MSI's `HKLM` Run entry; `1` for per-user installs. |
| `RulesEnabled` | `REG_DWORD` (`0`/`1`) | `1` or `0` to lock automatic desktop consolidation rules. |
| `LockSpaces` | `REG_DWORD` (`0`/`1`) | `1` on kiosks/shared PCs to lock all spaces and desktop layout. |
| `DisableSettings` | `REG_DWORD` (`0`/`1`) | `1` on locked-down workstations to close and block the Settings window. |
| `LayoutTemplatePath` | `REG_SZ` / `REG_EXPAND_SZ` | Local or read-only UNC path to a `.plinth-layout.toml` pack (max 1024 chars). |
| `LayoutTemplateMode` | `REG_SZ` (`locked` / `flexible` / `unlocked`) | Overrides the template file's own `mode`. |
| `AllowCleanupRecycleBin` | `REG_DWORD` (`0`/`1`) | `1` only when shared-device cleanup is permitted to move matched files to the Recycle Bin. |

### PowerShell Registry Configuration Example (Intune Remediation / Script)

```powershell
$key = 'HKLM:\SOFTWARE\Policies\Plinth'
New-Item -Path $key -Force | Out-Null
New-ItemProperty -Path $key -Name 'CheckForUpdates' -PropertyType DWord -Value 0 -Force | Out-Null
New-ItemProperty -Path $key -Name 'InstallUpdates' -PropertyType DWord -Value 0 -Force | Out-Null
New-ItemProperty -Path $key -Name 'IconDownloads' -PropertyType String -Value 'declined' -Force | Out-Null
New-ItemProperty -Path $key -Name 'StartWithWindows' -PropertyType DWord -Value 0 -Force | Out-Null
New-ItemProperty -Path $key -Name 'LayoutTemplatePath' -PropertyType String -Value '\\corp.example\netlogon\plinth\workstation.plinth-layout.toml' -Force | Out-Null
New-ItemProperty -Path $key -Name 'LayoutTemplateMode' -PropertyType String -Value 'flexible' -Force | Out-Null
```

## 4. Layout Templates (`.plinth-layout.toml`)

Layout templates deploy standard spaces, folder lenses, optional global themes,
consolidation rules, and shared-device cleanup settings while leaving each
user's own spaces untouched.

### Authoring and Exporting

1. Arrange a reference desktop on a staging machine (spaces, lenses, theme,
   rules).
2. Export the committed desktop to a template file:
   ```powershell
   & "C:\Program Files\Plinth\plinth.exe" --verb export-layout .\workstation.plinth-layout.toml
   ```
   Export automatically replaces user-specific folders with portable
   known-folder tokens and strips per-user managed-store shortcuts.
3. Open the exported `.plinth-layout.toml` and set `revision`, `mode`, and
   `apply` (and optional `[shared_cleanup]` below).

### Portable Path Tokens

Lens roots, external shortcut paths, and shared-device cleanup archive paths
expand these case-insensitive tokens per user at load time:

- `{Documents}`, `{Downloads}`, `{OneDrive}`, `{Desktop}`, `{Pictures}`,
  `{Music}`, `{Videos}`, and `%USERPROFILE%`.
- Explicit absolute local paths (`C:\ProgramData\Company\Tools`) and UNC paths
  (`\\corp\share\TeamDocs`) are also accepted.
- Relative paths, `..` traversal, device namespaces (`\\?\`), control
  characters, and unresolved tokens are rejected safely and logged without
  crashing startup.

### Modes and Apply Cadence

| Setting | Values | Behavior |
|---------|--------|----------|
| `mode` | `locked` | Template spaces cannot be moved, resized, renamed, deleted, or re-pointed; revision bumps reset their layout and contents. User-created spaces remain editable (unless `LockSpaces=1` is also set). |
| `mode` | `flexible` | Users may move, resize, fold, and arrange template spaces while the template owns their existence and contents; revision bumps update contents while keeping each user's arrangement. |
| `mode` | `unlocked` | Applied once as a seed; users own the spaces afterwards and deleted seed spaces are never resurrected. |
| `apply` | `first_run` | Applies only when no profile exists yet (also suppresses the interactive Welcome dialog). |
| `apply` | `revision_change` | Default. Applies on first run and whenever `revision` or `LayoutTemplatePath` changes. |
| `apply` | `every_start` | Reconciles on every Plinth startup (for `locked`/`flexible`; `unlocked` still seeds once per revision). |

### UNC Share Hosting and Offline Caching

When `LayoutTemplatePath` points to a read-only UNC share (such as SYSVOL or
DFS), Plinth bounds its startup read (~500 ms) so laptops off VPN never hang at
logon. Each successful load updates an atomic local cache
(`%LocalAppData%\Plinth\Plinth\data\layout-template.cache.toml`). If the share
is unreachable or slow at startup, Plinth starts immediately from the last good
cached copy and refreshes in the background once the share answers.

### Scripted Application

Apply a template manually or from a logon script:

```powershell
& "C:\Program Files\Plinth\plinth.exe" --verb apply-layout "C:\ProgramData\Plinth\workstation.plinth-layout.toml"
```

### Example `.plinth-layout.toml`

```toml
format = 1
name = "Standard Workstation"
author = "IT Desktop Engineering"
revision = 1
mode = "flexible"
apply = "revision_change"

[layout.layout]
columns = 4
gap = 8
padding = 12
snap = 16

[[layout.spaces]]
id = 1
title = "Company Apps"
rect = { x = 24, y = 24, width = 320, height = 220 }

[[layout.spaces.items]]
id = 1
path = 'C:\ProgramData\Company\Shortcuts\Intranet.lnk'
label = "Intranet"

[[layout.spaces]]
id = 2
title = "Documents"
rect = { x = 368, y = 24, width = 360, height = 280 }

[layout.spaces.source.folder]
path = "{Documents}"

[shared_cleanup]
enabled = true
trigger = "age"
older_than_days = 7
dry_run = true
exclude = ["*.lnk", "README*"]

[shared_cleanup.destination]
kind = "archive"
folder = '{Documents}\Desktop Archive'
```

## 5. Shared-Device Desktop Cleanup

Shared-device cleanup (`[shared_cleanup]` in a `.plinth-layout.toml` template
or `[window.shared_cleanup]` in `%AppData%\Plinth\Plinth\config\plinth.toml`)
keeps lab, classroom, and hot-desk desktops clear of loose user files without
permanent data loss.

### Triggers

| `trigger` | When it runs |
|-----------|--------------|
| `verb_only` | Only when `--verb clean-desktop` is invoked (default). |
| `on_logon` | Once at Plinth startup / user logon (when `enabled = true`), plus `--verb clean-desktop`. |
| `age` | At startup and hourly while Plinth runs (when `enabled = true`) for loose files whose freshest timestamp (`max(created, modified)`) exceeds `older_than_days` (minimum 1 day), plus `--verb clean-desktop`. |

### Routing Destinations (Never Permanent Delete)

- **`{ kind = "archive", folder = "..." }`** — moves matched loose files into
  the target folder (supports known-folder tokens such as
  `{Documents}\Desktop Archive`). Name clashes are numbered (`file (2).ext`) so
  existing archived files are never overwritten.
- **`{ kind = "space", space = <id> }`** — routes matched files into a space or
  lens using Plinth's standard rules (moves into a lens folder; moves `.lnk`
  files or links plain files in a normal space). In a `.plinth-layout.toml`
  template, `<id>` refers to the template space ID and is remapped
  automatically to each user's local space ID.
- **`{ kind = "recycle_bin" }`** — moves matched files to the Windows Recycle
  Bin. **Blocked unless workplace policy `AllowCleanupRecycleBin = 1` is
  active.** Permanent deletion does not exist in Plinth's cleanup engine.

Files already owned by a space or lens, folders, hidden/system files,
in-progress browser downloads (`.tmp`, `.crdownload`, `.part`), Public Desktop
shortcuts, and anything matching `exclude` stay untouched on the desktop.

### Safe Rollout with `dry_run` and `--verb clean-desktop`

1. Deploy `[shared_cleanup]` with `dry_run = true` first. Plinth builds the
   plan and writes per-file `[plan]` / `[skip]` lines to its log without taking
   a snapshot or moving any files.
2. Verify the output on a pilot machine with `-v` or `--debug`.
3. Flip `dry_run = false` and bump `revision` in your `.plinth-layout.toml`.
4. Every live run automatically:
   - saves a rolling pre-run safety snapshot before touching disk (aborting if
     the snapshot cannot be written),
   - executes all actions inside a single **Undo** entry,
   - logs one structured line per file (action, source, destination/outcome),
     and
   - works cleanly even on kiosks where `LockSpaces = 1` locks space layouts.
5. To trigger cleanup from Task Scheduler, a logon/logoff script, or an Intune
   script:
   ```powershell
   & "C:\Program Files\Plinth\plinth.exe" --verb clean-desktop
   ```

## 6. Verification and Troubleshooting

- **Inspect live workplace state:** launch Plinth with `--debug` (or pass `-v`
  to a console launch) and open **Diagnostics**. The Updates & Workplace
  readout reports:
  - `Install kind` ("managed/read-only" for MSI installs) and `Self-update enabled` (`no`),
  - `Policies` (active registry policy value names),
  - `Layout template` (active template name, revision, mode, and `cached` flag
    when serving from local cache), and
  - `Shared cleanup` (active trigger/dry-run mode and most recent run summary).
- **Confirm Group Policy delivery:** run `gpresult /r` and inspect
  `HKLM\SOFTWARE\Policies\Plinth` and `HKCU\SOFTWARE\Policies\Plinth` with
  `reg query`. Run `gpupdate /force` to verify live reload without restarting
  Plinth.
- **MSI install/uninstall logs:** pass `/l*v C:\Temp\plinth-msi.log` to
  `msiexec` and search for `Return value 3` on any non-zero exit.
- **Restore after an unexpected cleanup:** right-click the Plinth tray icon and
  choose **Undo → Shared-device cleanup**, or restore the pre-run automatic
  snapshot from **Tray → Snapshots → Restore snapshot…** (snapshots live under
  `%AppData%\Plinth\Plinth\config\snapshots`).
