#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FeatureId {
    Ping,
    SpeedTest,
    Dns,
    Traffic,
}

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
