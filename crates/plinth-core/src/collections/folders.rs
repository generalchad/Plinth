//! The user's own folders, which New collection opens a lens on (ROADMAP
//! D62).

use std::path::PathBuf;

use crate::view::ViewMode;

/// A folder Windows gives every user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StandardFolder {
    Downloads,
    Documents,
    Pictures,
    Music,
    Videos,
}

impl StandardFolder {
    /// Every folder, in the order they are listed.
    pub const ALL: [Self; 5] = [
        Self::Downloads,
        Self::Documents,
        Self::Pictures,
        Self::Music,
        Self::Videos,
    ];

    /// What the list calls it, and the title of the lens on it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Downloads => "Downloads",
            Self::Documents => "Documents",
            Self::Pictures => "Pictures",
            Self::Music => "Music",
            Self::Videos => "Videos",
        }
    }

    /// The view its lens opens in unless the user picks another: large
    /// thumbnails for what is known by its looks, and rows with the size and
    /// date for the rest.
    pub(super) fn view(self) -> ViewMode {
        match self {
            Self::Downloads | Self::Documents | Self::Music => ViewMode::Content,
            Self::Pictures | Self::Videos => ViewMode::LargeIcons,
        }
    }
}

/// A folder a new lens can show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderFacts {
    pub folder: StandardFolder,
    pub path: PathBuf,
    /// The title of a lens that shows it already, if one does.
    pub lens: Option<String>,
}

impl FolderFacts {
    /// What the review says of it, where an app collection has its check list.
    pub(super) fn note(&self) -> String {
        let mut note = format!(
            "A lens shows everything in your {} folder and keeps up as files come and go. Your \
             files stay where they are.\n\n{}",
            self.folder.name(),
            self.path.display()
        );
        if let Some(lens) = &self.lens {
            note.push_str(&format!(
                "\n\nThe lens \u{201C}{lens}\u{201D} shows this folder already. You can still \
                 open another."
            ));
        }
        note
    }
}
