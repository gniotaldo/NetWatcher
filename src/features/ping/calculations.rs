use std::collections::VecDeque;
use std::time::Duration;

use super::models::{PingSample, ProbeOutcome};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PingMetrics {
    pub(crate) current_rtt: Option<Duration>,
    pub(crate) min_rtt: Option<Duration>,
    pub(crate) max_rtt: Option<Duration>,
    pub(crate) average_rtt: Option<Duration>,
    pub(crate) jitter: Option<Duration>,
    pub(crate) packet_loss_percent: Option<f64>,
}

pub(crate) fn summarize(samples: &VecDeque<PingSample>) -> PingMetrics {
    let mut successes = Vec::new();
    let mut attempts = 0usize;
    let mut lost = 0usize;
    let mut jitter_total_nanos = 0u128;
    let mut jitter_pairs = 0u128;
    let mut previous_success = None;

    for sample in samples {
        match &sample.outcome {
            ProbeOutcome::Success(rtt) => {
                attempts += 1;
                successes.push(*rtt);
                if let Some(previous) = previous_success {
                    jitter_total_nanos += rtt.abs_diff(previous).as_nanos();
                    jitter_pairs += 1;
                }
                previous_success = Some(*rtt);
            }
            ProbeOutcome::Timeout | ProbeOutcome::Unreachable => {
                attempts += 1;
                lost += 1;
                previous_success = None;
            }
            ProbeOutcome::Error(_) => previous_success = None,
        }
    }

    let current_rtt = samples.back().and_then(|sample| match &sample.outcome {
        ProbeOutcome::Success(rtt) => Some(*rtt),
        ProbeOutcome::Timeout | ProbeOutcome::Unreachable | ProbeOutcome::Error(_) => None,
    });
    let (min_rtt, max_rtt, average_rtt) = if successes.is_empty() {
        (None, None, None)
    } else {
        let min = successes.iter().copied().min();
        let max = successes.iter().copied().max();
        let sum_nanos: u128 = successes.iter().map(Duration::as_nanos).sum();
        let mean = Duration::from_nanos((sum_nanos / successes.len() as u128) as u64);
        (min, max, Some(mean))
    };

    PingMetrics {
        current_rtt,
        min_rtt,
        max_rtt,
        average_rtt,
        jitter: (jitter_pairs > 0)
            .then(|| Duration::from_nanos((jitter_total_nanos / jitter_pairs) as u64)),
        packet_loss_percent: (attempts > 0).then(|| lost as f64 * 100.0 / attempts as f64),
    }
}

#[cfg(test)]
mod tests {
    use super::summarize;
    use crate::features::ping::models::{PingSample, ProbeOutcome};
    use std::collections::VecDeque;
    use std::time::{Duration, Instant, SystemTime};

    fn samples(outcomes: impl IntoIterator<Item = ProbeOutcome>) -> VecDeque<PingSample> {
        outcomes
            .into_iter()
            .map(|outcome| PingSample {
                occurred_at: SystemTime::now(),
                monotonic_at: Instant::now(),
                outcome,
            })
            .collect()
    }

    #[test]
    fn empty_window_has_no_measurements_or_loss_percentage() {
        assert_eq!(summarize(&VecDeque::new()), Default::default());
    }

    #[test]
    fn single_success_provides_current_and_rtt_statistics_but_no_jitter() {
        let metrics = summarize(&samples([ProbeOutcome::Success(Duration::from_millis(12))]));
        assert_eq!(metrics.current_rtt, Some(Duration::from_millis(12)));
        assert_eq!(metrics.min_rtt, Some(Duration::from_millis(12)));
        assert_eq!(metrics.max_rtt, Some(Duration::from_millis(12)));
        assert_eq!(metrics.average_rtt, Some(Duration::from_millis(12)));
        assert_eq!(metrics.jitter, None);
        assert_eq!(metrics.packet_loss_percent, Some(0.0));
    }

    #[test]
    fn stable_and_variable_successes_have_expected_statistics_and_jitter() {
        let stable = summarize(&samples([
            ProbeOutcome::Success(Duration::from_millis(10)),
            ProbeOutcome::Success(Duration::from_millis(10)),
            ProbeOutcome::Success(Duration::from_millis(10)),
        ]));
        assert_eq!(stable.jitter, Some(Duration::ZERO));

        let variable = summarize(&samples([
            ProbeOutcome::Success(Duration::from_millis(10)),
            ProbeOutcome::Success(Duration::from_millis(14)),
            ProbeOutcome::Success(Duration::from_millis(20)),
        ]));
        assert_eq!(variable.min_rtt, Some(Duration::from_millis(10)));
        assert_eq!(variable.max_rtt, Some(Duration::from_millis(20)));
        assert_eq!(
            variable.average_rtt,
            Some(Duration::from_nanos(44_000_000 / 3))
        );
        assert_eq!(variable.jitter, Some(Duration::from_millis(5)));
    }

    #[test]
    fn failures_clear_current_rtt_break_jitter_pairs_and_count_as_loss() {
        let metrics = summarize(&samples([
            ProbeOutcome::Success(Duration::from_millis(10)),
            ProbeOutcome::Timeout,
            ProbeOutcome::Success(Duration::from_millis(20)),
            ProbeOutcome::Unreachable,
            ProbeOutcome::Error("adapter failure".to_owned()),
        ]));
        assert_eq!(metrics.current_rtt, None);
        assert_eq!(metrics.jitter, None);
        assert_eq!(metrics.packet_loss_percent, Some(50.0));
        assert_eq!(metrics.average_rtt, Some(Duration::from_millis(15)));
    }

    #[test]
    fn local_errors_are_excluded_from_the_packet_loss_denominator() {
        let metrics = summarize(&samples([
            ProbeOutcome::Success(Duration::from_millis(8)),
            ProbeOutcome::Error("local error".to_owned()),
        ]));
        assert_eq!(metrics.packet_loss_percent, Some(0.0));
    }
}
