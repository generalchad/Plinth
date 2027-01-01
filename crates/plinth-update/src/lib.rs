//! Update checking and installation for Plinth (ROADMAP F-45), built on
//! `cargo-packager-updater`.
//!
//! The app never contacts the network on its own: `check` runs only when the
//! user asks (the tray's "Check for updates…" or the Settings button) or when
//! the opt-in "Check for updates automatically" setting is on. It reads a
//! signed feed (`latest.json`) published as an asset of the latest GitHub
//! release, or with the pre-release channel of the `update-prerelease`
//! release, and verifies it with a minisign public key compiled into the
//! binary.
//!
//! The package is always the full NSIS installer; there are no deltas. An
//! update is installed in two steps, so the app can shut down cleanly in
//! between: `download` fetches and verifies the package on a worker thread,
//! and `install` runs it once the app's message loop has ended.
//!
//! The app also fetches icon sets with `fetch_signed`, only once the user has
//! agreed to the download (D16). They are assets of Plinth's own releases,
//! signed with the same key as the updates.

#![forbid(unsafe_code)]

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use cargo_packager_updater::{
    Config, Update, UpdaterBuilder, WindowsConfig, WindowsUpdateInstallMode, semver::Version,
};
use thiserror::Error;

/// The stable feed, always served from the latest published release, which
/// GitHub never lets be a pre-release.
const UPDATE_ENDPOINT: &str =
    "https://github.com/generalchad/Plinth/releases/latest/download/latest.json";
/// The release whose `latest.json` is the pre-release feed. `release.yml`
/// replaces that asset on every tag, stable or not, unless it already names a
/// newer version, so the feed carries the newest release of either kind.
const PRERELEASE_TAG: &str = "update-prerelease";
/// Where release assets other than the update feed (icon sets) are served,
/// as `{ASSETS_URL}/{tag}/{file}`.
const ASSETS_URL: &str = "https://github.com/generalchad/Plinth/releases/download";
/// The largest asset `fetch_signed` accepts, so a bad server cannot fill
/// memory.
const MAX_ASSET_BYTES: u64 = 32 * 1024 * 1024;
const FETCH_TIMEOUT: Duration = Duration::from_secs(30);
/// Where to send a user who wants to download manually.
const RELEASES_URL: &str = "https://github.com/generalchad/Plinth/releases";
/// The minisign public key the feed's installer signature is verified against.
/// The private half is the `PLINTH_MINISIGN_KEY` GitHub Actions secret used
/// by `release.yml` and `icons.yml`; rotate both together.
const UPDATE_PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDIxNkQ0MkE4NDJDMkQzQ0YKUldUUDA4SkNxRUp0SVowUk9rQlE0TnVSdkQrZk1ubVZWN01sSU5Yd3dnU2VGTFJ1T080cG01UWsK";

#[derive(Debug, Error)]
pub enum UpdateError {
    /// No update feed is configured for this build (see `UPDATE_PUBKEY`).
    #[error("this build has no update channel configured")]
    NotConfigured,
    #[error("could not check for updates: {0}")]
    Check(#[from] cargo_packager_updater::Error),
    #[error("could not download the update: {0}")]
    Download(cargo_packager_updater::Error),
    #[error("could not start the update installer: {0}")]
    Install(cargo_packager_updater::Error),
    #[error("unexpected version {0:?}")]
    Version(String),
    #[error("could not download {0}")]
    Fetch(String),
    #[error("the download's signature does not verify: {0}")]
    Signature(String),
}

/// A newer release the user can install. It also holds the updater's own
/// `Update` so the download and install do not have to check again.
pub struct Available {
    pub version: String,
    pub notes: String,
    pub page_url: String,
    update: Update,
}

/// A downloaded, signature-verified update package, ready to install.
pub struct Package {
    pub version: String,
    update: Update,
    bytes: Vec<u8>,
}

/// How the installer shows itself while it replaces the app. Both modes need
/// no input and relaunch Plinth when they finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMode {
    /// A small progress window, for an update the user just asked for.
    Passive,
    /// No window at all, for an automatic update while the user is away.
    Silent,
}

impl InstallMode {
    fn sdk_mode(self) -> WindowsUpdateInstallMode {
        match self {
            Self::Passive => WindowsUpdateInstallMode::Passive,
            Self::Silent => WindowsUpdateInstallMode::Quiet,
        }
    }
}

/// Release platform Plinth builds and publishes update feeds for (ROADMAP
/// F-82, D6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    WindowsX86_64,
    WindowsAarch64,
}

impl Platform {
    /// Every supported Windows release platform, in feed order.
    pub const ALL: [Self; 2] = [Self::WindowsX86_64, Self::WindowsAarch64];

    /// The running build's platform, or `None` on an unsupported target.
    pub const fn current() -> Option<Self> {
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            Some(Self::WindowsX86_64)
        } else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
            Some(Self::WindowsAarch64)
        } else {
            None
        }
    }

    /// The `platforms` map key in `latest.json` (`<os>-<arch>`), matching
    /// `cargo-packager-updater`.
    pub const fn feed_key(self) -> &'static str {
        match self {
            Self::WindowsX86_64 => "windows-x86_64",
            Self::WindowsAarch64 => "windows-aarch64",
        }
    }

    /// The Rust target triple used to compile and name portable archives.
    pub const fn target_triple(self) -> &'static str {
        match self {
            Self::WindowsX86_64 => "x86_64-pc-windows-msvc",
            Self::WindowsAarch64 => "aarch64-pc-windows-msvc",
        }
    }

    /// The NSIS installer architecture suffix (`plinth_<version>_<arch>-setup.exe`
    /// and `ARCH` in `packaging/nsis/installer.nsi`).
    pub const fn nsis_arch(self) -> &'static str {
        match self {
            Self::WindowsX86_64 => "x64",
            Self::WindowsAarch64 => "arm64",
        }
    }
}

/// Which releases a check offers (ROADMAP D6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// Stable releases only.
    Stable,
    /// The newest release, a pre-release or a stable one.
    PreRelease,
}

impl Channel {
    /// The feed this channel reads.
    fn endpoint(self) -> String {
        match self {
            Self::Stable => UPDATE_ENDPOINT.to_owned(),
            Self::PreRelease => format!("{ASSETS_URL}/{PRERELEASE_TAG}/{}", feed_name()),
        }
    }
}

/// The feed's file name, the same for both channels.
fn feed_name() -> &'static str {
    UPDATE_ENDPOINT.rsplit('/').next().unwrap_or_default()
}

/// Whether this build can check for updates at all. The app disables its
/// update controls when it cannot, rather than offering a check that always
/// fails.
pub fn is_configured() -> bool {
    require_key(UPDATE_PUBKEY).is_ok() && Platform::current().is_some()
}

fn require_key(pubkey: &str) -> Result<(), UpdateError> {
    if pubkey.trim().is_empty() {
        return Err(UpdateError::NotConfigured);
    }
    Ok(())
}

/// Checks `channel`'s feed for a release newer than the running build.
/// Blocking; call it on a worker thread. `Ok(None)` means the app is up to
/// date.
pub fn check(channel: Channel) -> Result<Option<Available>, UpdateError> {
    require_key(UPDATE_PUBKEY)?;
    let current = parse(env!("CARGO_PKG_VERSION"))?;
    let platform = Platform::current().ok_or(cargo_packager_updater::Error::UnsupportedArch)?;
    check_endpoint(&channel.endpoint(), current, UPDATE_PUBKEY, platform)
}

fn check_endpoint(
    endpoint: &str,
    current: Version,
    pubkey: &str,
    platform: Platform,
) -> Result<Option<Available>, UpdateError> {
    require_key(pubkey)?;
    let endpoint = endpoint.parse().map_err(|_| UpdateError::NotConfigured)?;
    let config = Config {
        endpoints: vec![endpoint],
        pubkey: pubkey.to_string(),
        ..Config::default()
    };
    let updater = UpdaterBuilder::new(current, config)
        .target(platform.feed_key())
        .timeout(FETCH_TIMEOUT)
        .build()?;
    let Some(update) = updater.check()? else {
        return Ok(None);
    };
    let version = update.version.trim_start_matches('v').to_string();
    Ok(Some(Available {
        page_url: format!("{RELEASES_URL}/tag/v{version}"),
        notes: update.body.clone().unwrap_or_default(),
        version,
        update,
    }))
}

/// Whether this executable is the installed build (under
/// `%LOCALAPPDATA%\Plinth.App`, where `packaging/nsis/installer.nsi` puts
/// it) rather than a portable copy. Only the installed build can replace
/// itself; a portable build only points the user at the release page.
pub fn is_installed() -> bool {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return false;
    };
    std::env::current_exe().is_ok_and(|exe| is_installed_at(Path::new(&local), &exe))
}

fn is_installed_at(local_app_data: &Path, exe: &Path) -> bool {
    exe.starts_with(local_app_data.join("Plinth.App"))
}

/// Downloads the update package and verifies its signature. Blocking; call it
/// on a worker thread.
pub fn download(available: &Available) -> Result<Package, UpdateError> {
    let bytes = available.update.download().map_err(UpdateError::Download)?;
    Ok(Package {
        version: available.version.clone(),
        update: available.update.clone(),
        bytes,
    })
}

/// Runs the installer for a downloaded package. Call it only after the app
/// has shut down (its windows closed, Explorer's icons restored, and the
/// watchdog told the exit was clean): the updater ends this process as soon
/// as the installer starts, so on success this never returns. The installer
/// replaces the files and relaunches Plinth.
pub fn install(package: Package, mode: InstallMode) -> Result<(), UpdateError> {
    let mut update = package.update;
    update.config.windows = Some(WindowsConfig {
        install_mode: Some(mode.sdk_mode()),
        ..WindowsConfig::default()
    });
    update.install(package.bytes).map_err(UpdateError::Install)
}

/// Downloads `{ASSETS_URL}/{tag}/{file}` and its `.sig`, and returns the file
/// once its signature verifies against the update key. Blocking; call it on
/// a worker thread. Without a key it is `NotConfigured`, as `check` is.
pub fn fetch_signed(tag: &str, file: &str) -> Result<Vec<u8>, UpdateError> {
    require_key(UPDATE_PUBKEY)?;
    let client = reqwest::blocking::Client::builder()
        .timeout(FETCH_TIMEOUT)
        .user_agent(concat!("Plinth/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| UpdateError::Fetch(error.to_string()))?;
    fetch_verified(
        &client,
        &format!("{ASSETS_URL}/{tag}/{file}"),
        UPDATE_PUBKEY,
    )
}

/// Downloads `url` and `{url}.sig`, and returns the file once its signature
/// verifies against `pubkey`.
fn fetch_verified(
    client: &reqwest::blocking::Client,
    url: &str,
    pubkey: &str,
) -> Result<Vec<u8>, UpdateError> {
    let data = get_capped(client, url, MAX_ASSET_BYTES)?;
    let signature = get_capped(client, &format!("{url}.sig"), MAX_ASSET_BYTES)?;
    let signature = String::from_utf8(signature)
        .map_err(|_| UpdateError::Signature("the signature is not text".into()))?;
    verify(&data, &signature, pubkey)?;
    Ok(data)
}

fn get_capped(
    client: &reqwest::blocking::Client,
    url: &str,
    limit: u64,
) -> Result<Vec<u8>, UpdateError> {
    let response = client
        .get(url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|error| UpdateError::Fetch(format!("{url}: {error}")))?;
    if response
        .content_length()
        .is_some_and(|length| length > limit)
    {
        return Err(too_large(url, limit));
    }
    read_capped(response, limit).map_err(|error| match error {
        Capped::TooLarge => too_large(url, limit),
        Capped::Io(error) => UpdateError::Fetch(format!("{url}: {error}")),
    })
}

fn too_large(url: &str, limit: u64) -> UpdateError {
    UpdateError::Fetch(format!("{url}: larger than {limit} bytes"))
}

enum Capped {
    TooLarge,
    Io(std::io::Error),
}

/// Reads at most `limit` bytes, failing rather than truncating past it. A
/// server can omit or understate `Content-Length`, so the cap holds while
/// reading too.
fn read_capped(reader: impl Read, limit: u64) -> Result<Vec<u8>, Capped> {
    let mut body = Vec::new();
    reader
        .take(limit + 1)
        .read_to_end(&mut body)
        .map_err(Capped::Io)?;
    if body.len() as u64 > limit {
        return Err(Capped::TooLarge);
    }
    Ok(body)
}

/// Checks `data` against a `.sig` file's text with a base64 public key, as
/// the updater checks an installer, so one key and one
/// `cargo packager signer sign` serve both. Adapted from
/// `cargo-packager-updater` 0.2.3, `verify_signature` in `src/lib.rs`
/// (<https://crates.io/crates/cargo-packager-updater/0.2.3>).
fn verify(data: &[u8], signature: &str, pubkey: &str) -> Result<(), UpdateError> {
    let bad = |error: String| UpdateError::Signature(error);
    let key = minisign_verify::PublicKey::decode(&base64_text(pubkey).map_err(bad)?)
        .map_err(|error| bad(error.to_string()))?;
    let signature = minisign_verify::Signature::decode(&base64_text(signature).map_err(bad)?)
        .map_err(|error| bad(error.to_string()))?;
    key.verify(data, &signature, true)
        .map_err(|error| bad(error.to_string()))
}

fn base64_text(text: &str) -> Result<String, String> {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(text.trim())
        .map_err(|error| error.to_string())?;
    String::from_utf8(bytes).map_err(|error| error.to_string())
}

fn parse(version: &str) -> Result<Version, UpdateError> {
    Version::parse(version.trim_start_matches('v'))
        .map_err(|_| UpdateError::Version(version.to_string()))
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    use super::*;

    /// Answers one request on the loopback address per entry, in order, each
    /// with the raw response given, and returns the URL of an asset there.
    fn serve(responses: Vec<Vec<u8>>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for response in responses {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                while request.read_line(&mut line).is_ok_and(|_| line != "\r\n") {
                    line.clear();
                }
                // A client that refuses the answer may hang up mid-way.
                let _ = stream.write_all(&response);
            }
        });
        format!("http://{address}/icons-fluent-r1/fluent-r1.json")
    }

    fn response(status: &str, headers: &str, body: &[u8]) -> Vec<u8> {
        let mut bytes =
            format!("HTTP/1.1 {status}\r\n{headers}Connection: close\r\n\r\n").into_bytes();
        bytes.extend_from_slice(body);
        bytes
    }

    fn ok(body: &[u8]) -> Vec<u8> {
        let length = format!("Content-Length: {}\r\n", body.len());
        response("200 OK", &length, body)
    }

    /// A client that reaches the loopback address whatever proxy is set.
    fn client() -> reqwest::blocking::Client {
        reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(FETCH_TIMEOUT)
            .build()
            .unwrap()
    }

    fn fetch_error(result: Result<Vec<u8>, UpdateError>) -> String {
        match result {
            Err(UpdateError::Fetch(text)) => text,
            other => panic!("expected a failed fetch, got {other:?}"),
        }
    }

    #[test]
    fn a_signed_asset_is_returned_once_it_verifies() {
        let url = serve(vec![ok(SIGNED), ok(SIGNATURE.as_bytes())]);
        assert_eq!(fetch_verified(&client(), &url, SIGNER).unwrap(), SIGNED);
    }

    #[test]
    fn an_asset_with_a_bad_signature_is_refused() {
        let other = serve(vec![ok(b"tampered"), ok(SIGNATURE.as_bytes())]);
        let binary = serve(vec![ok(SIGNED), ok(&[0xff, 0xfe])]);
        for url in [other, binary] {
            assert!(matches!(
                fetch_verified(&client(), &url, SIGNER),
                Err(UpdateError::Signature(_))
            ));
        }
    }

    #[test]
    fn an_asset_or_signature_the_server_lacks_is_a_failed_fetch() {
        let missing = || response("404 Not Found", "Content-Length: 0\r\n", b"");
        for (responses, name) in [
            (vec![missing()], "fluent-r1.json"),
            (vec![ok(SIGNED), missing()], "fluent-r1.json.sig"),
        ] {
            let text = fetch_error(fetch_verified(&client(), &serve(responses), SIGNER));
            assert!(text.contains("404") && text.contains(name), "{text}");
        }
    }

    #[test]
    fn a_body_over_the_limit_is_refused_whatever_its_length_header_says() {
        let within = serve(vec![ok(b"1234")]);
        assert_eq!(get_capped(&client(), &within, 4).unwrap(), b"1234");
        let declared = response("200 OK", "Content-Length: 5\r\n", b"");
        let undeclared = response("200 OK", "", b"12345");
        for over in [declared, undeclared] {
            let text = fetch_error(get_capped(&client(), &serve(vec![over]), 4));
            assert!(text.ends_with("larger than 4 bytes"), "{text}");
        }
    }

    #[test]
    fn only_a_copy_under_the_install_root_is_installed() {
        let local = Path::new(r"C:\Users\me\AppData\Local");
        let at = |exe: &str| is_installed_at(local, Path::new(exe));
        assert!(at(r"C:\Users\me\AppData\Local\Plinth.App\plinth.exe"));
        assert!(!at(r"C:\Users\me\AppData\Local\Plinth\plinth.exe"));
        assert!(!at(r"C:\Users\me\AppData\Local\Plinth.App2\plinth.exe"));
        assert!(!at(r"D:\Portable\Plinth.App\plinth.exe"));
    }

    #[test]
    fn the_release_workflow_publishes_the_feeds_the_updater_reads() {
        let feed = feed_name();
        assert_eq!(feed, "latest.json");
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let workflow = std::fs::read_to_string(root.join(".github/workflows/release.yml")).unwrap();
        assert!(
            workflow.contains(&format!("FEED={feed}")),
            "release.yml must upload `{feed}`"
        );
        assert!(
            workflow.contains(&format!("$channel = '{PRERELEASE_TAG}'")),
            "release.yml must refresh the `{PRERELEASE_TAG}` release"
        );
        let toolchain = std::fs::read_to_string(root.join("rust-toolchain.toml")).unwrap();
        let ci = std::fs::read_to_string(root.join(".github/workflows/ci.yml")).unwrap();
        for platform in Platform::ALL {
            assert!(
                workflow.contains(platform.feed_key()),
                "release.yml must publish `{}`",
                platform.feed_key()
            );
            assert!(
                workflow.contains(platform.target_triple()),
                "release.yml must build `{}`",
                platform.target_triple()
            );
            assert!(
                workflow.contains(&format!("nsis_arch: {}", platform.nsis_arch())),
                "release.yml must package NSIS arch `{}`",
                platform.nsis_arch()
            );
            assert!(
                toolchain.contains(platform.target_triple()),
                "rust-toolchain.toml must include `{}`",
                platform.target_triple()
            );
        }
        assert!(
            ci.contains(Platform::WindowsAarch64.target_triple()),
            "ci.yml must cross-check `{}`",
            Platform::WindowsAarch64.target_triple()
        );
    }

    #[test]
    fn each_channel_reads_its_own_feed() {
        assert_eq!(Channel::Stable.endpoint(), UPDATE_ENDPOINT);
        assert_eq!(
            Channel::PreRelease.endpoint(),
            "https://github.com/generalchad/Plinth/releases/download/update-prerelease/latest.json"
        );
        for channel in [Channel::Stable, Channel::PreRelease] {
            assert!(
                channel.endpoint().parse::<reqwest::Url>().is_ok(),
                "{channel:?}"
            );
        }
    }

    #[test]
    fn install_modes_relaunch_the_app_after_installing() {
        for mode in [InstallMode::Passive, InstallMode::Silent] {
            assert!(mode.sdk_mode().nsis_args().contains(&"/R"), "{mode:?}");
        }
        assert!(InstallMode::Silent.sdk_mode().nsis_args().contains(&"/S"));
    }

    const SIGNED: &[u8] = include_bytes!("../tests/fixtures/signed.json");
    const SIGNATURE: &str = include_str!("../tests/fixtures/signed.json.sig");
    const SIGNER: &str = include_str!("../tests/fixtures/signer.pub");
    const OTHER: &str = include_str!("../tests/fixtures/other.pub");

    #[test]
    fn a_good_signature_verifies() {
        verify(SIGNED, SIGNATURE, SIGNER).unwrap();
    }

    #[test]
    fn a_changed_byte_fails() {
        let mut data = SIGNED.to_vec();
        data[0] ^= 1;
        assert!(matches!(
            verify(&data, SIGNATURE, SIGNER),
            Err(UpdateError::Signature(_))
        ));
    }

    #[test]
    fn another_key_fails() {
        assert!(matches!(
            verify(SIGNED, SIGNATURE, OTHER),
            Err(UpdateError::Signature(_))
        ));
    }

    #[test]
    fn garbage_fails_without_a_panic() {
        for (signature, key) in [
            ("not base64!", SIGNER),
            (SIGNATURE, "not base64!"),
            ("aGVsbG8=", SIGNER),
            (SIGNATURE, "aGVsbG8="),
            ("", ""),
        ] {
            assert!(matches!(
                verify(SIGNED, signature, key),
                Err(UpdateError::Signature(_))
            ));
        }
    }

    #[test]
    fn read_capped_refuses_a_body_over_the_limit() {
        assert_eq!(read_capped(&b"1234"[..], 4).ok(), Some(b"1234".to_vec()));
        assert!(matches!(
            read_capped(&b"12345"[..], 4),
            Err(Capped::TooLarge)
        ));
    }

    #[test]
    fn a_build_without_a_key_is_not_configured() {
        for empty in ["", " \n"] {
            assert!(matches!(
                require_key(empty),
                Err(UpdateError::NotConfigured)
            ));
        }
        require_key(SIGNER).unwrap();
    }

    /// Answers `requests` HTTP calls on loopback by matching each request path
    /// against the routes built for its `http://127.0.0.1:<port>` base URL,
    /// returning 404 for unexpected paths.
    fn serve_routes(
        requests: usize,
        make_routes: impl FnOnce(&str) -> Vec<(String, Vec<u8>)>,
    ) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let base = format!("http://{address}");
        let routes = make_routes(&base);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for _ in 0..requests {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                let _ = reader.read_line(&mut first);
                let path = first
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or_default()
                    .to_string();
                let mut line = String::new();
                while reader
                    .read_line(&mut line)
                    .is_ok_and(|n| n > 0 && line != "\r\n")
                {
                    line.clear();
                }
                let _ = tx.send(path.clone());
                let body = routes
                    .iter()
                    .find(|(route, _)| *route == path)
                    .map(|(_, reply)| reply.clone())
                    .unwrap_or_else(|| response("404 Not Found", "Content-Length: 0\r\n", b""));
                let _ = stream.write_all(&body);
            }
        });
        (base, rx)
    }

    fn feed_json(version: &str, entries: &[(Platform, &str, &str)]) -> Vec<u8> {
        let platforms: Vec<String> = entries
            .iter()
            .map(|(platform, url, signature)| {
                format!(
                    r#""{}":{{"signature":"{}","url":"{}","format":"nsis"}}"#,
                    platform.feed_key(),
                    signature.trim(),
                    url,
                )
            })
            .collect();
        format!(
            r#"{{"version":"{version}","notes":"Release notes","pub_date":"2026-12-31T00:00:00Z","platforms":{{{}}}}}"#,
            platforms.join(",")
        )
        .into_bytes()
    }

    #[test]
    fn current_platform_matches_updater_target() {
        let current = Platform::current().expect("Windows build must map to a Platform");
        assert_eq!(
            Some(current.feed_key()),
            cargo_packager_updater::target().as_deref()
        );
    }

    #[test]
    fn supported_platforms_cover_x64_and_arm64() {
        assert_eq!(
            Platform::ALL,
            [Platform::WindowsX86_64, Platform::WindowsAarch64]
        );
        assert_eq!(Platform::WindowsX86_64.feed_key(), "windows-x86_64");
        assert_eq!(Platform::WindowsAarch64.feed_key(), "windows-aarch64");
        assert_eq!(
            Platform::WindowsX86_64.target_triple(),
            "x86_64-pc-windows-msvc"
        );
        assert_eq!(
            Platform::WindowsAarch64.target_triple(),
            "aarch64-pc-windows-msvc"
        );
        assert_eq!(Platform::WindowsX86_64.nsis_arch(), "x64");
        assert_eq!(Platform::WindowsAarch64.nsis_arch(), "arm64");
    }

    #[test]
    fn check_endpoint_selects_the_entry_for_each_architecture_and_verifies_downloads() {
        let x64_path = "/plinth_9.0.0_x64-setup.exe";
        let arm64_path = "/plinth_9.0.0_arm64-setup.exe";
        // 2 architectures x (feed + download) + 1 up-to-date check = 5 requests.
        let (base, rx) = serve_routes(5, |base| {
            let feed = feed_json(
                "v9.0.0",
                &[
                    (
                        Platform::WindowsX86_64,
                        &format!("{base}{x64_path}"),
                        SIGNATURE,
                    ),
                    (
                        Platform::WindowsAarch64,
                        &format!("{base}{arm64_path}"),
                        SIGNATURE,
                    ),
                ],
            );
            vec![
                ("/latest.json".to_string(), ok(&feed)),
                (x64_path.to_string(), ok(SIGNED)),
                (arm64_path.to_string(), ok(SIGNED)),
            ]
        });

        let feed_url = format!("{base}/latest.json");
        for (platform, expected_path) in [
            (Platform::WindowsX86_64, x64_path),
            (Platform::WindowsAarch64, arm64_path),
        ] {
            let available = check_endpoint(&feed_url, Version::new(0, 5, 1), SIGNER, platform)
                .unwrap()
                .expect("9.0.0 is newer than 0.5.1");
            assert_eq!(available.version, "9.0.0");
            assert_eq!(available.notes, "Release notes");
            assert_eq!(available.page_url, format!("{RELEASES_URL}/tag/v9.0.0"));
            let package = download(&available).unwrap();
            assert_eq!(package.version, "9.0.0");
            assert_eq!(package.bytes, SIGNED);
            assert_eq!(rx.recv().unwrap(), "/latest.json");
            assert_eq!(rx.recv().unwrap(), expected_path);
        }

        let up_to_date = check_endpoint(
            &feed_url,
            Version::new(9, 0, 0),
            SIGNER,
            Platform::WindowsAarch64,
        )
        .unwrap();
        assert!(up_to_date.is_none());
        assert_eq!(rx.recv().unwrap(), "/latest.json");
    }

    #[test]
    fn check_endpoint_reports_missing_architecture_in_feed() {
        let feed = feed_json(
            "v9.0.0",
            &[(
                Platform::WindowsX86_64,
                "https://example.invalid/plinth_9.0.0_x64-setup.exe",
                SIGNATURE,
            )],
        );
        let (base, _rx) = serve_routes(1, |_| vec![("/latest.json".to_string(), ok(&feed))]);
        let error = check_endpoint(
            &format!("{base}/latest.json"),
            Version::new(0, 5, 1),
            SIGNER,
            Platform::WindowsAarch64,
        )
        .err()
        .expect("missing windows-aarch64 must fail");
        assert!(
            matches!(
                error,
                UpdateError::Check(cargo_packager_updater::Error::TargetNotFound(ref key))
                    if key == Platform::WindowsAarch64.feed_key()
            ),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn the_nsis_template_handles_every_supported_platform() {
        let template = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../packaging/nsis/installer.nsi");
        let template = std::fs::read_to_string(template).unwrap();
        for platform in Platform::ALL {
            let arch = platform.nsis_arch();
            assert!(
                template.contains(&format!("\"${{ARCH}}\" == \"{arch}\"")),
                "installer.nsi must handle ARCH == {arch}"
            );
        }
        assert!(
            template.contains("${OrIf} ${IsNativeARM64}"),
            "installer.nsi must select 64-bit views on native ARM64 hosts"
        );
        assert!(
            template.contains("${IfNot} ${IsNativeARM64}"),
            "installer.nsi must refuse installing ARM64 binaries on non-ARM64 hosts"
        );
        assert!(
            template.contains(r#"$LOCALAPPDATA\${PRODUCTNAME}.App"#),
            "installer.nsi must keep the per-user install root separate from user data"
        );
    }

    #[test]
    fn parse_accepts_a_leading_v_and_rejects_bad_versions() {
        assert_eq!(parse("v0.4.0").unwrap(), Version::new(0, 4, 0));
        assert_eq!(parse("0.4.0").unwrap(), Version::new(0, 4, 0));
        assert!(matches!(
            parse("not-a-version"),
            Err(UpdateError::Version(_))
        ));
    }
}
