use std::collections::VecDeque;
use std::time::Duration;

use super::models::{RATE_WINDOW, RateSample};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Throughput {
    pub(crate) bits_per_second: Option<f64>,
    pub(crate) total_bytes: u64,
}

pub(crate) fn throughput(samples: &VecDeque<RateSample>) -> Throughput {
    let Some(latest) = samples.back().copied() else {
        return Throughput::default();
    };
    let window_start = latest.elapsed.saturating_sub(RATE_WINDOW);
    let Some(first) = samples
        .iter()
        .copied()
        .find(|sample| sample.elapsed >= window_start)
    else {
        return Throughput {
            bits_per_second: None,
            total_bytes: latest.total_bytes,
        };
    };
    let elapsed = latest.elapsed.saturating_sub(first.elapsed).as_secs_f64();
    let transferred = latest.total_bytes.saturating_sub(first.total_bytes);
    Throughput {
        bits_per_second: (elapsed > 0.0).then_some(transferred as f64 * 8.0 / elapsed),
        total_bytes: latest.total_bytes,
    }
}

pub(crate) fn latency_average(samples: &[Option<Duration>]) -> Option<Duration> {
    let mut successes = samples.iter().flatten();
    let first = *successes.next()?;
    let (sum, count) = successes.fold((first.as_nanos(), 1_u128), |(sum, count), value| {
        (sum + value.as_nanos(), count + 1)
    });
    Some(Duration::from_nanos((sum / count) as u64))
}

#[cfg(test)]
mod tests {
    use super::{latency_average, throughput};
    use crate::features::speedtest::models::RateSample;
    use std::collections::VecDeque;
    use std::time::Duration;

    #[test]
    fn empty_or_single_sample_has_no_rate_but_keeps_byte_total() {
        assert_eq!(throughput(&VecDeque::new()).bits_per_second, None);
        let samples = VecDeque::from([RateSample {
            elapsed: Duration::from_secs(1),
            total_bytes: 120,
        }]);
        assert_eq!(throughput(&samples).bits_per_second, None);
        assert_eq!(throughput(&samples).total_bytes, 120);
    }

    #[test]
    fn rate_uses_byte_delta_over_the_five_second_window() {
        let samples = VecDeque::from([
            RateSample {
                elapsed: Duration::ZERO,
                total_bytes: 0,
            },
            RateSample {
                elapsed: Duration::from_secs(1),
                total_bytes: 1_000,
            },
            RateSample {
                elapsed: Duration::from_secs(4),
                total_bytes: 4_000,
            },
            RateSample {
                elapsed: Duration::from_secs(6),
                total_bytes: 8_000,
            },
        ]);
        let result = throughput(&samples);
        assert_eq!(result.total_bytes, 8_000);
        assert_eq!(result.bits_per_second, Some(11_200.0));
    }

    #[test]
    fn failed_latency_probes_are_omitted_and_all_failures_are_unavailable() {
        let samples = [
            Some(Duration::from_millis(10)),
            None,
            Some(Duration::from_millis(20)),
        ];
        assert_eq!(latency_average(&samples), Some(Duration::from_millis(15)));
        assert_eq!(latency_average(&[None, None]), None);
    }
}
