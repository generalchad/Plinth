//! Reads a folder once, off the UI thread, for a picture of a lens before it
//! opens. A lens that is open has a watch (`folder_watch`) instead.

use std::path::{Path, PathBuf};
use std::sync::mpsc;

use plinth_core::{LensBuilder, LensList};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_NULL};

use crate::error::PlatformError;
use crate::win32::folder_list::{fill_folder_sizes, list_folder};
use crate::win32::onedrive::is_onedrive_folder;
use crate::win32::runtime;

/// One folder being read. Dropping it does not wait for a slow folder: the
/// thread ends by itself.
pub struct FolderPeek(mpsc::Receiver<LensList>);

impl FolderPeek {
    /// Starts reading `folder`, for a lens `builder` lists. The UI thread gets
    /// a message, which does nothing itself, once `take` has the list.
    pub fn start(folder: PathBuf, builder: LensBuilder) -> Self {
        let (done, list) = mpsc::channel();
        let target = runtime::controller_window().map(|window| window.0 as isize);
        let read = move || {
            // SAFETY: this thread enters a COM apartment of its own, which the
            // shell calls behind a listing expect.
            let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
            match list_of(&folder, builder) {
                Ok(list) => {
                    let _ = done.send(list);
                    wake(target);
                }
                Err(error) => {
                    tracing::debug!(%error, folder = %folder.display(), "no picture of the folder");
                }
            }
            if initialized {
                // SAFETY: balances the CoInitializeEx above.
                unsafe { CoUninitialize() };
            }
        };
        let spawned = std::thread::Builder::new()
            .name("plinth-folder-peek".into())
            .spawn(read);
        if let Err(error) = spawned {
            tracing::warn!(%error, "could not start reading a folder");
        }
        Self(list)
    }

    /// The list, once, when the folder has been read. A folder that cannot be
    /// read never has one.
    pub fn take(&self) -> Option<LensList> {
        self.0.try_recv().ok()
    }
}

/// Files that are only online keep that mark, so drawing them never downloads
/// them.
fn list_of(folder: &Path, mut builder: LensBuilder) -> Result<LensList, PlatformError> {
    let resolved = std::fs::canonicalize(folder).ok();
    let in_onedrive = is_onedrive_folder(folder, resolved.as_deref());
    builder.set_in_onedrive(in_onedrive);
    let mut entries = list_folder(folder, in_onedrive)?;
    fill_folder_sizes(&mut entries);
    Ok(builder.listed(entries))
}

fn wake(target: Option<isize>) {
    let Some(target) = target else {
        return;
    };
    // SAFETY: posting takes no pointers; a window that has gone just fails.
    let _ = unsafe {
        PostMessageW(
            Some(HWND(target as *mut core::ffi::c_void)),
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
        )
    };
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use plinth_core::{Desktop, LensRules};

    use super::*;

    fn builder() -> LensBuilder {
        let ids = Desktop::default().reserve_item_ids();
        LensBuilder::new(LensRules::default(), ids, &[])
    }

    #[test]
    #[ignore = "requires Everything 1.5 indexing the checkout"]
    fn a_lens_listing_combines_indexed_folder_sizes_with_file_lengths() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        for path in [
            root.to_path_buf(),
            root.to_string_lossy().replace('\\', "/").into(),
        ] {
            let list = list_of(&path, builder()).unwrap();
            let size = |name: &str| {
                list.items
                    .iter()
                    .find(|item| item.path == path.join(name))
                    .unwrap()
                    .size
            };
            assert_eq!(
                size("Cargo.toml"),
                Some(root.join("Cargo.toml").metadata().unwrap().len())
            );
            assert!(size("src").is_some_and(|bytes| bytes > 0), "{path:?}");
        }
    }

    #[test]
    fn a_folder_is_read_once_in_the_lenss_order() {
        let folder = std::env::temp_dir().join(format!("plinth-peek-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["b 10.txt", "b 2.txt", "a.png"] {
            std::fs::write(folder.join(name), "x").unwrap();
        }
        let peek = FolderPeek::start(folder.clone(), builder());
        let list = peek.0.recv_timeout(Duration::from_secs(20)).unwrap();
        let names = list.items.iter().map(|item| item.path.file_name().unwrap());
        let names: Vec<_> = names.map(|name| name.to_string_lossy()).collect();
        assert_eq!(names, ["a.png", "b 2.txt", "b 10.txt"]);
        assert!(peek.take().is_none(), "only once");
        let _ = std::fs::remove_dir_all(&folder);

        let gone = FolderPeek::start(folder, builder());
        assert!(gone.0.recv_timeout(Duration::from_secs(20)).is_err());
        assert!(gone.take().is_none());
    }
}
