use std::collections::VecDeque;
use std::time::Duration;

pub(crate) const RATE_WINDOW: Duration = Duration::from_secs(5);
pub(crate) const MAX_RATE_SAMPLES: usize = 64;
pub(crate) const MAX_SESSION_DURATION: Duration = Duration::from_secs(13);
pub(crate) const ICMP_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TransferDirection {
    Download,
    Upload,
}

impl TransferDirection {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Download => "Download",
            Self::Upload => "Upload",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum SpeedStatus {
    Ready,
    Discovering,
    MeasuringBaseline,
    Connecting,
    Running,
    Stopping,
    Stopped,
    Completed,
    NoCapacity,
    Error(String),
}

impl SpeedStatus {
    pub(crate) fn label(&self) -> &str {
        match self {
            Self::Ready => "Ready",
            Self::Discovering => "Finding a test server",
            Self::MeasuringBaseline => "Measuring baseline latency",
            Self::Connecting => "Connecting",
            Self::Running => "Running",
            Self::Stopping => "Stopping",
            Self::Stopped => "Stopped",
            Self::Completed => "Completed",
            Self::NoCapacity => "No test server is currently available",
            Self::Error(_) => "Error",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct RateSample {
    pub(crate) elapsed: Duration,
    pub(crate) total_bytes: u64,
}

pub(crate) fn push_rate_sample(samples: &mut VecDeque<RateSample>, sample: RateSample) {
    if samples.len() == MAX_RATE_SAMPLES {
        samples.pop_front();
    }
    samples.push_back(sample);
    while samples.len() > 2 && sample.elapsed.saturating_sub(samples[1].elapsed) > RATE_WINDOW {
        samples.pop_front();
    }
}
