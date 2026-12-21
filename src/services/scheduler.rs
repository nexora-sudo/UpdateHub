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

/// Spawns the background scheduler task that sleeps cleanly until the next check is due
/// (with zero periodic timer wakeups when `auto_check_enabled` is disabled).
pub fn spawn_scheduler(
    mut settings_rx: watch::Receiver<AppSettings>,
    mut last_scan_rx: watch::Receiver<Option<DateTime<Utc>>>,
    trigger_tx: mpsc::UnboundedSender<()>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        info!("Automatic check scheduler started");

        loop {
            let (auto_enabled, interval_minutes) = {
                let s = settings_rx.borrow();
                (
                    s.auto_check_enabled,
                    s.check_interval_minutes.clamp(15, 10_080),
                )
            };

            // Park completely with zero timer wakeups when automatic checks are disabled.
            if !auto_enabled {
                if settings_rx.changed().await.is_err() {
                    break;
                }
                continue;
            }

            let last_scan = *last_scan_rx.borrow();
            let interval = Duration::minutes(i64::from(interval_minutes));
            let sleep_duration = match last_scan {
                Some(last) => {
                    let remaining = (last + interval).signed_duration_since(Utc::now());
                    if remaining <= Duration::zero() {
                        debug!("Scheduled update interval elapsed; triggering automatic scan");
                        if trigger_tx.send(()).is_err() {
                            break;
                        }
                        // Cooldown before re-checking so a slow scan doesn't spam triggers.
                        std::time::Duration::from_secs(60)
                    } else {
                        let secs = remaining.num_seconds().clamp(30, 300) as u64;
                        std::time::Duration::from_secs(secs)
                    }
                }
                // Wait for the initial startup scan to record `last_scan_at`.
                None => std::time::Duration::from_secs(60),
            };

            tokio::select! {
                _ = tokio::time::sleep(sleep_duration) => {}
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
