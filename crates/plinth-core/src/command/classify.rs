//! Pure classification of `Command` variants for the desktop lock and
//! derived-view revision tracking.

use super::Command;

impl Command {
    /// Whether this command purely arranges, so the desktop lock refuses it
    /// (ROADMAP D57). A command that is half of a file operation (`AddItem`,
    /// `MoveItem`, `RemoveItem`, `RenameItem`, `DeleteSpace`, `MoveToDesktop`),
    /// that restores an earlier state (`RestoreSpaces`), or that also runs
    /// automatically (`SyncLens`, `Reflow`, `KeepSize`, ...) passes here: the
    /// app refuses the user's action before any file is touched, and core must
    /// never leave a file operation half done. Exhaustive with no wildcard so
    /// new variants must opt in or out explicitly.
    pub fn arranges(&self) -> bool {
        match self {
            Self::CreateSpace { .. }
            | Self::CreateLens { .. }
            | Self::MoveSpace { .. }
            | Self::MoveSpaces { .. }
            | Self::SetSpaceRect { .. }
            | Self::PlaceSpace { .. }
            | Self::ResizeSpace { .. }
            | Self::FitToContents { .. }
            | Self::FitLensColumns { .. }
            | Self::SortSpace { .. }
            | Self::ToggleLock { .. }
            | Self::MergeSpaces { .. }
            | Self::DetachTab { .. }
            | Self::ReorderTab { .. }
            | Self::ReorderItem { .. }
            | Self::ReorderItems { .. }
            | Self::AutoArrange { .. }
            | Self::SnapAll
            | Self::SetDesktopItemPosition { .. }
            | Self::SetSpaceMonitor { .. }
            | Self::CreatePage { .. }
            | Self::RenamePage { .. }
            | Self::DeletePage { .. }
            | Self::MoveSpaceToPage { .. }
            | Self::SetSpacePinned { .. } => true,
            Self::SetLensFolder { .. }
            | Self::SetLensTitle { .. }
            | Self::SetLensView { .. }
            | Self::SyncLens { .. }
            | Self::DeleteSpace { .. }
            | Self::RenameSpace { .. }
            | Self::SetSpaceView { .. }
            | Self::SetSpaceTabs { .. }
            | Self::SetSpacePage { .. }
            | Self::SetSpaceIcon { .. }
            | Self::SetSpacePrivacy { .. }
            | Self::SetSpaceExcludeCapture { .. }
            | Self::SetSpaceNeverHide { .. }
            | Self::KeepSize { .. }
            | Self::ResumeAutoSize { .. }
            | Self::Reflow { .. }
            | Self::CustomizeSpace { .. }
            | Self::SetSpaceLook { .. }
            | Self::SetSpaceSettings { .. }
            | Self::RestoreSpaces { .. }
            | Self::ToggleFold { .. }
            | Self::SetFolded { .. }
            | Self::SetSpaceFold { .. }
            | Self::SetSpaceAnimations { .. }
            | Self::SelectTab { .. }
            | Self::AddItem { .. }
            | Self::RemoveItem { .. }
            | Self::MoveItem { .. }
            | Self::RenameItem { .. }
            | Self::RefreshItemFacts { .. }
            | Self::SyncDesktop { .. }
            | Self::MoveToDesktop { .. }
            | Self::SetDesktopLocked { .. }
            | Self::ApplyMonitorTopology { .. }
            | Self::SwitchPage { .. }
            | Self::RestorePages { .. } => false,
        }
    }

    /// Whether a workplace policy lock (`LockSpaces`, ROADMAP F-83, D48)
    /// refuses this command directly at `Desktop::apply_with_layout`: every
    /// arranging command plus deleting/renaming spaces, re-pointing lenses,
    /// unlocking the desktop, or restoring layout snapshots. Background
    /// refreshes (`SyncLens`, `SyncDesktop`, `Reflow`, `ApplyMonitorTopology`)
    /// and non-arranging view/fold/tab/privacy controls stay allowed.
    /// Exhaustive with no wildcard so new variants must opt in or out.
    pub fn refused_by_policy_lock(&self) -> bool {
        if self.arranges() {
            return true;
        }
        match self {
            Self::DeleteSpace { .. }
            | Self::RenameSpace { .. }
            | Self::SetLensFolder { .. }
            | Self::SetLensTitle { .. }
            | Self::SetDesktopLocked { .. }
            | Self::RestoreSpaces { .. }
            | Self::RestorePages { .. } => true,
            Self::CreateSpace { .. }
            | Self::CreateLens { .. }
            | Self::SetLensView { .. }
            | Self::SyncLens { .. }
            | Self::SetSpaceView { .. }
            | Self::SetSpaceTabs { .. }
            | Self::SetSpacePage { .. }
            | Self::SetSpaceIcon { .. }
            | Self::SetSpacePrivacy { .. }
            | Self::SetSpaceExcludeCapture { .. }
            | Self::SetSpaceNeverHide { .. }
            | Self::MoveSpace { .. }
            | Self::MoveSpaces { .. }
            | Self::SetSpaceRect { .. }
            | Self::PlaceSpace { .. }
            | Self::ResizeSpace { .. }
            | Self::FitToContents { .. }
            | Self::FitLensColumns { .. }
            | Self::KeepSize { .. }
            | Self::ResumeAutoSize { .. }
            | Self::Reflow { .. }
            | Self::SortSpace { .. }
            | Self::CustomizeSpace { .. }
            | Self::SetSpaceLook { .. }
            | Self::SetSpaceSettings { .. }
            | Self::ToggleLock { .. }
            | Self::ToggleFold { .. }
            | Self::SetFolded { .. }
            | Self::SetSpaceFold { .. }
            | Self::SetSpaceAnimations { .. }
            | Self::MergeSpaces { .. }
            | Self::DetachTab { .. }
            | Self::SelectTab { .. }
            | Self::ReorderTab { .. }
            | Self::AddItem { .. }
            | Self::RemoveItem { .. }
            | Self::MoveItem { .. }
            | Self::ReorderItem { .. }
            | Self::ReorderItems { .. }
            | Self::RenameItem { .. }
            | Self::RefreshItemFacts { .. }
            | Self::AutoArrange { .. }
            | Self::SnapAll
            | Self::SyncDesktop { .. }
            | Self::MoveToDesktop { .. }
            | Self::SetDesktopItemPosition { .. }
            | Self::SetSpaceMonitor { .. }
            | Self::ApplyMonitorTopology { .. }
            | Self::CreatePage { .. }
            | Self::RenamePage { .. }
            | Self::DeletePage { .. }
            | Self::SwitchPage { .. }
            | Self::MoveSpaceToPage { .. }
            | Self::SetSpacePinned { .. } => false,
        }
    }

    /// Whether this command can add, remove, reorder, rename, or update facts
    /// of items inside a space. Exhaustive with no wildcard so new variants must
    /// opt in or out explicitly.
    pub(crate) fn mutates_items(&self) -> bool {
        match self {
            Self::CreateSpace { .. }
            | Self::CreateLens { .. }
            | Self::SetSpaceView { .. }
            | Self::SortSpace { .. }
            | Self::RestoreSpaces { .. }
            | Self::SetLensFolder { .. }
            | Self::SyncLens { .. }
            | Self::AddItem { .. }
            | Self::RemoveItem { .. }
            | Self::MoveItem { .. }
            | Self::ReorderItem { .. }
            | Self::ReorderItems { .. }
            | Self::RenameItem { .. }
            | Self::RefreshItemFacts { .. }
            | Self::MoveToDesktop { .. } => true,
            Self::DeleteSpace { .. }
            | Self::RenameSpace { .. }
            | Self::SetSpaceTabs { .. }
            | Self::SetSpacePage { .. }
            | Self::SetSpaceIcon { .. }
            | Self::SetSpacePrivacy { .. }
            | Self::SetSpaceExcludeCapture { .. }
            | Self::SetSpaceNeverHide { .. }
            | Self::MoveSpace { .. }
            | Self::MoveSpaces { .. }
            | Self::SetSpaceRect { .. }
            | Self::PlaceSpace { .. }
            | Self::ResizeSpace { .. }
            | Self::FitToContents { .. }
            | Self::FitLensColumns { .. }
            | Self::KeepSize { .. }
            | Self::ResumeAutoSize { .. }
            | Self::Reflow { .. }
            | Self::CustomizeSpace { .. }
            | Self::SetSpaceLook { .. }
            | Self::SetSpaceSettings { .. }
            | Self::ToggleLock { .. }
            | Self::ToggleFold { .. }
            | Self::SetFolded { .. }
            | Self::SetSpaceFold { .. }
            | Self::SetSpaceAnimations { .. }
            | Self::MergeSpaces { .. }
            | Self::DetachTab { .. }
            | Self::SelectTab { .. }
            | Self::ReorderTab { .. }
            | Self::SetLensTitle { .. }
            | Self::SetLensView { .. }
            | Self::AutoArrange { .. }
            | Self::SnapAll
            | Self::SyncDesktop { .. }
            | Self::SetDesktopItemPosition { .. }
            | Self::SetDesktopLocked { .. }
            | Self::SetSpaceMonitor { .. }
            | Self::ApplyMonitorTopology { .. }
            | Self::CreatePage { .. }
            | Self::RenamePage { .. }
            | Self::DeletePage { .. }
            | Self::SwitchPage { .. }
            | Self::MoveSpaceToPage { .. }
            | Self::SetSpacePinned { .. }
            | Self::RestorePages { .. } => false,
        }
    }
}
