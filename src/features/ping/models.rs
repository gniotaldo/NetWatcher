use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr};
use std::time::{Duration, Instant, SystemTime};

pub(crate) const PROBE_INTERVAL: Duration = Duration::from_secs(1);
pub(crate) const PROBE_TIMEOUT: Duration = Duration::from_secs(1);
pub(crate) const STALE_AFTER: Duration = Duration::from_secs(3);
pub(crate) const OUTCOME_WINDOW: usize = 60;
pub(crate) const MAX_TARGETS: usize = 16;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct TargetId(pub(crate) u64);

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum TargetKind {
    DefaultGateway,
    IpAddress(IpAddr),
    Hostname(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PingTarget {
    pub(crate) id: TargetId,
    pub(crate) label: String,
    pub(crate) kind: TargetKind,
}

impl PingTarget {
    pub(crate) fn defaults() -> Vec<Self> {
        vec![
            Self {
                id: TargetId(1),
                label: "Local router".to_owned(),
                kind: TargetKind::DefaultGateway,
            },
            Self {
                id: TargetId(2),
                label: "1.1.1.1".to_owned(),
                kind: TargetKind::IpAddress(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1))),
            },
            Self {
                id: TargetId(3),
                label: "8.8.8.8".to_owned(),
                kind: TargetKind::IpAddress(IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8))),
            },
        ]
    }

    pub(crate) fn from_input(id: TargetId, input: &str) -> Result<Self, TargetInputError> {
        let input = input.trim();
        if input.is_empty() {
            return Err(TargetInputError::Empty);
        }

        let kind = if let Ok(address) = input.parse::<IpAddr>() {
            TargetKind::IpAddress(address)
        } else if is_valid_hostname(input) {
            TargetKind::Hostname(input.to_owned())
        } else {
            return Err(TargetInputError::Invalid);
        };

        Ok(Self {
            id,
            label: input.to_owned(),
            kind,
        })
    }

    pub(crate) fn duplicate_key(&self) -> String {
        match &self.kind {
            TargetKind::DefaultGateway => "default-gateway".to_owned(),
            TargetKind::IpAddress(address) => address.to_string(),
            TargetKind::Hostname(hostname) => hostname.trim_end_matches('.').to_ascii_lowercase(),
        }
    }
}

fn is_valid_hostname(hostname: &str) -> bool {
    if !hostname.is_ascii()
        || hostname.len() > 253
        || hostname
            .chars()
            .any(|character| matches!(character, '/' | '\\' | ':' | '@'))
    {
        return false;
    }

    let hostname = hostname.strip_suffix('.').unwrap_or(hostname);
    if hostname.is_empty() {
        return false;
    }

    hostname.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && label.as_bytes()[0].is_ascii_alphanumeric()
            && label.as_bytes()[label.len() - 1].is_ascii_alphanumeric()
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TargetInputError {
    Empty,
    Invalid,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ProbeOutcome {
    Success(Duration),
    Timeout,
    Unreachable,
    Error(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PingSample {
    pub(crate) occurred_at: SystemTime,
    pub(crate) monotonic_at: Instant,
    pub(crate) outcome: ProbeOutcome,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum TargetStatus {
    Idle,
    Resolving,
    Running,
    TimedOut,
    Unreachable,
    Stale,
    Stopping,
    Error(String),
}

impl TargetStatus {
    pub(crate) fn label(&self) -> &str {
        match self {
            Self::Idle => "Ready",
            Self::Resolving => "Resolving target…",
            Self::Running => "Monitoring",
            Self::TimedOut => "Timed out",
            Self::Unreachable => "Unreachable",
            Self::Stale => "Stale",
            Self::Stopping => "Stopping",
            Self::Error(_) => "Error",
        }
    }
}

pub(crate) struct PingTargetState {
    pub(crate) target: PingTarget,
    pub(crate) resolved_address: Option<IpAddr>,
    pub(crate) status: TargetStatus,
    pub(crate) samples: VecDeque<PingSample>,
    pub(crate) last_event_at: Option<Instant>,
}

impl PingTargetState {
    pub(crate) fn new(target: PingTarget) -> Self {
        Self {
            target,
            resolved_address: None,
            status: TargetStatus::Idle,
            samples: VecDeque::with_capacity(OUTCOME_WINDOW),
            last_event_at: None,
        }
    }

    pub(crate) fn set_resolving(&mut self) {
        self.resolved_address = None;
        self.status = TargetStatus::Resolving;
        self.last_event_at = Some(Instant::now());
    }

    pub(crate) fn add_sample(&mut self, sample: PingSample) {
        self.status = match &sample.outcome {
            ProbeOutcome::Success(_) => TargetStatus::Running,
            ProbeOutcome::Timeout => TargetStatus::TimedOut,
            ProbeOutcome::Unreachable => TargetStatus::Unreachable,
            ProbeOutcome::Error(message) => TargetStatus::Error(message.clone()),
        };
        self.last_event_at = Some(sample.monotonic_at);
        if self.samples.len() == OUTCOME_WINDOW {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    pub(crate) fn effective_status(&self, now: Instant) -> TargetStatus {
        if self.status == TargetStatus::Running
            && self
                .last_event_at
                .is_some_and(|last| now.saturating_duration_since(last) >= STALE_AFTER)
        {
            TargetStatus::Stale
        } else {
            self.status.clone()
        }
    }

    pub(crate) fn reset_for_start(&mut self) {
        self.resolved_address = None;
        self.status = TargetStatus::Resolving;
        self.samples.clear();
        self.last_event_at = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::{PingTarget, TargetId, TargetInputError, TargetKind};
    use std::net::{IpAddr, Ipv4Addr};

    #[test]
    fn accepts_ipv4_ipv6_and_hostnames() {
        assert_eq!(
            PingTarget::from_input(TargetId(4), "192.0.2.1")
                .unwrap()
                .kind,
            TargetKind::IpAddress(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1)))
        );
        assert_eq!(
            PingTarget::from_input(TargetId(5), "2001:db8::1")
                .unwrap()
                .kind,
            TargetKind::IpAddress(IpAddr::V6("2001:db8::1".parse().unwrap()))
        );
        assert!(matches!(
            PingTarget::from_input(TargetId(5), "example.net").unwrap().kind,
            TargetKind::Hostname(hostname) if hostname == "example.net"
        ));
    }

    #[test]
    fn trims_input_and_rejects_empty_or_malformed_names() {
        assert_eq!(
            PingTarget::from_input(TargetId(1), "  "),
            Err(TargetInputError::Empty)
        );
        assert_eq!(
            PingTarget::from_input(TargetId(1), "https://example.net"),
            Err(TargetInputError::Invalid)
        );
        assert_eq!(
            PingTarget::from_input(TargetId(1), "bad..name"),
            Err(TargetInputError::Invalid)
        );
        assert_eq!(
            PingTarget::from_input(TargetId(1), "  Example.net  ")
                .unwrap()
                .label,
            "Example.net"
        );
    }

    #[test]
    fn hostname_duplicate_key_ignores_case_and_final_dot() {
        let first = PingTarget::from_input(TargetId(1), "Example.NET").unwrap();
        let second = PingTarget::from_input(TargetId(2), "example.net.").unwrap();
        assert_eq!(first.duplicate_key(), second.duplicate_key());
    }

    #[test]
    fn outcome_window_retains_only_the_last_sixty_samples() {
        use super::{OUTCOME_WINDOW, PingSample, PingTargetState, ProbeOutcome};
        use std::time::{Duration, Instant, SystemTime};

        let mut state = PingTargetState::new(PingTarget::defaults().remove(0));
        for index in 0..=OUTCOME_WINDOW {
            state.add_sample(PingSample {
                occurred_at: SystemTime::now(),
                monotonic_at: Instant::now(),
                outcome: ProbeOutcome::Success(Duration::from_millis(index as u64)),
            });
        }

        assert_eq!(state.samples.len(), OUTCOME_WINDOW);
        assert_eq!(
            state.samples.front().map(|sample| &sample.outcome),
            Some(&ProbeOutcome::Success(Duration::from_millis(1)))
        );
    }

    #[test]
    fn stale_success_is_not_current_and_a_timeout_remains_distinct() {
        use super::{PingSample, PingTargetState, ProbeOutcome, STALE_AFTER, TargetStatus};
        use std::time::{Duration, Instant, SystemTime};

        let mut state = PingTargetState::new(PingTarget::defaults().remove(0));
        let sample_time = Instant::now();
        state.status = TargetStatus::Running;
        state.last_event_at = Some(sample_time);
        assert_eq!(
            state.effective_status(sample_time + STALE_AFTER),
            TargetStatus::Stale
        );

        state.add_sample(PingSample {
            occurred_at: SystemTime::now(),
            monotonic_at: sample_time + STALE_AFTER,
            outcome: ProbeOutcome::Timeout,
        });
        assert_eq!(
            state.effective_status(sample_time + STALE_AFTER + Duration::from_secs(10)),
            TargetStatus::TimedOut
        );
    }
}
