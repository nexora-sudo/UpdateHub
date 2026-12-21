#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! UpdateHub executable entry point.

use anyhow::{Context, Result};
use eframe::{NativeOptions, Renderer};
use std::sync::Arc;
use tracing::{error, info};
use updatehub::app::UpdateHubApp;
use updatehub::database::Database;
use updatehub::services::logging::init_logging;
use updatehub::ui::icons::generate_window_icon;
use updatehub::utils::i18n::I18n;
use updatehub::utils::paths::{database_path, resolve_storage_dir};

fn main() -> Result<()> {
    // Clean up any `.exe.old` binary left behind after a completed self-update swap.
    updatehub::self_update::installer::cleanup_previous_binary();

    let storage_dir = resolve_storage_dir();
    let db_path = database_path(&storage_dir);
    let db = Database::open(&db_path).with_context(|| {
        format!(
            "Failed to initialize SQLite database at {}",
            db_path.display()
        )
    })?;

    let mut settings = db.load_settings().unwrap_or_default();
    settings.storage_dir = storage_dir.clone();

    if let Err(err) = init_logging(&storage_dir, &settings.log_level) {
        eprintln!("Warning: could not initialize file logging: {err}");
    }

    info!(
        version = updatehub::APP_VERSION,
        storage = %storage_dir.display(),
        "Launching UpdateHub"
    );

    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .max_blocking_threads(4)
            .thread_name("updatehub-async")
            .build()
            .context("Failed to initialize Tokio multi-thread runtime")?,
    );

    let mut wgpu_options = eframe::egui_wgpu::WgpuConfiguration::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(ref mut create_new) = wgpu_options.wgpu_setup {
        // Prefer low-power integrated GPU so UpdateHub stays ultra-lightweight on laptops/desktops.
        create_new.power_preference = wgpu::PowerPreference::LowPower;
    }

    let window_title = format!(
        "{} — {}",
        updatehub::APP_NAME,
        I18n::new(settings.language).app_tagline()
    );

    // Decode the embedded PNG brand icon once and reuse it for both the window icon and GPU texture.
    let window_icon = Arc::new(generate_window_icon());
    let icon_for_app = Arc::clone(&window_icon);

    let native_options = NativeOptions {
        renderer: Renderer::Wgpu,
        wgpu_options,
        viewport: egui::ViewportBuilder::default()
            .with_title(window_title)
            .with_inner_size([1220.0, 760.0])
            .with_min_inner_size([920.0, 600.0])
            .with_icon(window_icon),
        ..Default::default()
    };

    let rt_for_app = Arc::clone(&runtime);
    let run_res = eframe::run_native(
        updatehub::APP_NAME,
        native_options,
        Box::new(move |cc| {
            Ok(Box::new(UpdateHubApp::with_window_icon(
                cc,
                rt_for_app,
                db,
                settings,
                Some(icon_for_app),
            )))
        }),
    );

    if let Err(err) = run_res {
        error!(error = %err, "eframe runtime exited with error");
        anyhow::bail!("Failed to run UpdateHub GUI: {err}");
    }

    Ok(())
}
