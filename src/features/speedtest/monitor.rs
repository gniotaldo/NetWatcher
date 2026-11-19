use std::collections::VecDeque;
use std::time::Duration;

use crate::shared::models::FeatureStatus;

use super::calculations::{Throughput, latency_average, throughput};
use super::engine::{SpeedEngine, SpeedEvent};
use super::models::{MAX_RATE_SAMPLES, RateSample, SpeedStatus, TransferDirection};

pub(crate) struct SpeedTest {
    engine: SpeedEngine,
    pub(crate) status: SpeedStatus,
    pub(crate) direction: Option<TransferDirection>,
    pub(crate) user_consent: bool,
    pub(crate) status_message: Option<String>,
    pub(crate) server_host: Option<String>,
    pub(crate) samples: VecDeque<RateSample>,
    pub(crate) baseline_latency: Option<Duration>,
    pub(crate) loaded_latency_samples: VecDeque<Option<Duration>>,
}

impl Default for SpeedTest {
    fn default() -> Self {
        Self {
            engine: SpeedEngine::default(),
            status: SpeedStatus::Ready,
            direction: None,
            user_consent: false,
            status_message: None,
            server_host: None,
            samples: VecDeque::with_capacity(MAX_RATE_SAMPLES),
            baseline_latency: None,
            loaded_latency_samples: VecDeque::with_capacity(MAX_RATE_SAMPLES),
        }
    }
}

impl SpeedTest {
    pub(crate) fn poll(&mut self) {
        for event in self.engine.drain_events() {
            match event {
                SpeedEvent::Status(status) => {
                    self.status_message = match &status {
                        SpeedStatus::Error(message) => Some(message.clone()),
                        _ => None,
                    };
                    self.status = status;
                }
                SpeedEvent::ServerSelected { host } | SpeedEvent::Connected { host } => {
                    self.server_host = Some(host)
                }
                SpeedEvent::Progress {
                    elapsed,
                    total_bytes,
                } => {
                    let sample = RateSample {
                        elapsed,
                        total_bytes,
                    };
                    super::models::push_rate_sample(&mut self.samples, sample);
                }
                SpeedEvent::BaselineLatency(latency) => self.baseline_latency = latency,
                SpeedEvent::LoadedLatency(latency) => {
                    if self.loaded_latency_samples.len() == MAX_RATE_SAMPLES {
                        self.loaded_latency_samples.pop_front();
                    }
                    self.loaded_latency_samples.push_back(latency);
                }
            }
        }
        self.engine.prune_finished();
    }

    pub(crate) fn start(&mut self, direction: TransferDirection) {
        if !self.can_start() {
            return;
        }
        self.status = SpeedStatus::Discovering;
        self.direction = Some(direction);
        self.status_message = None;
        self.server_host = None;
        self.samples.clear();
        self.baseline_latency = None;
        self.loaded_latency_samples.clear();
        if let Err(message) = self.engine.start(direction) {
            self.status = SpeedStatus::Error(message.clone());
            self.status_message = Some(message);
        }
    }

    pub(crate) fn stop(&mut self) {
        if self.is_active() {
            self.status = SpeedStatus::Stopping;
            self.engine.stop();
        }
    }

    pub(crate) fn can_start(&self) -> bool {
        self.user_consent
            && matches!(
                self.status,
                SpeedStatus::Ready
                    | SpeedStatus::Stopped
                    | SpeedStatus::Completed
                    | SpeedStatus::NoCapacity
                    | SpeedStatus::Error(_)
            )
    }

    pub(crate) fn is_active(&self) -> bool {
        matches!(
            self.status,
            SpeedStatus::Discovering
                | SpeedStatus::MeasuringBaseline
                | SpeedStatus::Connecting
                | SpeedStatus::Running
                | SpeedStatus::Stopping
        )
    }

    pub(crate) fn throughput(&self) -> Throughput {
        throughput(&self.samples)
    }

    pub(crate) fn loaded_latency(&self) -> Option<Duration> {
        latency_average(
            &self
                .loaded_latency_samples
                .iter()
                .copied()
                .collect::<Vec<_>>(),
        )
    }

    pub(crate) fn feature_status(&self) -> FeatureStatus {
        match self.status {
            SpeedStatus::Discovering
            | SpeedStatus::MeasuringBaseline
            | SpeedStatus::Connecting
            | SpeedStatus::Running => FeatureStatus::Running,
            SpeedStatus::Stopping => FeatureStatus::Stopping,
            SpeedStatus::Error(_) | SpeedStatus::NoCapacity => FeatureStatus::Error,
            SpeedStatus::Ready | SpeedStatus::Stopped | SpeedStatus::Completed => {
                FeatureStatus::Ready
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SpeedTest;
    use crate::features::speedtest::models::{SpeedStatus, TransferDirection};

    #[test]
    fn consent_is_required_before_starting() {
        let mut test = SpeedTest::default();
        assert!(!test.can_start());
        test.user_consent = true;
        assert!(test.can_start());
    }

    #[test]
    fn resume_starts_a_fresh_bounded_test_and_resets_samples() {
        let mut test = SpeedTest::default();
        test.user_consent = true;
        test.status = SpeedStatus::Stopped;
        test.start(TransferDirection::Download);
        assert_eq!(test.direction, Some(TransferDirection::Download));
        assert!(test.samples.is_empty());
        assert!(matches!(
            test.status,
            SpeedStatus::Discovering | SpeedStatus::Error(_)
        ));
    }
}
