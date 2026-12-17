//! UpdateHub — Universal Software Update Manager for Windows.
//!
//! 100% native Rust desktop application built with `egui`/`eframe` (`wgpu`), `tokio`,
//! `reqwest`, `rusqlite`, `windows-rs`, and official `winget` integration.

pub mod app;
pub mod core;
pub mod database;
pub mod integrations;
pub mod self_update;
pub mod services;
pub mod ui;
pub mod utils;

pub const APP_NAME: &str = "UpdateHub";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
