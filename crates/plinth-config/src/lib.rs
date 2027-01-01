#![forbid(unsafe_code)]

pub mod color_scheme_file;
pub mod effect_file;
pub mod error;
pub mod icons;
pub mod layout_template;
mod migrate_legacy;
pub mod pack;
pub mod policy;
pub mod schema;
pub mod settings_backup;
pub mod snapshot;
pub mod store;
pub mod theme_file;

pub use color_scheme_file::ColorSchemeFile;
pub use effect_file::{EffectFile, EffectPack};
pub use error::ConfigError;
pub use icons::{ICON_SETS, IconSetSpec, IconStore, default_set, icon_set};
pub use layout_template::{
    ExpandReport, KnownFolders, LayoutApplyWhen, LayoutTemplateFile, LoadedLayoutTemplate,
    MAX_TEMPLATE_PATH_CHARS, PathExpandError,
};
pub use pack::{PackHeader, PackKind};
pub use policy::{
    LayoutTemplateMode, MAX_POLICY_TEXT_LEN, POLICIES, POLICY_SUBKEY, Policy, PolicyInput,
    PolicyKey, PolicySpec, PolicyValueKind,
};
pub use schema::{
    AUTO_HIDE_IDLE_SECS_RANGE, CURRENT_VERSION, Config, IconDownloads, NEW_SPACE_SIZE_RANGE,
    NewLens, NewSpaceIcon, OpenClickMode, PageTransition, PrivacyChoices, WindowSettings,
};
pub use settings_backup::SettingsBackup;
pub use snapshot::{AUTO_FILE_PREFIX, AUTO_RETENTION_LIMIT, SnapshotFile, prune_automatic};
pub use store::ConfigStore;
pub use theme_file::ThemeFile;
