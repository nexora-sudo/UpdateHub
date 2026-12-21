//! Main `eframe::App` state controller bridging the immediate-mode Fluent UI with
//! asynchronous Tokio scanning, updating, scheduling, SQLite persistence, and Windows notifications.

use crate::core::models::{
    AppSettings, Application, AvailableUpdate, DashboardStats, ScanHistoryEntry, ThemeMode,
    UpdateHistoryEntry, UpdateProgress, WinGetStatus,
};
use crate::core::scanner::{self, ScanResult};
use crate::core::updater::{UpdateCoordinator, UpdaterEvent, run_safe_uninstall};
use crate::database::Database;
use crate::integrations::registry::{is_windows_startup_enabled, set_windows_startup};
use crate::self_update::{
    SelfUpdateEvent, SelfUpdateRelease, SelfUpdateState, github, installer,
    simulated_experimental_release,
};
use crate::services::notifications::{NotificationKind, send_notification, send_test_notification};
use crate::services::scheduler::{compute_next_auto_scan, spawn_scheduler};
use crate::ui::about::show_about;
use crate::ui::applications::{ApplicationsViewState, show_applications};
use crate::ui::components::badges::pill_badge;
use crate::ui::components::cards::alert_banner;
use crate::ui::components::controls::secondary_button;
use crate::ui::components::sidebar::{NavPage, show_sidebar};
use crate::ui::dashboard::show_dashboard;
use crate::ui::history::{HistoryViewState, show_history};
use crate::ui::icons::{
    Icon, load_brand_logo_texture, load_brand_logo_texture_from_icon, paint_icon,
};
use crate::ui::motion::{
    AnimationManager, BackdropUniforms, detect_reduced_motion, init_gpu_backdrop,
    paint_gpu_backdrop,
};
use crate::ui::self_update_card::{SelfUpdateCardActions, show_self_update_modal};
use crate::ui::settings::{SettingsViewState, show_settings};
use crate::ui::theme::{
    Palette, apply_cjk_font, apply_theme, configure_fonts, load_cjk_font_bytes,
};
use crate::ui::updates::{UpdatesViewState, show_updates};
use crate::utils::i18n::{I18n, Language};
use crate::utils::paths::{
    database_path, logs_dir, open_in_file_explorer, save_storage_dir_pointer,
};
use chrono::{DateTime, Utc};
use egui::{CornerRadius, Frame, Margin, RichText, Stroke, TextureHandle, ViewportCommand, vec2};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;
use tokio::sync::{mpsc, watch};
use tracing::{error, info, warn};

/// Asynchronous events arriving from background Tokio workers.
enum AppEvent {
    ScanCompleted(ScanResult),
    ScanFailed(String),
    Updater(UpdaterEvent),
    SelfUpdate(SelfUpdateEvent),
    ScheduledScanDue,
    CjkFontLoaded(Option<(Vec<u8>, u32)>),
    InstallLocationsChecked(u64, HashSet<String>),
}

/// Root UpdateHub desktop application.
pub struct UpdateHubApp {
    runtime: Arc<Runtime>,
    db: Database,
    settings: AppSettings,
    settings_draft: AppSettings,
    palette: Palette,
    current_page: NavPage,

    // Domain state loaded instantaneously from SQLite and refreshed asynchronously
    applications: Vec<Application>,
    updates: Vec<AvailableUpdate>,
    update_history: Vec<UpdateHistoryEntry>,
    scan_history: Vec<ScanHistoryEntry>,
    last_scan_at: Option<DateTime<Utc>>,
    winget_status: WinGetStatus,

    // Performance caches & deferred startup state
    data_revision: u64,
    cached_pending_count: usize,
    cached_dashboard_stats: Option<DashboardStats>,
    valid_install_locations: HashSet<String>,
    cjk_font_loaded: bool,
    cjk_font_loading: bool,
    startup_tasks_dispatched: bool,
    launched_at: Instant,
    frames_rendered: u64,

    // Live operation state (third-party apps)
    is_scanning: bool,
    scan_warning: Option<String>,
    progress_map: HashMap<String, UpdateProgress>,
    uninstalling_app_id: Option<String>,
    coordinator: UpdateCoordinator,

    // Independent UpdateHub self-updater state
    self_update_state: SelfUpdateState,
    self_update_modal_open: bool,
    last_prompted_self_update: Option<String>,

    // Sub-view UI states
    apps_view: ApplicationsViewState,
    updates_view: UpdatesViewState,
    history_view: HistoryViewState,
    settings_view: SettingsViewState,

    // Diagnostics, motion engine & feedback
    brand_logo: Option<TextureHandle>,
    gpu_renderer_info: String,
    wgpu_render_state: Option<eframe::egui_wgpu::RenderState>,
    gpu_backdrop_ready: bool,
    motion: AnimationManager,
    toast_banner: Option<(bool, String, Instant)>,

    // Async bridges
    event_tx: mpsc::UnboundedSender<AppEvent>,
    event_rx: mpsc::UnboundedReceiver<AppEvent>,
    settings_watch_tx: watch::Sender<AppSettings>,
    last_scan_watch_tx: watch::Sender<Option<DateTime<Utc>>>,
}

impl UpdateHubApp {
    /// Initializes UpdateHub from persisted SQLite data and launches background services.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        runtime: Arc<Runtime>,
        db: Database,
        settings: AppSettings,
    ) -> Self {
        Self::with_window_icon(cc, runtime, db, settings, None)
    }

    /// Initializes UpdateHub reusing an already-decoded window icon to avoid redundant PNG decoding.
    pub fn with_window_icon(
        cc: &eframe::CreationContext<'_>,
        runtime: Arc<Runtime>,
        db: Database,
        mut settings: AppSettings,
        window_icon: Option<Arc<egui::IconData>>,
    ) -> Self {
        // Load CJK font eagerly ONLY if active language is Simplified Chinese; otherwise defer lazily.
        let cjk_font_loaded = configure_fonts(&cc.egui_ctx, settings.language == Language::ZhCn);

        // Reflect actual HKCU startup state on boot so the toggle never lies.
        settings.start_with_windows = is_windows_startup_enabled();
        let palette = Palette::resolve(settings.theme);
        apply_theme(&cc.egui_ctx, palette);

        let brand_logo = window_icon
            .as_deref()
            .and_then(|icon| load_brand_logo_texture_from_icon(&cc.egui_ctx, icon))
            .or_else(|| load_brand_logo_texture(&cc.egui_ctx));

        let wgpu_render_state = cc.wgpu_render_state.clone();
        let gpu_renderer_info = wgpu_render_state
            .as_ref()
            .map(|rs| {
                let info = rs.adapter.get_info();
                format!("{} ({:?})", info.name, info.backend)
            })
            .unwrap_or_else(|| "wgpu".to_string());

        // Skip compiling the WGSL backdrop shader at startup when GPU backdrop is disabled.
        let gpu_backdrop_ready = if settings.performance.gpu_backdrop {
            init_gpu_backdrop(wgpu_render_state.as_ref())
        } else {
            false
        };
        let reduced_motion = detect_reduced_motion();
        info!(
            renderer = %gpu_renderer_info,
            gpu_backdrop_ready,
            reduced_motion,
            perf_mode = ?settings.performance.detected_mode(),
            cjk_font_loaded,
            "Initialized GPU renderer and motion engine"
        );
        let motion = AnimationManager::with_performance(
            palette.is_dark,
            reduced_motion,
            settings.performance,
        );

        // Load cached state from SQLite immediately so startup is instantaneous.
        let applications = db.list_applications().unwrap_or_default();
        let updates = db.list_updates().unwrap_or_default();
        let update_history = db.list_update_history(250).unwrap_or_default();
        let scan_history = db.list_scan_history(100).unwrap_or_default();
        let last_scan_at = db.last_scan_time().unwrap_or(None);
        let cached_pending_count = updates.iter().filter(|u| !u.is_ignored).count();

        let (event_tx, event_rx) = mpsc::unbounded_channel();
        let (settings_watch_tx, settings_watch_rx) = watch::channel(settings.clone());
        let (last_scan_watch_tx, last_scan_watch_rx) = watch::channel(last_scan_at);

        // Bridge scheduled auto-check ticks to AppEvent channel
        let (sched_tx, mut sched_rx) = mpsc::unbounded_channel();
        let event_tx_sched = event_tx.clone();
        let ctx_sched = cc.egui_ctx.clone();
        runtime.spawn(async move {
            while sched_rx.recv().await.is_some() {
                let _ = event_tx_sched.send(AppEvent::ScheduledScanDue);
                ctx_sched.request_repaint();
            }
        });
        let _sched_handle = {
            let _guard = runtime.enter();
            spawn_scheduler(settings_watch_rx, last_scan_watch_rx, sched_tx)
        };

        let mut app = Self {
            runtime,
            db,
            settings_draft: settings.clone(),
            settings,
            palette,
            current_page: NavPage::Overview,
            applications,
            updates,
            update_history,
            scan_history,
            last_scan_at,
            winget_status: WinGetStatus {
                available: true,
                version: None,
                error_detail: None,
            },
            data_revision: 1,
            cached_pending_count,
            cached_dashboard_stats: None,
            valid_install_locations: HashSet::new(),
            cjk_font_loaded,
            cjk_font_loading: false,
            startup_tasks_dispatched: false,
            launched_at: Instant::now(),
            frames_rendered: 0,
            is_scanning: false,
            scan_warning: None,
            progress_map: HashMap::new(),
            uninstalling_app_id: None,
            coordinator: UpdateCoordinator::new(),
            self_update_state: SelfUpdateState::Idle,
            self_update_modal_open: false,
            last_prompted_self_update: None,
            apps_view: ApplicationsViewState::default(),
            updates_view: UpdatesViewState::default(),
            history_view: HistoryViewState::default(),
            settings_view: SettingsViewState::default(),
            brand_logo,
            gpu_renderer_info,
            wgpu_render_state,
            gpu_backdrop_ready,
            motion,
            toast_banner: None,
            event_tx,
            event_rx,
            settings_watch_tx,
            last_scan_watch_tx,
        };

        // Pre-validate cached install paths asynchronously off the UI thread (zero render-loop disk I/O).
        app.refresh_valid_locations(cc.egui_ctx.clone());
        // Schedule startup background checks slightly after the initial frames paint so UI opens instantly.
        cc.egui_ctx.request_repaint_after(Duration::from_millis(90));
        app
    }

    fn bump_data_revision(&mut self) {
        self.data_revision = self.data_revision.wrapping_add(1);
        self.cached_pending_count = self.updates.iter().filter(|u| !u.is_ignored).count();
        self.cached_dashboard_stats = None;
    }

    fn ensure_cjk_font(&mut self, ctx: &egui::Context) {
        if self.cjk_font_loaded || self.cjk_font_loading {
            return;
        }
        self.cjk_font_loading = true;
        let tx = self.event_tx.clone();
        let wake_ctx = ctx.clone();
        self.runtime.spawn_blocking(move || {
            let loaded = load_cjk_font_bytes();
            let _ = tx.send(AppEvent::CjkFontLoaded(loaded));
            wake_ctx.request_repaint();
        });
    }

    fn refresh_valid_locations(&mut self, ctx: egui::Context) {
        let rev = self.data_revision;
        let paths: Vec<String> = self
            .applications
            .iter()
            .filter_map(|a| a.install_location.as_deref())
            .filter(|p| !p.trim().is_empty())
            .map(str::to_string)
            .collect();
        if paths.is_empty() {
            self.valid_install_locations.clear();
            return;
        }
        let tx = self.event_tx.clone();
        self.runtime.spawn_blocking(move || {
            let mut valid = HashSet::with_capacity(paths.len());
            for path in paths {
                if std::path::Path::new(&path).exists() {
                    valid.insert(path);
                }
            }
            let _ = tx.send(AppEvent::InstallLocationsChecked(rev, valid));
            ctx.request_repaint();
        });
    }

    fn i18n(&self) -> I18n {
        I18n::new(self.settings.language)
    }

    fn show_toast(&mut self, ok: bool, msg: impl Into<String>) {
        self.toast_banner = Some((ok, msg.into(), Instant::now()));
    }

    fn reload_from_db(&mut self, ctx: &egui::Context) {
        if let Ok(apps) = self.db.list_applications() {
            self.applications = apps;
        }
        if let Ok(upds) = self.db.list_updates() {
            self.updates = upds;
        }
        if let Ok(hist) = self.db.list_update_history(250) {
            self.update_history = hist;
        }
        if let Ok(scans) = self.db.list_scan_history(100) {
            self.scan_history = scans;
        }
        if let Ok(last) = self.db.last_scan_time() {
            self.last_scan_at = last;
            let _ = self.last_scan_watch_tx.send(last);
        }
        self.bump_data_revision();
        self.refresh_valid_locations(ctx.clone());
    }

    fn dashboard_stats(&mut self) -> DashboardStats {
        if let Some(cached) = &self.cached_dashboard_stats {
            return cached.clone();
        }
        let total_apps = self.applications.len();
        let ignored_apps = self.applications.iter().filter(|a| a.is_ignored).count();
        let available_updates = self.cached_pending_count;
        let up_to_date_apps = total_apps
            .saturating_sub(ignored_apps)
            .saturating_sub(available_updates);
        let next_auto_scan_at =
            compute_next_auto_scan(&self.settings, self.last_scan_at, Utc::now());

        let stats = DashboardStats {
            total_apps,
            available_updates,
            up_to_date_apps,
            ignored_apps,
            last_scan_at: self.last_scan_at,
            next_auto_scan_at,
        };
        self.cached_dashboard_stats = Some(stats.clone());
        stats
    }

    fn trigger_scan(&mut self, ctx: egui::Context) {
        if self.is_scanning {
            return;
        }
        self.is_scanning = true;
        self.scan_warning = None;

        let db = self.db.clone();
        let custom_sources = self.settings.custom_sources.clone();
        let i18n = self.i18n();
        let tx = self.event_tx.clone();

        self.runtime.spawn(async move {
            match scanner::run_full_scan(&db, &custom_sources, i18n).await {
                Ok(result) => {
                    let _ = tx.send(AppEvent::ScanCompleted(result));
                }
                Err(err) => {
                    error!(error = %err, "System scan failed");
                    let localized = format!(
                        "{}: {err}",
                        i18n.tr(
                            "Falha durante a verificação do sistema",
                            "System scan failed",
                            "系统扫描失败"
                        )
                    );
                    let _ = tx.send(AppEvent::ScanFailed(localized));
                }
            }
            ctx.request_repaint();
        });
    }

    fn start_updates(&mut self, batch: Vec<AvailableUpdate>, ctx: egui::Context) {
        let filtered_batch: Vec<AvailableUpdate> = batch
            .into_iter()
            .filter(|upd| {
                !self
                    .progress_map
                    .get(&upd.app_id)
                    .is_some_and(|p| p.status.is_active())
            })
            .collect();
        if filtered_batch.is_empty() {
            return;
        }
        let (upd_tx, mut upd_rx) = mpsc::unbounded_channel();
        let app_tx = self.event_tx.clone();
        let wake_ctx = ctx.clone();

        self.runtime.spawn(async move {
            while let Some(evt) = upd_rx.recv().await {
                let _ = app_tx.send(AppEvent::Updater(evt));
                wake_ctx.request_repaint();
            }
        });

        let wake_cb: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            ctx.request_repaint();
        });

        let _guard = self.runtime.enter();
        self.coordinator.start_updates(
            filtered_batch,
            self.db.clone(),
            self.settings.clone(),
            upd_tx,
            wake_cb,
        );
    }

    fn start_uninstall(&mut self, app: Application, ctx: egui::Context) {
        if self.uninstalling_app_id.is_some() {
            return;
        }
        self.uninstalling_app_id = Some(app.id.clone());
        let i18n = self.i18n();
        let tx = self.event_tx.clone();

        self.runtime.spawn(async move {
            let (success, message) = match run_safe_uninstall(&app, i18n).await {
                Ok(msg) => (true, msg),
                Err(err) => (false, err.to_string()),
            };
            let _ = tx.send(AppEvent::Updater(UpdaterEvent::UninstallCompleted {
                app_id: app.id,
                app_name: app.name,
                success,
                message,
            }));
            ctx.request_repaint();
        });
    }

    fn apply_and_persist_settings(
        &mut self,
        new_settings: AppSettings,
        ctx: &egui::Context,
        silent_feedback: bool,
    ) {
        let i18n = self.i18n();
        let startup_changed = new_settings.start_with_windows != self.settings.start_with_windows;
        if startup_changed {
            match std::env::current_exe() {
                Ok(exe) => {
                    if let Err(err) = set_windows_startup(new_settings.start_with_windows, &exe) {
                        warn!(error = %err, "Failed to update Windows startup registry entry");
                        self.settings_draft.start_with_windows = self.settings.start_with_windows;
                        self.settings_view.feedback_banner = Some((
                            false,
                            format!(
                                "{}: {err}",
                                i18n.tr(
                                    "Não foi possível atualizar a inicialização com o Windows",
                                    "Failed to update Windows startup registration",
                                    "无法更新 Windows 开机自启设置"
                                )
                            ),
                        ));
                        return;
                    }
                }
                Err(err) => {
                    self.settings_draft.start_with_windows = self.settings.start_with_windows;
                    self.settings_view.feedback_banner = Some((
                        false,
                        format!(
                            "{}: {err}",
                            i18n.tr(
                                "Não foi possível localizar o executável atual",
                                "Could not determine the current executable path",
                                "无法获取当前可执行文件路径"
                            )
                        ),
                    ));
                    return;
                }
            }
        }

        if let Err(err) = self.db.save_settings(&new_settings) {
            error!(error = %err, "Failed to save settings to SQLite");
            self.settings_view.feedback_banner = Some((
                false,
                format!(
                    "{}: {err}",
                    i18n.tr(
                        "Falha ao salvar configurações no SQLite",
                        "Failed to persist settings to SQLite",
                        "保存设置到 SQLite 失败"
                    )
                ),
            ));
            return;
        }

        let theme_changed = new_settings.theme != self.settings.theme;
        let lang_changed = new_settings.language != self.settings.language;
        let log_level_changed = new_settings.log_level != self.settings.log_level;
        let perf_changed = new_settings.performance != self.settings.performance;
        let schedule_changed = new_settings.auto_check_enabled != self.settings.auto_check_enabled
            || new_settings.check_interval_minutes != self.settings.check_interval_minutes;

        self.settings = new_settings.clone();
        self.settings_draft = new_settings.clone();
        if theme_changed {
            self.palette = Palette::resolve(self.settings.theme);
            apply_theme(ctx, self.palette);
        }
        if perf_changed {
            if self.settings.performance.gpu_backdrop && !self.gpu_backdrop_ready {
                self.gpu_backdrop_ready = init_gpu_backdrop(self.wgpu_render_state.as_ref());
            }
            self.motion.set_performance(self.settings.performance, ctx);
        }
        if log_level_changed {
            crate::services::logging::update_log_level(&self.settings.log_level);
        }
        if schedule_changed {
            self.cached_dashboard_stats = None;
        }
        let _ = self.settings_watch_tx.send(new_settings);

        if lang_changed {
            if self.settings.language == Language::ZhCn {
                self.ensure_cjk_font(ctx);
            }
            let new_i18n = self.i18n();
            ctx.send_viewport_cmd(ViewportCommand::Title(format!(
                "{} — {}",
                crate::APP_NAME,
                new_i18n.app_tagline()
            )));
            self.toast_banner = None;
            self.settings_view.repo_error = None;
            self.settings_view.source_error = None;

            // Keep any active simulated update preview translated immediately upon language switch.
            if let SelfUpdateState::UpdateAvailable {
                release,
                checked_at,
            } = &self.self_update_state
                && release.is_simulated
            {
                self.self_update_state = SelfUpdateState::UpdateAvailable {
                    release: simulated_experimental_release(new_i18n),
                    checked_at: *checked_at,
                };
            }
        }

        if !silent_feedback {
            self.settings_view.feedback_banner =
                Some((true, self.i18n().settings_saved_msg().to_string()));
        }
    }

    fn relocate_storage_dir(&mut self, new_dir: PathBuf, ctx: &egui::Context) {
        let i18n = self.i18n();
        if let Err(err) = std::fs::create_dir_all(&new_dir) {
            self.settings_view.feedback_banner = Some((
                false,
                format!(
                    "{}: {err}",
                    i18n.tr(
                        "Não foi possível criar o diretório selecionado",
                        "Could not create the selected directory",
                        "无法创建所选目录"
                    )
                ),
            ));
            return;
        }

        let new_db_path = database_path(&new_dir);
        if let Some(old_db_path) = self.db.path()
            && old_db_path != new_db_path
            && old_db_path.exists()
            && !new_db_path.exists()
        {
            // Flush WAL into the primary DB file before copying so recent writes are preserved.
            if let Err(err) = self.db.checkpoint_wal() {
                warn!(error = %err, "WAL checkpoint failed before DB migration");
            }
            if let Err(err) = std::fs::copy(old_db_path, &new_db_path) {
                warn!(error = %err, "Could not copy existing SQLite file; aborting relocation");
                self.settings_view.feedback_banner = Some((
                    false,
                    format!(
                        "{}: {err}",
                        i18n.tr(
                            "Falha ao copiar o banco SQLite para o novo diretório",
                            "Failed to copy SQLite database to the new directory",
                            "复制 SQLite 数据库到新目录失败"
                        )
                    ),
                ));
                return;
            }
        }

        // Open and verify the new database BEFORE updating bootstrap.json.
        match Database::open(&new_db_path) {
            Ok(new_db) => {
                if let Err(err) = save_storage_dir_pointer(&new_dir) {
                    self.settings_view.feedback_banner = Some((
                        false,
                        format!(
                            "{}: {err}",
                            i18n.tr(
                                "Não foi possível salvar o caminho de armazenamento",
                                "Failed to save storage directory pointer",
                                "无法保存新的存储目录配置"
                            )
                        ),
                    ));
                    return;
                }
                self.db = new_db;
                let mut updated = self.settings_draft.clone();
                updated.storage_dir = new_dir;
                self.apply_and_persist_settings(updated, ctx, false);
                self.reload_from_db(ctx);
                self.settings_view.feedback_banner = Some((
                    true,
                    i18n.tr(
                        "Diretório de armazenamento atualizado e banco SQLite migrado com sucesso.",
                        "Storage directory updated and SQLite database migrated successfully.",
                        "数据存储目录已更新，SQLite 数据库迁移成功。",
                    )
                    .to_string(),
                ));
            }
            Err(err) => {
                self.settings_view.feedback_banner = Some((
                    false,
                    format!(
                        "{}: {err}",
                        i18n.tr(
                            "Falha ao abrir o banco SQLite no novo diretório",
                            "Failed to open SQLite database in the new directory",
                            "无法在新目录中打开 SQLite 数据库"
                        )
                    ),
                ));
            }
        }
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        let i18n = self.i18n();
        while let Ok(evt) = self.event_rx.try_recv() {
            match evt {
                AppEvent::ScanCompleted(res) => {
                    self.is_scanning = false;
                    self.applications = res.applications;
                    self.updates = res.updates;
                    self.winget_status = res.winget_status;
                    self.last_scan_at = Some(res.finished_at);
                    self.scan_warning = res.warning;
                    let _ = self.last_scan_watch_tx.send(self.last_scan_at);
                    if let Ok(scans) = self.db.list_scan_history(100) {
                        self.scan_history = scans;
                    }
                    self.bump_data_revision();
                    self.refresh_valid_locations(ctx.clone());

                    let pending_count = self.cached_pending_count;
                    if pending_count > 0 {
                        send_notification(
                            &self.settings,
                            NotificationKind::UpdatesAvailable,
                            i18n.tr(
                                "Atualizações Disponíveis",
                                "Updates Available",
                                "发现可用更新",
                            ),
                            &format!(
                                "{pending_count} {}",
                                i18n.tr(
                                    "atualização(ões) disponível(is) no UpdateHub.",
                                    "update(s) ready to install in UpdateHub.",
                                    "项更新可在 UpdateHub 中安装。"
                                )
                            ),
                        );
                    } else {
                        send_notification(
                            &self.settings,
                            NotificationKind::ScanCompleted,
                            i18n.tr("Verificação Concluída", "Scan Completed", "扫描已完成"),
                            i18n.all_up_to_date_title(),
                        );
                    }
                }
                AppEvent::ScanFailed(msg) => {
                    self.is_scanning = false;
                    self.scan_warning = Some(msg.clone());
                    self.show_toast(false, msg);
                }
                AppEvent::Updater(upd_evt) => match upd_evt {
                    UpdaterEvent::Progress(prog) => {
                        let finished_ok = matches!(
                            prog.status,
                            crate::core::models::UpdateStatus::Completed
                                | crate::core::models::UpdateStatus::AlreadyUpToDate
                        );
                        self.progress_map.insert(prog.app_id.clone(), prog);
                        if finished_ok {
                            self.reload_from_db(ctx);
                        }
                    }
                    UpdaterEvent::BatchFinished {
                        succeeded,
                        failed,
                        cancelled,
                    } => {
                        self.reload_from_db(ctx);
                        let summary = format!(
                            "{}: {} | {}: {} | {}: {}",
                            i18n.status_completed(),
                            succeeded,
                            i18n.status_failed(),
                            failed,
                            i18n.status_cancelled(),
                            cancelled
                        );
                        self.show_toast(failed == 0, summary);
                    }
                    UpdaterEvent::UninstallCompleted {
                        app_name,
                        success,
                        message,
                        ..
                    } => {
                        self.uninstalling_app_id = None;
                        self.show_toast(success, format!("{app_name}: {message}"));
                        if success {
                            self.trigger_scan(ctx.clone());
                        }
                    }
                },
                AppEvent::ScheduledScanDue => {
                    if !self.is_scanning {
                        info!("Executing scheduled background scan");
                        self.trigger_scan(ctx.clone());
                    }
                }
                AppEvent::CjkFontLoaded(loaded) => {
                    self.cjk_font_loading = false;
                    self.cjk_font_loaded = true;
                    if let Some((bytes, face_index)) = loaded {
                        apply_cjk_font(ctx, bytes, face_index);
                    }
                }
                AppEvent::InstallLocationsChecked(rev, valid) => {
                    if rev == self.data_revision {
                        self.valid_install_locations = valid;
                    }
                }
                AppEvent::SelfUpdate(su_evt) => match su_evt {
                    SelfUpdateEvent::CheckCompleted(Ok(Some(release))) => {
                        let ver = release.version.clone();
                        let is_pre = release.is_prerelease;
                        let prompt_key =
                            format!("{}:{}", release.channel.as_db_str(), release.tag_name);
                        self.self_update_state = SelfUpdateState::UpdateAvailable {
                            release,
                            checked_at: Utc::now(),
                        };
                        if self.last_prompted_self_update.as_deref() != Some(prompt_key.as_str()) {
                            self.self_update_modal_open = true;
                            self.last_prompted_self_update = Some(prompt_key);
                        }
                        let title = if is_pre {
                            i18n.tr(
                                "Nova versão Experimental do UpdateHub",
                                "New Experimental UpdateHub Release",
                                "发现 UpdateHub 新实验版",
                            )
                        } else {
                            i18n.self_update_banner_available()
                        };
                        send_notification(
                            &self.settings,
                            NotificationKind::UpdatesAvailable,
                            title,
                            &format!("UpdateHub {} → {ver}", crate::APP_VERSION),
                        );
                    }
                    SelfUpdateEvent::CheckCompleted(Ok(None)) => {
                        self.self_update_state = SelfUpdateState::UpToDate {
                            checked_at: Utc::now(),
                            latest_seen: Some(crate::APP_VERSION.to_string()),
                        };
                    }
                    SelfUpdateEvent::CheckCompleted(Err(msg)) => {
                        self.self_update_state = SelfUpdateState::Error {
                            message: msg,
                            checked_at: Utc::now(),
                        };
                    }
                    SelfUpdateEvent::DownloadProgress {
                        release,
                        downloaded_bytes,
                        total_bytes,
                    } => {
                        self.self_update_state = SelfUpdateState::Downloading {
                            release,
                            downloaded_bytes,
                            total_bytes,
                        };
                    }
                    SelfUpdateEvent::Verifying { release } => {
                        self.self_update_state = SelfUpdateState::Verifying { release };
                    }
                    SelfUpdateEvent::ReadyToRestart {
                        release,
                        staged_exe,
                        verified_sha256,
                    } => {
                        self.self_update_state = SelfUpdateState::ReadyToRestart {
                            release,
                            staged_exe,
                            verified_sha256,
                        };
                    }
                    SelfUpdateEvent::Failed(msg) => {
                        if self.self_update_modal_open && self.current_page != NavPage::About {
                            self.show_toast(false, msg.clone());
                        }
                        self.self_update_modal_open = false;
                        self.self_update_state = SelfUpdateState::Error {
                            message: msg,
                            checked_at: Utc::now(),
                        };
                    }
                },
            }
        }
    }

    /// Triggers an independent asynchronous GitHub Releases check for UpdateHub itself.
    fn trigger_self_update_check(&mut self, ctx: egui::Context, silent_no_release: bool) {
        if self.self_update_state.is_busy() {
            return;
        }
        if !silent_no_release {
            // Explicit user checks or channel switches should always open the popup when an update is found.
            self.last_prompted_self_update = None;
        }
        self.self_update_state = SelfUpdateState::Checking;

        let repo = self.settings.self_update_repo.clone();
        let channel = self.settings.self_update_channel;
        let i18n = self.i18n();
        let tx = self.event_tx.clone();

        self.runtime.spawn(async move {
            let outcome =
                match github::check_github_releases(&repo, crate::APP_VERSION, channel, i18n).await
                {
                    Ok(rel) => Ok(rel),
                    Err(github::SelfUpdateCheckError::NoReleasesFound { .. })
                        if silent_no_release =>
                    {
                        Ok(None)
                    }
                    Err(err) => Err(err.user_message(i18n)),
                };
            let _ = tx.send(AppEvent::SelfUpdate(SelfUpdateEvent::CheckCompleted(
                outcome,
            )));
            ctx.request_repaint();
        });
    }

    /// Starts streaming download + SHA-256 verification for a discovered UpdateHub release.
    fn start_self_update_download(&mut self, release: SelfUpdateRelease, ctx: egui::Context) {
        if self.self_update_state.is_busy() {
            return;
        }
        let storage_dir = self.settings.storage_dir.clone();
        let i18n = self.i18n();
        let (su_tx, mut su_rx) = mpsc::unbounded_channel();
        let app_tx = self.event_tx.clone();
        let wake_ctx = ctx.clone();

        self.runtime.spawn(async move {
            while let Some(evt) = su_rx.recv().await {
                let _ = app_tx.send(AppEvent::SelfUpdate(evt));
                wake_ctx.request_repaint();
            }
        });

        let wake_cb: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            ctx.request_repaint();
        });

        self.runtime.spawn(async move {
            installer::download_and_stage_update(release, storage_dir, i18n, su_tx, wake_cb).await;
        });
    }
    fn handle_self_update_actions(&mut self, su_act: SelfUpdateCardActions, ctx: &egui::Context) {
        let i18n = self.i18n();
        if su_act.close_modal {
            self.self_update_modal_open = false;
        }
        if su_act.check_now {
            self.trigger_self_update_check(ctx.clone(), false);
        }
        if su_act.simulate_update {
            self.self_update_state = SelfUpdateState::UpdateAvailable {
                release: simulated_experimental_release(i18n),
                checked_at: Utc::now(),
            };
            self.self_update_modal_open = true;
        }
        if let Some(release) = su_act.download_and_install {
            self.start_self_update_download(release, ctx.clone());
        }
        if let Some(staged_exe) = su_act.apply_and_restart {
            match installer::apply_staged_update_and_restart(&staged_exe) {
                Ok(()) => {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                Err(err) => {
                    let localized = format!(
                        "{}: {err}",
                        i18n.tr(
                            "Falha ao aplicar a atualização e reiniciar",
                            "Failed to apply update and restart",
                            "应用更新并重启失败"
                        )
                    );
                    if self.current_page != NavPage::About {
                        self.show_toast(false, localized.clone());
                    }
                    self.self_update_modal_open = false;
                    self.self_update_state = SelfUpdateState::Error {
                        message: localized,
                        checked_at: Utc::now(),
                    };
                }
            }
        }
    }
}

impl eframe::App for UpdateHubApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events(ctx);

        // Defer initial startup scan & self-update check until the first UI frames paint
        // so UpdateHub renders cached SQLite state instantaneously with zero boot contention.
        if !self.startup_tasks_dispatched {
            let elapsed = self.launched_at.elapsed();
            if self.frames_rendered >= 2 && elapsed >= Duration::from_millis(80) {
                self.startup_tasks_dispatched = true;
                self.trigger_scan(ctx.clone());
                self.trigger_self_update_check(ctx.clone(), true);
            } else {
                let wait = Duration::from_millis(85).saturating_sub(elapsed);
                ctx.request_repaint_after(wait.max(Duration::from_millis(16)));
            }
        }

        // Auto-dismiss transient toast banner after 6 seconds (without polling while idle)
        if let Some((_, _, shown_at)) = &self.toast_banner {
            let elapsed = shown_at.elapsed();
            if elapsed >= Duration::from_secs(6) {
                self.toast_banner = None;
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_secs(6) - elapsed);
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frames_rendered = self.frames_rendered.saturating_add(1);
        let ctx = ui.ctx().clone();
        let palette = self.palette;
        let i18n = self.i18n();
        let pending_count = self.cached_pending_count;

        let any_active_op = self.is_scanning
            || self.uninstalling_app_id.is_some()
            || self.self_update_state.is_busy()
            || self.progress_map.values().any(|p| p.status.is_active());
        let toast_active = self
            .toast_banner
            .as_ref()
            .map(|(ok, msg, _)| (*ok, msg.as_str()));
        let show_update_banner = self.current_page != NavPage::About
            && self.self_update_state.available_release().is_some();

        self.motion.begin_frame_borrowed(
            &ctx,
            self.current_page,
            palette.is_dark,
            any_active_op,
            self.self_update_modal_open && self.self_update_state.available_release().is_some(),
            self.apps_view.confirm_uninstall.is_some(),
            toast_active,
            show_update_banner,
        );

        // Fixed Left Navigation Sidebar
        let sidebar_frame = Frame::new()
            .fill(palette.bg_sidebar)
            .stroke(Stroke::new(1.0, palette.divider))
            .inner_margin(Margin::symmetric(14, 16));

        let self_update_ver = self
            .self_update_state
            .available_release()
            .map(|r| r.version.as_str());
        let performance_mode = self.settings.performance.detected_mode();

        let mut toggle_theme_now = false;
        let mut open_perf_settings = false;
        let prev_page = self.current_page;
        egui::Panel::left("updatehub_sidebar")
            .resizable(false)
            .exact_size(236.0)
            .frame(sidebar_frame)
            .show_separator_line(false)
            .show(ui, |ui| {
                let out = show_sidebar(
                    ui,
                    palette,
                    i18n,
                    &mut self.motion,
                    self.brand_logo.as_ref(),
                    &mut self.current_page,
                    pending_count,
                    self.settings.self_update_channel,
                    self_update_ver,
                    self.is_scanning,
                    performance_mode,
                );
                toggle_theme_now = out.toggle_theme;
                open_perf_settings = out.open_performance_settings;
            });

        if open_perf_settings {
            self.current_page = NavPage::Settings;
        }

        if self.current_page != prev_page {
            if prev_page == NavPage::Applications {
                self.apps_view.confirm_uninstall = None;
            }
            // Start page transition immediately on the same frame the user clicks a sidebar item
            self.motion.page.update(
                self.current_page,
                0.0,
                !self.motion.effective_page_transitions(),
            );
        }

        // Load CJK font lazily off-thread only if Settings (language selector) is visited.
        if self.current_page == NavPage::Settings {
            self.ensure_cjk_font(&ctx);
        }

        if toggle_theme_now {
            let mut next = self.settings.clone();
            next.theme = if self.palette.is_dark {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            };
            if let Err(err) = self.db.save_settings(&next) {
                error!(error = %err, "Failed to persist quick theme toggle");
                self.show_toast(
                    false,
                    format!(
                        "{}: {err}",
                        i18n.tr(
                            "Falha ao salvar o tema",
                            "Failed to save theme preference",
                            "保存主题偏好失败"
                        )
                    ),
                );
            } else {
                self.settings.theme = next.theme;
                self.settings_draft.theme = next.theme;
                self.palette = Palette::resolve(self.settings.theme);
                apply_theme(&ctx, self.palette);
                let _ = self.settings_watch_tx.send(next);
            }
        }

        // Main Content Canvas with optional custom WGSL GPU ambient backdrop
        let use_gpu_backdrop = self.gpu_backdrop_ready && self.motion.should_render_gpu_backdrop();
        let outer_canvas_frame = Frame::new().fill(if use_gpu_backdrop {
            egui::Color32::TRANSPARENT
        } else {
            palette.bg_canvas
        });

        egui::CentralPanel::default()
            .frame(outer_canvas_frame)
            .show(ui, |ui| {
                if use_gpu_backdrop {
                    let canvas_rect = ui.max_rect();
                    let screen_rect = ctx.content_rect();
                    let ptr_px_x =
                        screen_rect.min.x + self.motion.pointer_x.value * screen_rect.width();
                    let ptr_px_y =
                        screen_rect.min.y + self.motion.pointer_y.value * screen_rect.height();
                    let canvas_ptr_uv = [
                        ((ptr_px_x - canvas_rect.min.x) / canvas_rect.width().max(1.0))
                            .clamp(0.0, 1.0),
                        ((ptr_px_y - canvas_rect.min.y) / canvas_rect.height().max(1.0))
                            .clamp(0.0, 1.0),
                    ];
                    let uniforms = BackdropUniforms::from_palette(
                        palette,
                        self.motion.elapsed,
                        self.motion.theme_darkness.value(),
                        self.motion.scan_energy.value,
                        self.motion.modal_dim.value,
                        canvas_ptr_uv,
                        canvas_rect,
                        self.motion.reduced_motion,
                    )
                    .with_effects(
                        self.motion.effective_particle_intensity(),
                        self.motion.effective_pointer_light_intensity(),
                        self.motion.effective_animate_orbs(),
                    );
                    paint_gpu_backdrop(ui, canvas_rect, uniforms, true);
                }

                Frame::new()
                    .inner_margin(Margin::symmetric(28, 24))
                    .show(ui, |ui| {
                        // Animated discreet self-update availability bar
                        if self.motion.update_banner_presence.is_mounted()
                            && self.current_page != NavPage::About
                            && let Some(release) =
                                self.self_update_state.available_release().cloned()
                        {
                            let banner_opacity = self.motion.update_banner_presence.opacity();
                            let banner_y = -self.motion.update_banner_presence.y_offset(8.0);
                            let banner_tf =
                                egui::emath::TSTransform::from_translation(vec2(0.0, banner_y));
                            let (accent, bg) = if release.is_prerelease {
                                (palette.warning, palette.warning_subtle)
                            } else {
                                (palette.accent, palette.accent_subtle)
                            };
                            ui.with_visual_transform(banner_tf, |ui| {
                                ui.multiply_opacity(banner_opacity);
                                Frame::new()
                                    .fill(bg)
                                    .stroke(Stroke::new(1.0, accent.gamma_multiply(0.5)))
                                    .corner_radius(CornerRadius::same(10))
                                    .inner_margin(Margin::symmetric(14, 9))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        egui::Sides::new().shrink_left().spacing(12.0).show(
                                            ui,
                                            |ui| {
                                                ui.horizontal(|ui| {
                                                    let (rect, _) = ui.allocate_exact_size(
                                                        vec2(16.0, 16.0),
                                                        egui::Sense::hover(),
                                                    );
                                                    paint_icon(
                                                        ui.painter(),
                                                        rect,
                                                        Icon::Updates,
                                                        accent,
                                                    );
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{}: {} → {}",
                                                            i18n.self_update_banner_available(),
                                                            crate::APP_VERSION,
                                                            release.version
                                                        ))
                                                        .size(13.0)
                                                        .strong()
                                                        .color(palette.text_primary),
                                                    );
                                                    if release.is_prerelease {
                                                        pill_badge(
                                                            ui,
                                                            i18n.channel_experimental_badge(),
                                                            palette.warning,
                                                            palette.warning_subtle,
                                                        );
                                                    } else {
                                                        pill_badge(
                                                            ui,
                                                            i18n.channel_stable_badge(),
                                                            palette.success,
                                                            palette.success_subtle,
                                                        );
                                                    }
                                                });
                                            },
                                            |ui| {
                                                if secondary_button(
                                                    ui,
                                                    palette,
                                                    i18n.self_update_view_details(),
                                                    true,
                                                )
                                                .clicked()
                                                {
                                                    self.self_update_modal_open = true;
                                                }
                                            },
                                        );
                                    });
                            });
                            ui.add_space(12.0);
                        }

                        // Animated transient in-app status toast (smooth entrance & dismissal)
                        if self.motion.toast_presence.is_mounted()
                            && let Some((ok, msg)) = self.motion.last_toast_content.as_ref()
                        {
                            let toast_opacity = self.motion.toast_presence.opacity();
                            let toast_y = -self.motion.toast_presence.y_offset(10.0);
                            let toast_tf =
                                egui::emath::TSTransform::from_translation(vec2(0.0, toast_y));
                            let (icon, accent, bg) = if *ok {
                                (Icon::CheckCircle, palette.success, palette.success_subtle)
                            } else {
                                (Icon::AlertTriangle, palette.error, palette.error_subtle)
                            };
                            if toast_tf != egui::emath::TSTransform::IDENTITY
                                || toast_opacity < 0.999
                            {
                                ui.with_visual_transform(toast_tf, |ui| {
                                    ui.multiply_opacity(toast_opacity);
                                    alert_banner(ui, icon, accent, bg, palette.text_primary, msg);
                                });
                            } else {
                                alert_banner(ui, icon, accent, bg, palette.text_primary, msg);
                            }
                            ui.add_space(12.0);
                        }

                        // Smooth directional fade + subtle horizontal slide page transition
                        let page_opacity = self.motion.page.opacity();
                        let page_slide_x = self.motion.page.slide_x();
                        let page_tf =
                            egui::emath::TSTransform::from_translation(vec2(page_slide_x, 0.0));
                        let uninstall_presence = self.motion.uninstall_modal;

                        let render_page = |ui: &mut egui::Ui, app: &mut Self| {
                            if page_opacity < 0.999 {
                                ui.multiply_opacity(page_opacity);
                            }
                            match app.current_page {
                                NavPage::Overview => {
                                    let stats = app.dashboard_stats();
                                    let act = show_dashboard(
                                        ui,
                                        palette,
                                        i18n,
                                        &stats,
                                        &app.updates,
                                        &app.progress_map,
                                        &app.winget_status,
                                        app.is_scanning,
                                        app.scan_warning.as_deref(),
                                    );
                                    if act.trigger_scan {
                                        app.trigger_scan(ctx.clone());
                                    }
                                    if let Some(upd) = act.update_single {
                                        app.start_updates(vec![upd], ctx.clone());
                                    }
                                    if act.update_all {
                                        let all: Vec<AvailableUpdate> = app
                                            .updates
                                            .iter()
                                            .filter(|u| {
                                                !u.is_ignored
                                                    && u.source
                                                        == crate::core::models::AppSource::WinGet
                                            })
                                            .cloned()
                                            .collect();
                                        app.start_updates(all, ctx.clone());
                                        app.current_page = NavPage::Updates;
                                    }
                                    if act.navigate_to_updates {
                                        app.current_page = NavPage::Updates;
                                    }
                                }
                                NavPage::Applications => {
                                    let act = show_applications(
                                        ui,
                                        palette,
                                        i18n,
                                        &uninstall_presence,
                                        &mut app.apps_view,
                                        &app.applications,
                                        &app.updates,
                                        &app.valid_install_locations,
                                        app.data_revision,
                                        app.is_scanning,
                                        app.uninstalling_app_id.as_deref(),
                                    );
                                    if act.trigger_scan {
                                        app.trigger_scan(ctx.clone());
                                    }
                                    if let Some(loc) = act.open_location
                                        && let Err(err) =
                                            open_in_file_explorer(std::path::Path::new(&loc))
                                    {
                                        app.show_toast(
                                            false,
                                            format!(
                                                "{}: {err}",
                                                i18n.tr(
                                                    "Não foi possível abrir a pasta",
                                                    "Failed to open folder",
                                                    "无法打开文件夹"
                                                )
                                            ),
                                        );
                                    }
                                    if let Some((app_id, pkg_id, ignored)) = act.toggle_ignore {
                                        if let Err(err) =
                                            app.db.set_ignored(&app_id, pkg_id.as_deref(), ignored)
                                        {
                                            app.show_toast(false, err.to_string());
                                        } else {
                                            app.reload_from_db(&ctx);
                                        }
                                    }
                                    if let Some(target) = act.uninstall_app {
                                        app.start_uninstall(target, ctx.clone());
                                    }
                                    if act.navigate_to_updates {
                                        app.current_page = NavPage::Updates;
                                    }
                                }
                                NavPage::Updates => {
                                    let act = show_updates(
                                        ui,
                                        palette,
                                        i18n,
                                        &mut app.updates_view,
                                        &app.updates,
                                        &app.progress_map,
                                        &app.winget_status,
                                        app.is_scanning,
                                    );
                                    if act.trigger_scan {
                                        app.trigger_scan(ctx.clone());
                                    }
                                    if !act.update_batch.is_empty() {
                                        app.start_updates(act.update_batch, ctx.clone());
                                    }
                                    if let Some(app_id) = act.cancel_update {
                                        app.coordinator.cancel_update(&app_id);
                                    }
                                    if act.cancel_all {
                                        app.coordinator.cancel_all();
                                    }
                                    if let Some((app_id, pkg_id, ignored)) = act.toggle_ignore {
                                        if let Err(err) =
                                            app.db.set_ignored(&app_id, pkg_id.as_deref(), ignored)
                                        {
                                            app.show_toast(false, err.to_string());
                                        } else {
                                            app.reload_from_db(&ctx);
                                        }
                                    }
                                }
                                NavPage::History => {
                                    show_history(
                                        ui,
                                        palette,
                                        i18n,
                                        &mut app.history_view,
                                        &app.update_history,
                                        &app.scan_history,
                                        app.data_revision,
                                    );
                                }
                                NavPage::Settings => {
                                    let act = show_settings(
                                        ui,
                                        palette,
                                        i18n,
                                        &mut app.settings_draft,
                                        &app.settings,
                                        &mut app.settings_view,
                                        app.self_update_state.is_busy(),
                                        app.motion.reduced_motion,
                                    );
                                    if let Some(new_settings) = act.save_settings {
                                        app.apply_and_persist_settings(
                                            new_settings,
                                            &ctx,
                                            act.silent_save_feedback,
                                        );
                                    }
                                    if act.check_self_update {
                                        app.trigger_self_update_check(ctx.clone(), false);
                                    }
                                    if act.test_notification {
                                        send_test_notification(&app.settings);
                                        app.settings_view.feedback_banner = Some((
                                            true,
                                            i18n.tr(
                                                "Notificação de teste enviada para o Windows.",
                                                "Test notification dispatched to Windows.",
                                                "测试通知已发送至 Windows。",
                                            )
                                            .to_string(),
                                        ));
                                    }
                                    if act.open_logs_folder {
                                        let dir = logs_dir(&app.settings.storage_dir);
                                        let _ = std::fs::create_dir_all(&dir);
                                        if let Err(err) = open_in_file_explorer(&dir) {
                                            app.settings_view.feedback_banner = Some((
                                                false,
                                                format!(
                                                    "{}: {err}",
                                                    i18n.tr(
                                                        "Não foi possível abrir a pasta de logs",
                                                        "Failed to open logs folder",
                                                        "无法打开日志文件夹"
                                                    )
                                                ),
                                            ));
                                        }
                                    }
                                    if let Some(new_dir) = act.change_storage_dir {
                                        app.relocate_storage_dir(new_dir, &ctx);
                                    }
                                }
                                NavPage::About => {
                                    let su_act = show_about(
                                        ui,
                                        palette,
                                        i18n,
                                        app.brand_logo.as_ref(),
                                        &app.winget_status,
                                        &app.settings.storage_dir,
                                        &app.gpu_renderer_info,
                                        app.settings.self_update_channel,
                                        &app.settings.self_update_repo,
                                        &app.self_update_state,
                                    );
                                    app.handle_self_update_actions(su_act, &ctx);
                                }
                            }
                        };

                        if page_tf != egui::emath::TSTransform::IDENTITY || page_opacity < 0.999 {
                            ui.with_visual_transform(page_tf, |ui| render_page(ui, self));
                        } else {
                            render_page(ui, self);
                        }
                    });
            });

        // Centered UpdateHub Self-Update Popup Modal with smooth entrance & dismissal animation
        if self.motion.self_update_modal.is_mounted()
            && self.self_update_state.available_release().is_some()
        {
            let modal_presence = self.motion.self_update_modal;
            let modal_act = show_self_update_modal(
                &ctx,
                palette,
                i18n,
                &modal_presence,
                self.brand_logo.as_ref(),
                self.settings.self_update_channel,
                &self.settings.self_update_repo,
                &self.self_update_state,
            );
            self.handle_self_update_actions(modal_act, &ctx);
        }

        self.motion.end_frame(&ctx, any_active_op);
    }
}
