//! Shared, GUI-free core of Dirin.
//!
//! Everything here is plain data and OS-level commands, so the desktop app,
//! the MCP server and the tests all run the same code.

pub mod audio;
pub mod capture;
pub mod diagnose;
pub mod engine;
pub mod guest;
pub mod hostops;
pub mod ini;
pub mod keys;
pub mod mcp;
pub mod messenger;
pub mod netinfo;
pub mod paths;
pub mod router;
pub mod settings;
pub mod sharecode;
pub mod state;
pub mod wgconf;

pub const APP_NAME: &str = "Dirin";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const APP_TAGLINE_FA: &str = "شبکه‌ی خودت، از هر جا";
pub const ORG_NAME: &str = "PersianBearStudio";
pub const REPO_URL: &str = "https://github.com/PersianBearStudio/dirin";
pub const ORG_GITHUB_URL: &str = "https://github.com/PersianBearStudio";
pub const ORG_WEBSITE_URL: &str =
    "https://pearsianbearstudio.persianbearstudio.workers.dev";
pub const LICENSE_NAME: &str = "GPL-3.0-or-later";

/// True when this build runs on Windows.
pub fn is_windows() -> bool {
    cfg!(windows)
}
