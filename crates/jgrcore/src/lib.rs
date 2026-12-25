//! JG Reboots engine. Everything here works without a window: the Tauri app (`jgrapp`)
//! only exposes it to the UI. The contract with the UI is described in docs/API.md.
//!
//! - [`catalog`]: the app catalog (categories, packs, apps and where each one comes from).
//! - [`profile`]: saved selections of apps, and the `.jgr` export format.
//! - [`winget`]: building winget command lines and reading what winget says back.
//! - [`install`]: installing one app (winget or a checked direct download).
//! - [`queue`]: installing a batch, one app at a time, with progress and a result per app.
//! - [`log`]: the error log written for every batch.
//! - [`detect`]: which catalog apps are already installed.
//! - [`icons`]: app icons, fetched from each vendor's site and cached.

pub mod backup;
pub mod cache;
pub mod catalog;
pub mod detect;
pub mod diag;
pub mod elevated;
pub mod fsutil;
pub mod github;
pub mod health;
pub mod history;
pub mod icons;
pub mod install;
pub mod inventory;
pub mod locate;
pub mod log;
pub mod maintenance;
pub mod pending;
pub mod power;
pub mod proc;
pub mod profile;
pub mod programs;
pub mod queue;
pub mod recipes;
pub mod registry;
pub mod report;
pub mod scripts;
pub mod startup;
pub mod steps;
pub mod theme;
pub mod tweaks;
pub mod windows_mods;
pub mod winget;

pub use catalog::{App, Catalog, Category, Pack, Source};
pub use install::{InstallEvent, InstallOutcome, Installer, Phase};
pub use profile::{Profile, ProfileFile, ProfileStore};
pub use queue::{Batch, BatchItem, BatchState, CancelToken, ItemStatus};
pub use winget::ErrorKind;

/// Errors that cross into the UI. Install failures are not errors of this type: they are
/// results ([`queue::ItemStatus::Failed`]) so one failing app never stops the batch.
#[derive(Debug, thiserror::Error, serde::Serialize)]
#[serde(tag = "kind", content = "message", rename_all = "camelCase")]
pub enum Error {
    #[error("{0}")]
    Io(String),
    #[error("invalid catalog: {0}")]
    Catalog(String),
    #[error("invalid profile: {0}")]
    Profile(String),
    #[error("a batch is already running")]
    Busy,
    #[error("{0}")]
    Other(String),
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
