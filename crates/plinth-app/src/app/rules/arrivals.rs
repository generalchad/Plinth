//! A full listing establishes the baseline. Only new names can enter the
//! settling queue, so an edit to a file already on the desktop never moves it.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use plinth_platform::{DesktopFile, sample_desktop_file, upper_name};

use crate::storage::same_folder;

const RETURN_GRACE: Duration = Duration::from_secs(15);
const MAX_BUSY_SAMPLES: u8 = 12;

#[derive(Default)]
pub(in crate::app) struct DesktopRules {
    folder: Option<PathBuf>,
    known: HashSet<OsString>,
    pending: HashMap<OsString, Arrival>,
    returned: HashMap<OsString, Instant>,
}

struct Arrival {
    path: PathBuf,
    previous: Option<DesktopFile>,
    busy: u8,
}

pub(in crate::app) fn partial(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        ["tmp", "crdownload", "part"]
            .iter()
            .any(|suffix| ext.eq_ignore_ascii_case(suffix))
    })
}

impl DesktopRules {
    pub(super) fn listing(
        &mut self,
        folder: &Path,
        paths: impl Iterator<Item = PathBuf>,
        locked: bool,
    ) {
        let baseline = !self.watching(folder);
        if baseline {
            *self = Self {
                folder: Some(folder.to_owned()),
                ..Self::default()
            };
        }
        self.returned
            .retain(|_, time| time.elapsed() < RETURN_GRACE);
        let mut known = HashSet::new();
        for path in paths {
            if !path
                .parent()
                .is_some_and(|parent| same_folder(parent, folder))
                || partial(&path)
            {
                continue;
            }
            let Some(name) = path.file_name().map(upper_name) else {
                continue;
            };
            if !baseline
                && !locked
                && !self.known.contains(&name)
                && !self.returned.contains_key(&name)
            {
                self.pending.insert(
                    name.clone(),
                    Arrival {
                        path,
                        previous: None,
                        busy: 0,
                    },
                );
            }
            known.insert(name);
        }
        self.pending.retain(|key, _| !locked && known.contains(key));
        self.known = known;
    }

    pub(super) fn watching(&self, folder: &Path) -> bool {
        self.folder
            .as_ref()
            .is_some_and(|root| same_folder(root, folder))
    }

    pub(super) fn waiting(&self) -> bool {
        !self.pending.is_empty()
    }

    /// A manual review takes ownership of its rows, including unchecked ones.
    /// The watch may have queued the name or may still be posting its listing.
    pub(super) fn reviewed(&mut self, path: &Path) {
        if self.folder.is_some()
            && let Some(key) = path.file_name().map(upper_name)
        {
            self.pending.remove(&key);
            self.known.insert(key);
        }
    }

    pub(super) fn settled(&mut self) -> Vec<(PathBuf, DesktopFile)> {
        let mut ready = Vec::new();
        self.pending.retain(|_, arrival| {
            let sample = sample_desktop_file(&arrival.path);
            let previous = std::mem::replace(&mut arrival.previous, sample);
            match sample {
                Some(file) if previous == sample => {
                    ready.push((arrival.path.clone(), file));
                    false
                }
                Some(_) => true,
                None => {
                    arrival.busy += 1;
                    arrival.busy < MAX_BUSY_SAMPLES
                }
            }
        });
        ready.sort_by(|a, b| a.0.cmp(&b.0));
        ready
    }

    pub(in crate::app) fn remember_return(&mut self, path: &Path) {
        if path.parent().is_some_and(|parent| self.watching(parent)) {
            self.remember_drag(path);
        }
    }

    /// Explorer reports the effect of a drag but does not name its destination.
    pub(in crate::app) fn remember_drag(&mut self, path: &Path) {
        if self.folder.is_some()
            && let Some(key) = path.file_name().map(upper_name)
        {
            self.pending.remove(&key);
            self.returned
                .retain(|_, time| time.elapsed() < RETURN_GRACE);
            self.returned.insert(key, Instant::now());
        }
    }
}
