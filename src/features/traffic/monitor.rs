use std::time::{Duration, SystemTime};

use crate::shared::models::FeatureStatus;

use super::engine::{TrafficEngine, TrafficEvent};
use super::models::{TrafficFilter, TrafficSnapshot};

const STALE_AFTER: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TrafficRunState {
    Ready,
    Refreshing,
    Stopping,
    Error,
}

impl TrafficRunState {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Ready => "Ready",
            Self::Refreshing => "Refreshing connections",
            Self::Stopping => "Stopping refresh",
            Self::Error => "Refresh failed",
        }
    }
}

pub(crate) struct TrafficAnalyzer {
    engine: TrafficEngine,
    pub(crate) filter: TrafficFilter,
    pub(crate) snapshot: Option<TrafficSnapshot>,
    pub(crate) state: TrafficRunState,
    pub(crate) status_message: Option<String>,
}

impl Default for TrafficAnalyzer {
    fn default() -> Self {
        Self {
            engine: TrafficEngine::default(),
            filter: TrafficFilter::default(),
            snapshot: None,
            state: TrafficRunState::Ready,
            status_message: None,
        }
    }
}

impl TrafficAnalyzer {
    pub(crate) fn poll(&mut self) {
        for event in self.engine.drain_events() {
            match event {
                TrafficEvent::Snapshot(snapshot) => {
                    self.snapshot = Some(snapshot);
                    self.state = TrafficRunState::Ready;
                    self.status_message = None;
                }
                TrafficEvent::Failed(error) => {
                    self.state = TrafficRunState::Error;
                    self.status_message = Some(error);
                }
                TrafficEvent::Stopped => {
                    self.state = TrafficRunState::Ready;
                }
            }
        }
        self.engine.prune_finished();
    }

    pub(crate) fn refresh(&mut self) -> Result<(), String> {
        if let Err(error) = self.engine.refresh() {
            self.state = TrafficRunState::Error;
            self.status_message = Some(error.clone());
            return Err(error);
        }
        self.state = TrafficRunState::Refreshing;
        self.status_message = None;
        Ok(())
    }

    pub(crate) fn stop(&mut self) {
        if self.engine.is_active() {
            self.state = TrafficRunState::Stopping;
            self.engine.stop();
        }
    }

    pub(crate) fn is_active(&self) -> bool {
        self.engine.is_active()
    }

    pub(crate) fn feature_status(&self) -> FeatureStatus {
        match self.state {
            TrafficRunState::Refreshing => FeatureStatus::Running,
            TrafficRunState::Stopping => FeatureStatus::Stopping,
            TrafficRunState::Error => FeatureStatus::Error,
            TrafficRunState::Ready => {
                if self
                    .snapshot
                    .as_ref()
                    .is_some_and(|snapshot| !snapshot.warnings.is_empty())
                {
                    FeatureStatus::Error
                } else {
                    FeatureStatus::Ready
                }
            }
        }
    }

    pub(crate) fn is_stale(&self, now: SystemTime) -> bool {
        self.snapshot_age(now).is_some_and(|age| age >= STALE_AFTER)
    }

    pub(crate) fn duration_until_stale(&self, now: SystemTime) -> Option<Duration> {
        self.snapshot_age(now)
            .filter(|age| *age < STALE_AFTER)
            .map(|age| STALE_AFTER - age + Duration::from_millis(10))
    }

    fn snapshot_age(&self, now: SystemTime) -> Option<Duration> {
        self.snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.captured_at)
            .and_then(|captured| now.duration_since(captured).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::{STALE_AFTER, TrafficAnalyzer};
    use crate::features::traffic::models::TrafficSnapshot;
    use std::time::{Duration, SystemTime};

    #[test]
    fn marks_old_snapshots_stale_without_replacing_them_with_zero_rows() {
        let captured_at = SystemTime::now() - STALE_AFTER - Duration::from_secs(1);
        let mut analyzer = TrafficAnalyzer::default();
        analyzer.snapshot = Some(TrafficSnapshot {
            captured_at: Some(captured_at),
            ..TrafficSnapshot::default()
        });
        assert!(analyzer.is_stale(SystemTime::now()));
        assert!(analyzer.snapshot.as_ref().unwrap().entries.is_empty());
    }

    #[test]
    fn schedules_a_repaint_for_the_snapshot_stale_deadline() {
        let captured_at = SystemTime::now();
        let mut analyzer = TrafficAnalyzer::default();
        analyzer.snapshot = Some(TrafficSnapshot {
            captured_at: Some(captured_at),
            ..TrafficSnapshot::default()
        });
        let delay = analyzer.duration_until_stale(captured_at).unwrap();
        assert!(delay >= STALE_AFTER);
        assert!(
            analyzer
                .duration_until_stale(captured_at + STALE_AFTER)
                .is_none()
        );
    }
}
