//! Structured diagnostics and rotating file logging via `tracing`.

use crate::utils::paths::logs_dir;
use anyhow::{Context, Result};
use chrono::Local;
use std::fs::OpenOptions;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::reload;
use tracing_subscriber::util::SubscriberInitExt;

type FilterReloadHandle = reload::Handle<EnvFilter, tracing_subscriber::Registry>;
static LOG_FILTER_HANDLE: OnceLock<FilterReloadHandle> = OnceLock::new();

fn build_env_filter(level: &str) -> EnvFilter {
    let filter_str = match level.trim().to_ascii_lowercase().as_str() {
        "error" => "updatehub=error,warn",
        "warn" => "updatehub=warn,error",
        "debug" => "updatehub=debug,info",
        "trace" => "updatehub=trace,debug",
        _ => "updatehub=info,warn",
    };
    EnvFilter::new(filter_str)
}

/// Updates the active log verbosity filter at runtime without requiring a restart.
pub fn update_log_level(level: &str) {
    if let Some(handle) = LOG_FILTER_HANDLE.get() {
        let _ = handle.reload(build_env_filter(level));
    }
}

#[derive(Clone)]
struct SharedFileWriter {
    file: Arc<Mutex<std::fs::File>>,
}

struct GuardedWriter<'a> {
    guard: std::sync::MutexGuard<'a, std::fs::File>,
}

impl std::io::Write for GuardedWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.guard.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.guard.flush()
    }
}

impl<'a> MakeWriter<'a> for SharedFileWriter {
    type Writer = GuardedWriter<'a>;

    fn make_writer(&'a self) -> Self::Writer {
        GuardedWriter {
            guard: self.file.lock().expect("log file mutex poisoned"),
        }
    }
}

/// Initializes structured tracing to both stderr (during dev) and a daily log file
/// inside `<storage_dir>/logs/updatehub-YYYY-MM-DD.log`.
pub fn init_logging(storage_dir: &Path, level: &str) -> Result<std::path::PathBuf> {
    let dir = logs_dir(storage_dir);
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("Failed to create logs directory {}", dir.display()))?;

    let log_file_path = dir.join(format!("updatehub-{}.log", Local::now().format("%Y-%m-%d")));
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_file_path)
        .with_context(|| format!("Failed to open log file {}", log_file_path.display()))?;

    let env_filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| build_env_filter(level));
    let (reload_filter, reload_handle) = reload::Layer::new(env_filter);

    let file_writer = SharedFileWriter {
        file: Arc::new(Mutex::new(file)),
    };

    let file_layer = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_target(true)
        .with_writer(file_writer);

    let stderr_layer = tracing_subscriber::fmt::layer()
        .with_target(false)
        .with_writer(std::io::stderr);

    if tracing_subscriber::registry()
        .with(reload_filter)
        .with(file_layer)
        .with(stderr_layer)
        .try_init()
        .is_ok()
    {
        let _ = LOG_FILTER_HANDLE.set(reload_handle);
    }

    Ok(log_file_path)
}
