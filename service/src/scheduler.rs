use std::sync::Arc;
use std::time::Duration;

use tokio::time::{interval, Instant, MissedTickBehavior};
use tracing::info;

use crate::model::{ScanPreset, AUTOMATIC_SCAN_TIMEOUT};
use crate::state::AppState;

const TICK: Duration = Duration::from_secs(2);

/// Decides whether an automatic scan is due.
///
/// `since_last` is `None` when no automatic scan has run yet; the first scan then
/// happens right away (unless automatic scanning is off) so devices do not stay
/// "unknown" until the first interval has passed.
pub fn due(preset: ScanPreset, scanning: bool, since_last: Option<Duration>) -> bool {
    if scanning {
        return false;
    }
    match (preset.interval_secs(), since_last) {
        (None, _) => false,
        (Some(0), _) => true,
        (Some(_), None) => true,
        (Some(interval), Some(elapsed)) => elapsed >= Duration::from_secs(interval),
    }
}

/// Queues automatic scans according to the current preset until shutdown.
pub async fn run(state: Arc<AppState>) {
    let mut ticker = interval(TICK);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut last_scan: Option<Instant> = None;

    loop {
        tokio::select! {
            _ = state.shutdown.cancelled() => break,
            _ = ticker.tick() => {}
        }

        let preset = state.settings().preset;
        let since_last = last_scan.map(|at| at.elapsed());
        if due(preset, state.is_scanning(), since_last) {
            info!("automatic scan ({})", preset.as_str());
            last_scan = Some(Instant::now());
            state.request_scan(state.device_addresses(), AUTOMATIC_SCAN_TIMEOUT);
        }
    }
    info!("scheduler stopped");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::testing::app_state;

    #[test]
    fn never_is_never_due() {
        assert!(!due(ScanPreset::Never, false, None));
        assert!(!due(
            ScanPreset::Never,
            false,
            Some(Duration::from_secs(99999))
        ));
    }

    #[test]
    fn nothing_is_due_while_scanning() {
        assert!(!due(ScanPreset::Continuous, true, None));
        assert!(!due(
            ScanPreset::Often,
            true,
            Some(Duration::from_secs(999))
        ));
    }

    #[test]
    fn the_first_scan_is_immediate() {
        assert!(due(ScanPreset::Balanced, false, None));
        assert!(due(ScanPreset::Rarely, false, None));
    }

    #[test]
    fn intervals_are_respected() {
        assert!(!due(
            ScanPreset::Often,
            false,
            Some(Duration::from_secs(29))
        ));
        assert!(due(ScanPreset::Often, false, Some(Duration::from_secs(30))));
        assert!(!due(
            ScanPreset::Balanced,
            false,
            Some(Duration::from_secs(599))
        ));
        assert!(due(
            ScanPreset::Balanced,
            false,
            Some(Duration::from_secs(600))
        ));
        assert!(due(
            ScanPreset::Rarely,
            false,
            Some(Duration::from_secs(3600))
        ));
    }

    #[test]
    fn continuous_scans_whenever_idle() {
        assert!(due(ScanPreset::Continuous, false, Some(Duration::ZERO)));
    }

    #[tokio::test(start_paused = true)]
    async fn queues_scans_for_every_device_and_stops_on_shutdown() {
        let (state, mut rx, _dir) = app_state();
        let task = tokio::spawn(run(state.clone()));

        // First tick fires immediately: the balanced preset scans right away.
        tokio::time::sleep(Duration::from_secs(1)).await;
        let request = rx.try_recv().expect("an automatic scan was queued");
        assert_eq!(request.targets.len(), 2);
        assert_eq!(request.timeout_secs, AUTOMATIC_SCAN_TIMEOUT);

        // Not due again before the interval has passed.
        tokio::time::sleep(Duration::from_secs(60)).await;
        assert!(rx.try_recv().is_err());

        state.shutdown.cancel();
        task.await.unwrap();
    }
}
