//! Pure classification of `Command` variants for the desktop lock and
//! derived-view revision tracking.

use super::Command;
use crate::desktop::Desktop;
use crate::id::SpaceId;
use crate::space::Space;
use crate::template::LayoutTemplateMode;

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
            | Self::RestoreItemOrder { .. }
            | Self::SetSpaceFilter { .. }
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
            | Self::RestoreItemOrder { .. }
            | Self::SetSpaceFilter { .. }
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
            | Self::RestoreItemOrder { .. }
            | Self::SetSpaceFilter { .. }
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

impl Desktop {
    /// Whether an active layout template (`Locked` or `Flexible`, ROADMAP F-84,
    /// D48) refuses `command` on any targeted template space while leaving
    /// user-owned spaces untouched. Exhaustive with no wildcard so new
    /// `Command` variants must classify themselves explicitly.
    pub(crate) fn refused_by_template_lock(&self, command: &Command) -> bool {
        if self.template_lock_mode() == LayoutTemplateMode::Unlocked {
            return false;
        }
        let is_locked = |id: SpaceId| self.template_space_mode(id) == LayoutTemplateMode::Locked;
        let is_managed = |id: SpaceId| self.is_template_space(id);
        let group_has_locked = |id: SpaceId| {
            if is_locked(id) {
                return true;
            }
            let Some(group) = self.space(id).and_then(Space::tab).map(|t| t.group) else {
                return false;
            };
            self.spaces()
                .iter()
                .any(|space| space.tab().is_some_and(|t| t.group == group) && is_locked(space.id))
        };
        let item_in_managed = |item_id| self.space_containing(item_id).is_some_and(is_managed);
        let item_in_locked = |item_id| self.space_containing(item_id).is_some_and(is_locked);

        match command {
            // Template owns existence, lens target/view, and normal-space
            // membership in both Locked and Flexible modes.
            Command::DeleteSpace { id }
            | Command::SetLensFolder { id, .. }
            | Command::SetLensView { id, .. }
            | Command::SetSpaceFilter { id, .. } => is_managed(*id),
            Command::AddItem { space, .. } => is_managed(*space),
            Command::RemoveItem { id }
            | Command::RenameItem { id, .. }
            | Command::MoveToDesktop { item: id } => item_in_managed(*id),
            Command::MoveItem { id, target } => item_in_managed(*id) || is_managed(*target),
            Command::RestoreSpaces { spaces } => spaces.iter().any(|(id, _)| is_managed(*id)),

            // Arrangement, rename, lock toggle, tabs, monitor/page moves, and
            // ordering are refused only in Locked mode; Flexible lets the user
            // arrange template spaces freely.
            Command::RenameSpace { id, .. }
            | Command::SetLensTitle { id, .. }
            | Command::MoveSpace { id, .. }
            | Command::SetSpaceRect { id, .. }
            | Command::PlaceSpace { id, .. }
            | Command::ResizeSpace { id, .. }
            | Command::FitToContents { id, .. }
            | Command::FitLensColumns { id, .. }
            | Command::SortSpace { id, .. }
            | Command::ToggleLock { id }
            | Command::AutoArrange { id }
            | Command::DetachTab { id, .. }
            | Command::ReorderTab { id, .. }
            | Command::SetSpaceMonitor { id, .. }
            | Command::MoveSpaceToPage { id, .. }
            | Command::SetSpacePinned { id, .. } => is_locked(*id),
            Command::MoveSpaces { ids, .. } => ids.iter().any(|id| is_locked(*id)),
            Command::MergeSpaces { source, target, .. } => {
                group_has_locked(*source) || group_has_locked(*target)
            }
            Command::ReorderItem { id, .. } => item_in_locked(*id),
            Command::ReorderItems { ids, .. } => ids.first().copied().is_some_and(item_in_locked),
            Command::DeletePage { id } => self
                .spaces()
                .iter()
                .any(|space| space.page() == Some(*id) && is_locked(space.id)),

            // User-space creation, background refreshes, SnapAll (skips Locked
            // template spaces in place), loose desktop layer, and non-structural
            // presentation/fold/privacy/page switches remain allowed.
            Command::CreateSpace { .. }
            | Command::CreateLens { .. }
            | Command::SyncLens { .. }
            | Command::SetSpaceView { .. }
            | Command::SetSpaceTabs { .. }
            | Command::SetSpacePage { .. }
            | Command::SetSpaceIcon { .. }
            | Command::SetSpacePrivacy { .. }
            | Command::SetSpaceExcludeCapture { .. }
            | Command::SetSpaceNeverHide { .. }
            | Command::KeepSize { .. }
            | Command::ResumeAutoSize { .. }
            | Command::Reflow { .. }
            | Command::CustomizeSpace { .. }
            | Command::SetSpaceLook { .. }
            | Command::SetSpaceSettings { .. }
            | Command::RestoreItemOrder { .. }
            | Command::ToggleFold { .. }
            | Command::SetFolded { .. }
            | Command::SetSpaceFold { .. }
            | Command::SetSpaceAnimations { .. }
            | Command::SelectTab { .. }
            | Command::RefreshItemFacts { .. }
            | Command::SnapAll
            | Command::SyncDesktop { .. }
            | Command::SetDesktopItemPosition { .. }
            | Command::SetDesktopLocked { .. }
            | Command::ApplyMonitorTopology { .. }
            | Command::CreatePage { .. }
            | Command::RenamePage { .. }
            | Command::SwitchPage { .. }
            | Command::RestorePages { .. } => false,
        }
    }
}
