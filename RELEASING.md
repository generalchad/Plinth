# RELEASING

How to cut a Plinth release. `docs/ENGINEERING.md` has the build and test workflow,
and `docs/ROADMAP.md` section 6 maps versions to milestones.

## Versioning

- Releases follow SemVer on `workspace.package.version` in the root
  `Cargo.toml`. That one value is the app version; every crate inherits it.
- While the version is below 1.0, the minor version follows `docs/ROADMAP.md`
  section 6 (v0.2, v0.3, ...) and patch versions are fixes.
- Pre-releases use `-alpha.N`, `-beta.N`, or `-rc.N`. `release.yml` marks a
  tag as a GitHub pre-release when it contains a `-`, so use
  `0.2.0-alpha.1`, not `0.2.0+alpha.1`.
- The config schema version (`CURRENT_VERSION` in `plinth-config`) is
  independent of the app version and is bumped only by a breaking config
  change, with a `Config::migrate` step.

## Update feed and signing (F-45)

The in-app updater reads a `latest.json` asset served from the latest release.
`release.yml` signs both the x64 and ARM64 NSIS installers with
`cargo packager signer sign` and merges both entries (`windows-x86_64` and
`windows-aarch64`) into one feed, but only when the `PLINTH_MINISIGN_KEY`
(or legacy `DESKSPACE_MINISIGN_KEY`) Actions secret is set. Without it a release
ships no feed, and the app reports that no update channel is configured.

The pre-release channel ("Get pre-release updates") reads `latest.json` from
the `update-prerelease` release instead. `release.yml` creates that release
the first time and, for every tag, stable or not, replaces its feed unless the
one there names a newer version. It is a pre-release, so GitHub's "latest"
never names it. Never delete it: installed copies on that channel read it by
its tag.

One-time setup (maintainer):

1. `cargo install cargo-packager --locked --version 0.11.8` (matches CI), then
   `cargo packager signer generate --ci`, which skips the password prompts; the
   workflows pass no password. It writes a private key file and a `.pub` file
   beside it.
2. Store the **private** key file's contents as the repository secret
   `PLINTH_MINISIGN_KEY` (Settings -> Secrets and variables -> Actions), and
   keep a copy somewhere safe, such as a password manager.
3. Paste the **public** key file's contents (one base64 line) into
   `crates/plinth-update/src/lib.rs` as `UPDATE_PUBKEY`.

Never commit the private key. The updater verifies the feed with the compiled
public key, so both halves must be rotated together. Losing the private key
means every installed copy rejects new updates and icon sets until it is
reinstalled by hand.

## Code signing (SignPath Foundation)

Authenticode signing for release binaries, the NSIS installers, and the stable
x64 WiX MSI is wired into [`.github/workflows/release.yml`](.github/workflows/release.yml)
behind Actions secrets, following [`CODE_SIGNING_POLICY.md`](CODE_SIGNING_POLICY.md).
Until SignPath Foundation approves the project and those secrets are set,
releases ship unsigned and Windows SmartScreen may warn on first launch.

One-time setup (maintainer, after SignPath Foundation approval):

1. In the SignPath project, configure three Artifact Configurations:
   - `binaries`: signs `plinth.exe` and `plinth-watchdog.exe` inside the
     uploaded ZIP artifact:

     ```xml
     <artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
       <zip-file>
         <pe-file path="plinth.exe">
           <authenticode-sign/>
         </pe-file>
         <pe-file path="plinth-watchdog.exe">
           <authenticode-sign/>
         </pe-file>
       </zip-file>
     </artifact-configuration>
     ```

   - `installer`: signs the `*-setup.exe` NSIS installer inside the uploaded
     ZIP artifact:

     ```xml
     <artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
       <zip-file>
         <pe-file path="plinth_*-setup.exe">
           <authenticode-sign/>
         </pe-file>
       </zip-file>
     </artifact-configuration>
     ```

   - `msi`: signs the stable x64 `*_x64_*.msi` WiX installer inside the
     uploaded ZIP artifact:

     ```xml
     <artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
       <zip-file>
         <msi-file path="plinth_*_x64_*.msi">
           <authenticode-sign/>
         </msi-file>
       </zip-file>
     </artifact-configuration>
     ```

2. Add two repository secrets (Settings -> Secrets and variables -> Actions):
   - `SIGNPATH_API_TOKEN`
   - `SIGNPATH_ORGANIZATION_ID`
3. Optionally set repository variables if the SignPath slugs differ from the
   defaults:
   - `SIGNPATH_PROJECT_SLUG` (defaults to `plinth`)
   - `SIGNPATH_SIGNING_POLICY_SLUG` (defaults to `release-signing`)
   - `SIGNPATH_BINARIES_ARTIFACT_CONFIG` (defaults to `binaries`)
   - `SIGNPATH_INSTALLER_ARTIFACT_CONFIG` (defaults to `installer`)
   - `SIGNPATH_MSI_ARTIFACT_CONFIG` (defaults to `msi`)

When both secrets are present, `release.yml` signs `plinth.exe` and
`plinth-watchdog.exe` for each architecture (`x86_64-pc-windows-msvc` and
`aarch64-pc-windows-msvc`) before building its installer and portable ZIP, then
signs each NSIS installer (and the x64 WiX MSI on stable tags) before minisign
creates `latest.json` so the update feed signatures match the
Authenticode-signed installers. Under asynchronous SignPath artifact signing,
the embedded uninstaller inside each NSIS setup remains unsigned.

## Publishing an icon set

Icon sets are signed pre-releases of their own (ROADMAP D16). To add or update
one:

1. Bump or add its row in `ICON_SETS` (`crates/plinth-config/src/icons.rs`).
2. Run the example's `trim` on the upstream `icons.json`:
   `cargo run -p plinth-config --example icon_set -- trim <prefix> <icons.json> <out dir>`.
3. Commit the row and `assets/icons/<prefix>-names.txt`.
4. Run the "Publish icon set" workflow (`icons.yml`) with the prefix.

Never delete an `icons-*` release: shipped builds download it by its revision.

## Checklist

1. `main` is green in CI.
2. Bump `workspace.package.version` in the root `Cargo.toml`, then refresh
   `Cargo.lock` with `cargo check --workspace`.
3. Move any finished milestone or feature items in `docs/ROADMAP.md` and
   `docs/CONTEXT.md`.
4. In `CHANGELOG.md`, rename "Unreleased" to `[X.Y.Z] - YYYY-MM-DD`, start a
   new empty "Unreleased" above it, and update the compare links at the
   bottom.
5. Commit as `release: vX.Y.Z`.
6. Tag and push: `git tag vX.Y.Z && git push origin vX.Y.Z`.
7. Watch the workflow: `gh run watch`. When SignPath signing is enabled,
   approve the signing requests (binaries first, then each NSIS installer, and
   on stable tags the x64 MSI) in the SignPath dashboard while the workflow
   waits.
8. Download the x64 and ARM64 zips, per-user NSIS installers
   (`plinth_<version>_x64-setup.exe` and `plinth_<version>_arm64-setup.exe`),
   and (on stable tags) the machine-wide x64 MSI
   (`plinth_<version>_x64_en-US.msi`) from the release page, check each
   `.sha256`, verify the Authenticode signatures under Properties > Digital
   Signatures (or with `Get-AuthenticodeSignature`) when SignPath signing is
   enabled, and smoke-test the zip with a scratch `--config` and the
   installers by installing and uninstalling them.
9. Replace the generated release notes on the GitHub release page with the
   version's `CHANGELOG.md` section.

## What the workflow does

`.github/workflows/release.yml` runs on a `v*` tag in three stages:

1. **`verify` job** (runs once on `windows-latest`):
   - **checkout** the repository, install the pinned Rust toolchain from
     `rust-toolchain.toml` (with both `x86_64-pc-windows-msvc` and
     `aarch64-pc-windows-msvc` targets), and print `rustc -Vv`;
   - **Check tag matches workspace version**: `cargo metadata` reads the
     `plinth-app` version and fails unless `v<version>` equals the tag;
   - **Test**: `cargo test --workspace --locked`.

2. **`build` matrix** (runs for `x86_64-pc-windows-msvc` / `x64` /
   `windows-x86_64` and `aarch64-pc-windows-msvc` / `arm64` /
   `windows-aarch64` on `windows-latest`):
   - **Build**: `cargo build --release --locked -p plinth-app --target <triple>`
     with the reproducible `RUSTFLAGS`, building both `plinth.exe` and
     `plinth-watchdog.exe`;
   - **Sign binaries with SignPath**: only when `SIGNPATH_API_TOKEN` and
     `SIGNPATH_ORGANIZATION_ID` are set. Stages `plinth.exe` and
     `plinth-watchdog.exe`, submits them to SignPath, verifies their
     Authenticode signatures, and replaces the binaries in
     `target/<triple>/release`;
   - **Install cargo-packager**: `cargo install cargo-packager --locked
     --version 0.11.8`, the CI-only installer tool (not a workspace dependency);
   - **Build installer**: `cargo packager -p plinth-app --release --target
     <triple> --formats nsis`, writing `plinth_<version>_x64-setup.exe` or
     `plinth_<version>_arm64-setup.exe`;
   - **Build WiX MSI installer** (stable x64 tags only): `cargo packager -p
     plinth-app --release --target x86_64-pc-windows-msvc --formats wix`,
     writing `plinth_<version>_x64_en-US.msi` from `packaging/wix/main.wxs`
     with a matching `.sha256` checksum;
   - **Sign installer / MSI with SignPath**: only when `SIGNPATH_API_TOKEN` and
     `SIGNPATH_ORGANIZATION_ID` are set. Submits each NSIS installer (using the
     `installer` artifact configuration) and, on stable tags, the x64 MSI
     (using the `msi` artifact configuration) to SignPath, verifies each
     Authenticode signature, and replaces the installer before minisign runs;
   - **Sign installer for the update feed**: only when `PLINTH_MINISIGN_KEY`
     (or legacy `DESKSPACE_MINISIGN_KEY`) is set. Runs `cargo packager signer
     sign` on the installer and writes that architecture's feed entry fragment;
   - **Package**: stages `plinth.exe` and `plinth-watchdog.exe` alongside
     `LICENSE`, `NOTICE`, and `README.md` into `plinth-<tag>-<triple>/`, zips
     it, writes a lowercase `.sha256` beside it, and uploads the architecture's
     release artifacts.

3. **`publish` job** (after both architectures finish):
   - **Build multi-architecture update feed**: when signed feed fragments are
     present, merges both `windows-x86_64` and `windows-aarch64` entries into
     one `latest.json` (failing if either architecture is missing);
   - **Publish**: `gh release create <tag>` with both NSIS installers, both
     zips, both zip `.sha256` files, the x64 MSI and its `.sha256` (on stable
     tags), and `latest.json` (when signed), adding `--prerelease` when the
     tag contains `-`. Any existing release for the tag is deleted first, so
     re-running after moving a tag is idempotent;
   - **Refresh the pre-release update feed**: with a feed, `gh release upload
     update-prerelease latest.json --clobber`, unless the feed already there
     names a newer version.

## Recovering from a bad release

Delete the release and its tag together, fix the problem, and publish the next
patch version:

```
gh release delete vX.Y.Z --cleanup-tag
```

Never re-use a published version number.
