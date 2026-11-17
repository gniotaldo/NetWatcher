#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FeatureId {
    Ping,
    SpeedTest,
    Dns,
    Traffic,
}

impl FeatureId {
    pub const fn title(self) -> &'static str {
        match self {
            Self::Ping => "Ping Monitor",
            Self::SpeedTest => "Speed Test",
            Self::Dns => "DNS Analyzer",
            Self::Traffic => "Traffic Analyzer",
        }
    }
}

// These lifecycle states are part of the shared feature contract. Later feature tasks construct
// them as their engines add the corresponding transitions.
#[expect(
    dead_code,
    reason = "Reserved for lifecycle transitions implemented by feature tasks"
)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FeatureStatus {
    Planned,
    Ready,
    Running,
    Stopping,
    Error,
}

impl FeatureStatus {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Planned => "Planned",
            Self::Ready => "Ready",
            Self::Running => "Running",
            Self::Stopping => "Stopping",
            Self::Error => "Error",
        }
    }
}
