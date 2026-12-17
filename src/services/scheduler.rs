//! Background automatic update-check scheduler.

use crate::core::models::AppSettings;
use chrono::{DateTime, Duration, Utc};
use tokio::sync::{mpsc, watch};
use tracing::{debug, info};

/// Computes the next scheduled automatic scan timestamp from the last scan time and settings.
pub fn compute_next_auto_scan(
    settings: &AppSettings,
    last_scan_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Option<DateTime<Utc>> {
    if !settings.auto_check_enabled {
        return None;
    }
    let interval = Duration::minutes(i64::from(settings.check_interval_minutes.clamp(15, 10_080)));
    match last_scan_at {
        Some(last) => {
            let target = last + interval;
            if target > now {
                Some(target)
            } else {
                Some(now + Duration::seconds(30))
            }
        }
        None => Some(now + interval),
    }
}

/// Spawns the background scheduler task that wakes periodically and triggers automatic update checks
/// whenever `auto_check_enabled` is active and the configured interval has elapsed.
pub fn spawn_scheduler(
    mut settings_rx: watch::Receiver<AppSettings>,
    mut last_scan_rx: watch::Receiver<Option<DateTime<Utc>>>,
    trigger_tx: mpsc::UnboundedSender<()>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        info!("Automatic check scheduler started");
        let mut ticker = tokio::time::interval(std::time::Duration::from_secs(30));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            tokio::select! {
                _ = ticker.tick() => {
                    let settings = settings_rx.borrow().clone();
                    if !settings.auto_check_enabled {
                        continue;
                    }
                    let last_scan = *last_scan_rx.borrow();
                    let interval = Duration::minutes(i64::from(settings.check_interval_minutes.clamp(15, 10_080)));
                    let now = Utc::now();
                    let due = match last_scan {
                        Some(last) => now.signed_duration_since(last) >= interval,
                        None => false, // Initial startup scan is already triggered by app boot
                    };
                    if due {
                        debug!("Scheduled update interval elapsed; triggering automatic scan");
                        if trigger_tx.send(()).is_err() {
                            break;
                        }
                    }
                }
                res = settings_rx.changed() => {
                    if res.is_err() {
                        break;
                    }
                }
                res = last_scan_rx.changed() => {
                    if res.is_err() {
                        break;
                    }
                }
            }
        }
    })
}
