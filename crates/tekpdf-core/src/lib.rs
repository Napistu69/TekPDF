//! TekPDF core: everything on the Rust side that is not the window.
//! Kept free of Tauri so every piece can be tested headless and run by "TekPDF --diagnose".
pub mod annots;
pub mod cli;
pub mod diagnose;
pub mod engine;
pub mod files;
pub mod fixtures;
pub mod forms;
pub mod limits;
pub mod model;
pub mod pages;
pub mod reading;
pub mod security;
pub mod session;
pub mod settings;
pub mod signatures;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const APP_NAME: &str = "TekPDF";
pub const REPO: &str = "Napistu69/TekPDF";
