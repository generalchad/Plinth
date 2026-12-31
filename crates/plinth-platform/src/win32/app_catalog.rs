//! A cache of the installed apps for the "From installed apps…" picker
//! (ROADMAP F-53): every app in the shell's Applications folder with its icon,
//! sorted by name.
//!
//! Listing the folder and rendering a few hundred icons takes a noticeable
//! moment, so the app fills the cache on a background thread at startup, after
//! changes in the Start menu's folders, and after Store/MSIX package installs,
//! uninstalls, or updates (`PackageWatch` -> `Event::AppsChanged` ->
//! `Ui::prefetch_apps`).
//! The cached data is plain owned data (`ShellItem`'s ID list bytes and the
//! `Icon`'s pixels), so it crosses threads freely; COM objects never do.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use windows::ApplicationModel::{
    PackageCatalog, PackageInstallingEventArgs, PackageUninstallingEventArgs,
    PackageUpdatingEventArgs,
};
use windows::Foundation::TypedEventHandler;
use windows::Win32::Foundation::{HWND, LPARAM, PROPERTYKEY, WPARAM};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2, KF_FLAG_DEFAULT,
    SHGetKnownFolderItem, SIGDN_PARENTRELATIVEPARSING,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{GUID, HRESULT, Interface};

use crate::input::ShellItem;
use crate::render::{Icon, d2d};
use crate::win32::icons::shell_item_icon;
use crate::win32::messages;
use crate::win32::shortcuts::{display_name, shell_item};

/// The size icons are cached at; the picker resamples them to its row size.
/// 48 px covers its 24 px rows up to 200 % scaling.
pub(crate) const CATALOG_ICON_SIZE: u32 = 48;

/// `System.Link.TargetParsingPath`: the path or link an app starts.
/// https://learn.microsoft.com/en-us/windows/win32/properties/props-system-link-targetparsingpath
const PKEY_LINK_TARGET: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xB9B4B3FC_2B51_4A42_B5D8_324146AFCF25),
    pid: 2,
};

/// One installed app.
#[derive(Debug, Clone)]
pub struct InstalledApp {
    pub item: ShellItem,
    /// Its application id: a path, a package's id, or what it registered.
    pub id: String,
    /// The path or link it starts, empty when the shell gives none.
    pub target: String,
    /// Its icon at `CATALOG_ICON_SIZE`, or `None` when it was listed without
    /// icons (the synchronous fallback) or the shell could not render one.
    pub icon: Option<Icon>,
}

// Process state: the installed apps, once a background listing finishes. The
// listing runs off the UI thread and the picker reads it from here, so it
// cannot be passed; the worker replaces it and nothing clears it.
static CATALOG: Mutex<Option<Arc<Vec<InstalledApp>>>> = Mutex::new(None);
// Process state: where the background listing stands, so two never run at once.
// `refresh_in_background` starts it and its worker ends it, or the caller does
// when the thread cannot be spawned.
static LISTING: Mutex<Listing> = Mutex::new(Listing::Idle);

/// Where the background listing stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Listing {
    Idle,
    Running,
    /// Running, and asked for again meanwhile: what it read may already be out
    /// of date.
    Stale,
}

impl Listing {
    /// Notes a request. Returns whether the caller must start the listing.
    fn ask(&mut self) -> bool {
        let start = *self == Self::Idle;
        *self = if start { Self::Running } else { Self::Stale };
        start
    }

    /// Notes that a listing ended. Returns whether to list once more.
    fn finish(&mut self) -> bool {
        let again = *self == Self::Stale;
        *self = if again { Self::Running } else { Self::Idle };
        again
    }
}

fn listing() -> MutexGuard<'static, Listing> {
    LISTING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The cached apps, if a listing has finished.
pub(crate) fn cached() -> Option<Arc<Vec<InstalledApp>>> {
    CATALOG.lock().ok()?.clone()
}

/// Lists the apps now, on the calling (UI) thread, without icons, for a
/// picker opened before the background listing finished. Needs COM, which
/// the runtime has initialized.
pub(crate) fn list_now() -> Arc<Vec<InstalledApp>> {
    Arc::new(list(false))
}

/// Starts a background listing that replaces the cache when it is done. One
/// already running lists once more instead, however often it is asked.
pub(crate) fn refresh_in_background() {
    refresh_after(std::time::Duration::ZERO);
}

/// Like `refresh_in_background`, waiting `delay` before the initial cold scan
/// so startup animations and visible space icons do not contend with hundreds
/// of Start-menu shell icon extractions.
pub(crate) fn prefetch_after_startup() {
    let delay = if cached().is_none() {
        std::time::Duration::from_millis(1200)
    } else {
        std::time::Duration::ZERO
    };
    refresh_after(delay);
}

fn refresh_after(delay: std::time::Duration) {
    if !listing().ask() {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("plinth-app-catalog".into())
        .spawn(move || {
            if !delay.is_zero() {
                std::thread::sleep(delay);
            }
            // SAFETY: this thread initializes its own single-threaded COM
            // apartment, which the shell's folder and image APIs expect, and
            // uninitializes it once every COM object it made is dropped.
            let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
            loop {
                let apps = list(true);
                tracing::debug!(count = apps.len(), "cached the installed apps");
                if let Ok(mut catalog) = CATALOG.lock() {
                    *catalog = Some(Arc::new(apps));
                }
                if !listing().finish() {
                    break;
                }
            }
            // Decoding the icons leaves COM objects in this thread's
            // Direct2D/WIC state, which must be gone before COM is.
            d2d::release_graphics();
            if initialized {
                // SAFETY: balances the successful CoInitializeEx above.
                unsafe { CoUninitialize() };
            }
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "could not start listing the installed apps");
        *listing() = Listing::Idle;
    }
}

/// Every app in the Applications folder, sorted by name, with icons when
/// `with_icons` is set.
fn list(with_icons: bool) -> Vec<InstalledApp> {
    sorted_by_name(
        enumerate()
            .into_iter()
            .map(|(item, shell)| InstalledApp {
                id: display_name(&shell, SIGDN_PARENTRELATIVEPARSING).unwrap_or_default(),
                target: link_target(&shell).unwrap_or_default(),
                icon: with_icons
                    .then(|| shell_item_icon(&shell, CATALOG_ICON_SIZE))
                    .flatten(),
                item,
            })
            .collect(),
    )
}

/// The apps in name order, ignoring case, as the picker lists them.
fn sorted_by_name(mut apps: Vec<InstalledApp>) -> Vec<InstalledApp> {
    apps.sort_by_cached_key(|app| app.item.name.to_lowercase());
    apps
}

fn link_target(shell: &IShellItem) -> Option<String> {
    let item: IShellItem2 = shell.cast().ok()?;
    // SAFETY: the returned string is copied before it is freed with the
    // allocator the API documents.
    unsafe {
        let raw = item.GetString(&PKEY_LINK_TARGET).ok()?;
        let target = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const core::ffi::c_void));
        target
    }
}

/// Every app in the Applications folder with its live shell item. COM must be
/// initialized on the calling thread.
/// https://learn.microsoft.com/en-us/windows/win32/shell/knownfolderid (FOLDERID_AppsFolder)
fn enumerate() -> Vec<(ShellItem, IShellItem)> {
    let mut apps = Vec::new();
    // SAFETY: COM is initialized on this thread; every interface is released
    // when it goes out of scope.
    unsafe {
        let Ok(folder) =
            SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)
        else {
            tracing::warn!("cannot open the Applications folder");
            return apps;
        };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else {
            tracing::warn!("cannot enumerate the Applications folder");
            return apps;
        };
        loop {
            let mut batch = [None];
            let mut fetched = 0u32;
            if items.Next(&mut batch, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            if let Some(shell) = batch[0].take()
                && let Some(item) = shell_item(&shell)
                && !item.name.trim().is_empty()
            {
                apps.push((item, shell));
            }
        }
    }
    apps
}

/// Watches the current user's WinRT `PackageCatalog` for Store/MSIX app
/// installs, uninstalls, and updates (which write no Start-menu shortcut
/// files) and notifies the controller window when an operation completes.
/// https://learn.microsoft.com/en-us/uwp/api/windows.applicationmodel.packagecatalog.openforcurrentuser
pub(crate) struct PackageWatch {
    catalog: PackageCatalog,
    installing: Option<i64>,
    uninstalling: Option<i64>,
    updating: Option<i64>,
}

impl PackageWatch {
    /// Subscribes to current-user package lifecycle events and posts
    /// `messages::APPS_CHANGED` to `controller` whenever a package finishes
    /// installing, uninstalling, or updating. Returns `None` if WinRT package
    /// watching is unavailable.
    pub(crate) fn start(controller: HWND) -> Option<Self> {
        let catalog = match PackageCatalog::OpenForCurrentUser() {
            Ok(catalog) => catalog,
            Err(error) => {
                tracing::debug!(%error, "could not open PackageCatalog for Store app updates");
                return None;
            }
        };
        let target = controller.0 as isize;
        let mut watch = Self {
            catalog,
            installing: None,
            uninstalling: None,
            updating: None,
        };
        watch.installing = watch
            .catalog
            .PackageInstalling(&TypedEventHandler::<
                PackageCatalog,
                PackageInstallingEventArgs,
            >::new(move |_, args| {
                if let Some(args) = args.as_ref()
                    && should_refresh_for_package_event(
                        args.IsComplete().unwrap_or(false),
                        args.ErrorCode().is_ok_and(HRESULT::is_ok),
                    )
                {
                    post_apps_changed(target);
                }
                Ok(())
            }))
            .inspect_err(|error| {
                tracing::debug!(%error, "could not subscribe to PackageInstalling");
            })
            .ok();
        watch.uninstalling = watch
            .catalog
            .PackageUninstalling(&TypedEventHandler::<
                PackageCatalog,
                PackageUninstallingEventArgs,
            >::new(move |_, args| {
                if let Some(args) = args.as_ref()
                    && should_refresh_for_package_event(
                        args.IsComplete().unwrap_or(false),
                        args.ErrorCode().is_ok_and(HRESULT::is_ok),
                    )
                {
                    post_apps_changed(target);
                }
                Ok(())
            }))
            .inspect_err(|error| {
                tracing::debug!(%error, "could not subscribe to PackageUninstalling");
            })
            .ok();
        watch.updating = watch
            .catalog
            .PackageUpdating(
                &TypedEventHandler::<PackageCatalog, PackageUpdatingEventArgs>::new(
                    move |_, args| {
                        if let Some(args) = args.as_ref()
                            && should_refresh_for_package_event(
                                args.IsComplete().unwrap_or(false),
                                args.ErrorCode().is_ok_and(HRESULT::is_ok),
                            )
                        {
                            post_apps_changed(target);
                        }
                        Ok(())
                    },
                ),
            )
            .inspect_err(|error| {
                tracing::debug!(%error, "could not subscribe to PackageUpdating");
            })
            .ok();
        if watch.installing.is_none() && watch.uninstalling.is_none() && watch.updating.is_none() {
            return None;
        }
        Some(watch)
    }
}

impl Drop for PackageWatch {
    fn drop(&mut self) {
        if let Some(token) = self.installing.take() {
            let _ = self.catalog.RemovePackageInstalling(token);
        }
        if let Some(token) = self.uninstalling.take() {
            let _ = self.catalog.RemovePackageUninstalling(token);
        }
        if let Some(token) = self.updating.take() {
            let _ = self.catalog.RemovePackageUpdating(token);
        }
    }
}

/// Whether a `PackageCatalog` event callback marks a completed, successful
/// package change worth refreshing the installed-apps catalog for.
fn should_refresh_for_package_event(is_complete: bool, error_ok: bool) -> bool {
    is_complete && error_ok
}

fn post_apps_changed(controller: isize) {
    // SAFETY: posting our private message to the controller HWND; if the
    // window is already gone during teardown, Windows rejects it harmlessly.
    unsafe {
        let _ = PostMessageW(
            Some(HWND(controller as *mut core::ffi::c_void)),
            messages::APPS_CHANGED,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> InstalledApp {
        InstalledApp {
            id: String::new(),
            target: String::new(),
            item: ShellItem {
                name: name.into(),
                path: None,
                id_list: Vec::new(),
            },
            icon: None,
        }
    }

    #[test]
    fn sorted_by_name_orders_ignoring_case() {
        let apps = sorted_by_name(vec![app("banana"), app("Apple"), app("cherry")]);
        assert_eq!(
            apps.iter()
                .map(|app| app.item.name.as_str())
                .collect::<Vec<_>>(),
            ["Apple", "banana", "cherry"]
        );
    }

    /// An installer can add a shortcut the running listing has gone past.
    #[test]
    fn a_request_during_a_listing_runs_it_once_more() {
        let mut state = Listing::Idle;
        assert!(state.ask(), "the first request starts it");
        assert!(!state.ask() && !state.ask(), "one thread at a time");
        assert!(state.finish(), "listed once more for both");
        assert!(!state.finish());
        assert_eq!(state, Listing::Idle);
        assert!(state.ask(), "a later request starts it again");
    }

    #[test]
    fn package_events_refresh_only_on_completed_success() {
        assert!(should_refresh_for_package_event(true, true));
        assert!(!should_refresh_for_package_event(false, true));
        assert!(!should_refresh_for_package_event(true, false));
        assert!(!should_refresh_for_package_event(false, false));
    }

    #[test]
    fn package_watch_subscribes_and_unsubscribes_cleanly() {
        // SAFETY: initialize STA COM for this test thread if not already
        // initialized, balancing with CoUninitialize after PackageWatch drops.
        let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let watch = PackageWatch::start(HWND(std::ptr::null_mut()));
        assert!(
            watch.is_some(),
            "PackageCatalog::OpenForCurrentUser should succeed at Medium IL"
        );
        let watch = watch.unwrap();
        assert!(watch.installing.is_some());
        assert!(watch.uninstalling.is_some());
        assert!(watch.updating.is_some());
        drop(watch);
        if initialized {
            // SAFETY: balances the successful CoInitializeEx above.
            unsafe { CoUninitialize() };
        }
    }

    #[test]
    fn a_background_refresh_fills_the_cache() {
        refresh_in_background();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while *listing() != Listing::Idle && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let apps = cached().expect("the listing finished");
        assert!(!apps.is_empty(), "every Windows install has some apps");
        assert!(apps.iter().all(|app| !app.item.id_list.is_empty()));
        // Store apps have no filesystem path; they must still be listed.
        assert!(
            apps.iter().any(|app| app.item.path.is_none()),
            "Store apps are listed"
        );
        assert!(
            apps.iter().any(|app| app.icon.is_some()),
            "icons are cached"
        );
        let names: Vec<String> = apps
            .iter()
            .map(|app| app.item.name.to_lowercase())
            .collect();
        assert!(names.is_sorted(), "sorted by name");
    }
}
