//! The file types Plinth groups by, as `*`/`?` name patterns: a lens's filter
//! tabs (ROADMAP D45) and the desktop cleanup (ROADMAP D54) share them.

pub const PICTURES: &[&str] = &[
    "*.jpg", "*.jpeg", "*.png", "*.gif", "*.bmp", "*.webp", "*.heic", "*.heif", "*.tif", "*.tiff",
    "*.svg", "*.ico",
];

pub const DOCUMENTS: &[&str] = &[
    "*.pdf", "*.doc", "*.docx", "*.xls", "*.xlsx", "*.ppt", "*.pptx", "*.odt", "*.ods", "*.odp",
    "*.rtf", "*.txt", "*.md", "*.csv",
];

pub const VIDEOS: &[&str] = &[
    "*.mp4", "*.m4v", "*.mov", "*.mkv", "*.avi", "*.wmv", "*.webm", "*.mpg", "*.mpeg",
];

pub const MUSIC: &[&str] = &[
    "*.mp3", "*.m4a", "*.aac", "*.flac", "*.wav", "*.ogg", "*.opus", "*.wma",
];
