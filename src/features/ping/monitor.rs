use crate::shared::models::FeatureStatus;

use super::engine::{PingEngine, PingEvent};
use super::models::{
    MAX_TARGETS, PingSample, PingTarget, PingTargetState, TargetId, TargetInputError, TargetKind,
    TargetStatus,
};

pub(crate) struct PingMonitor {
    engine: PingEngine,
    pub(crate) targets: Vec<PingTargetState>,
    pub(crate) input: String,
    pub(crate) status: FeatureStatus,
    pub(crate) status_message: Option<String>,
    next_target_id: u64,
}

impl Default for PingMonitor {
    fn default() -> Self {
        Self {
            engine: PingEngine::default(),
            targets: PingTarget::defaults()
                .into_iter()
                .map(PingTargetState::new)
                .collect(),
            input: String::new(),
            status: FeatureStatus::Ready,
            status_message: None,
            next_target_id: 4,
        }
    }
}

impl PingMonitor {
    pub(crate) fn poll(&mut self) {
        for envelope in self.engine.drain_events() {
            match envelope.payload {
                PingEvent::TargetResolved { target_id, address } => {
                    if let Some(target) = self.find_target_mut(target_id) {
                        target.resolved_address = Some(address);
                        target.status = TargetStatus::Running;
                        target.last_event_at = Some(envelope.monotonic_at);
                    }
                }
                PingEvent::ProbeCompleted { target_id, outcome } => {
                    if let Some(target) = self.find_target_mut(target_id) {
                        target.add_sample(PingSample {
                            occurred_at: envelope.occurred_at,
                            monotonic_at: envelope.monotonic_at,
                            outcome,
                        });
                    }
                }
                PingEvent::TargetFailed { target_id, message } => {
                    if let Some(target) = self.find_target_mut(target_id) {
                        target.status = TargetStatus::Error(message);
                        target.last_event_at = Some(envelope.monotonic_at);
                    }
                }
            }
        }

        for target_id in self.engine.prune_finished_workers() {
            if let Some(target) = self.find_target_mut(target_id) {
                if matches!(
                    target.status,
                    TargetStatus::Resolving | TargetStatus::Running
                ) {
                    target.status = TargetStatus::Error(
                        "The monitoring worker stopped unexpectedly.".to_owned(),
                    );
                }
            }
        }

        let active_workers = self.engine.active_worker_count();
        if self.status == FeatureStatus::Stopping && active_workers == 0 {
            for target in &mut self.targets {
                if target.status == TargetStatus::Stopping {
                    target.status = TargetStatus::Idle;
                }
            }
            self.status = FeatureStatus::Ready;
            self.status_message = None;
        } else if self.status == FeatureStatus::Running && active_workers == 0 {
            self.status = if self
                .targets
                .iter()
                .any(|target| matches!(target.status, TargetStatus::Error(_)))
            {
                FeatureStatus::Error
            } else {
                FeatureStatus::Ready
            };
        }
    }

    pub(crate) fn start(&mut self) {
        if self.status == FeatureStatus::Stopping || self.engine.active_worker_count() > 0 {
            return;
        }
        self.status_message = None;
        for target in &mut self.targets {
            target.reset_for_start();
        }

        let targets: Vec<_> = self
            .targets
            .iter()
            .map(|target| target.target.clone())
            .collect();
        for target in targets {
            if let Err(message) = self.engine.start_target(target.clone()) {
                if let Some(state) = self.find_target_mut(target.id) {
                    state.status = TargetStatus::Error(message.clone());
                }
                self.status_message = Some(message);
            }
        }
        self.refresh_feature_status();
    }

    pub(crate) fn stop(&mut self) {
        if self.engine.active_worker_count() == 0 {
            self.status = FeatureStatus::Ready;
            for target in &mut self.targets {
                if !matches!(target.status, TargetStatus::Error(_)) {
                    target.status = TargetStatus::Idle;
                }
            }
            return;
        }

        for target in &mut self.targets {
            if matches!(
                target.status,
                TargetStatus::Resolving
                    | TargetStatus::Running
                    | TargetStatus::TimedOut
                    | TargetStatus::Unreachable
                    | TargetStatus::Stale
            ) {
                target.status = TargetStatus::Stopping;
            }
        }
        self.status = FeatureStatus::Stopping;
        self.status_message = None;
        self.engine.cancel_all();
    }

    pub(crate) fn add_target(&mut self) -> Result<(), String> {
        if self.status == FeatureStatus::Stopping {
            return Err("Wait for monitoring to stop before adding a target.".to_owned());
        }
        if self.targets.len() >= MAX_TARGETS {
            return Err(format!(
                "You can monitor up to {MAX_TARGETS} targets per session."
            ));
        }

        let target = PingTarget::from_input(TargetId(self.next_target_id), &self.input).map_err(
            |error| match error {
                TargetInputError::Empty => "Enter an IP address or hostname.".to_owned(),
                TargetInputError::Invalid => {
                    "Enter a valid IP address or ASCII hostname without a URL or port.".to_owned()
                }
            },
        )?;
        let duplicate_key = target.duplicate_key();
        if self.targets.iter().any(|existing| {
            existing.target.duplicate_key() == duplicate_key
                || matches!(&target.kind, TargetKind::IpAddress(address) if existing.resolved_address == Some(*address))
        }) {
            return Err("That target is already in the list.".to_owned());
        }

        self.next_target_id += 1;
        self.input.clear();
        self.status_message = None;
        let mut state = PingTargetState::new(target.clone());
        if self.status == FeatureStatus::Running {
            state.set_resolving();
            if let Err(message) = self.engine.start_target(target) {
                state.status = TargetStatus::Error(message.clone());
                self.status_message = Some(message);
            }
        }
        self.targets.push(state);
        self.refresh_feature_status();
        Ok(())
    }

    pub(crate) fn remove_target(&mut self, target_id: TargetId) {
        self.engine.cancel_target(target_id);
        self.targets.retain(|target| target.target.id != target_id);
        self.refresh_feature_status();
    }

    pub(crate) fn can_start(&self) -> bool {
        !self.targets.is_empty()
            && matches!(self.status, FeatureStatus::Ready | FeatureStatus::Error)
    }

    pub(crate) fn is_active(&self) -> bool {
        matches!(
            self.status,
            FeatureStatus::Running | FeatureStatus::Stopping
        )
    }

    fn find_target_mut(&mut self, target_id: TargetId) -> Option<&mut PingTargetState> {
        self.targets
            .iter_mut()
            .find(|target| target.target.id == target_id)
    }

    fn refresh_feature_status(&mut self) {
        if self.status == FeatureStatus::Stopping {
            return;
        }
        if self.engine.active_worker_count() > 0 {
            self.status = FeatureStatus::Running;
        } else if self
            .targets
            .iter()
            .any(|target| matches!(target.status, TargetStatus::Error(_)))
        {
            self.status = FeatureStatus::Error;
        } else {
            self.status = FeatureStatus::Ready;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PingMonitor;
    use crate::features::ping::models::{MAX_TARGETS, PingTarget, TargetId};

    #[test]
    fn monitor_starts_ready_with_required_default_targets() {
        let monitor = PingMonitor::default();
        assert_eq!(monitor.targets.len(), 3);
        assert_eq!(monitor.targets[0].target.label, "Local router");
        assert_eq!(monitor.targets[1].target.label, "1.1.1.1");
        assert_eq!(monitor.targets[2].target.label, "8.8.8.8");
        assert!(monitor.can_start());
    }

    #[test]
    fn added_targets_are_trimmed_and_duplicates_are_rejected() {
        let mut monitor = PingMonitor::default();
        monitor.input = " Example.net ".to_owned();
        assert_eq!(monitor.add_target(), Ok(()));
        assert_eq!(monitor.targets[3].target.label, "Example.net");
        monitor.input = "example.NET.".to_owned();
        assert_eq!(
            monitor.add_target(),
            Err("That target is already in the list.".to_owned())
        );
    }

    #[test]
    fn adding_invalid_input_does_not_change_the_list() {
        let mut monitor = PingMonitor::default();
        monitor.input = "https://example.net".to_owned();
        let initial_count = monitor.targets.len();
        assert!(monitor.add_target().is_err());
        assert_eq!(monitor.targets.len(), initial_count);
    }

    #[test]
    fn session_target_limit_is_enforced() {
        let mut monitor = PingMonitor::default();
        for index in monitor.targets.len()..MAX_TARGETS {
            monitor
                .targets
                .push(crate::features::ping::models::PingTargetState::new(
                    PingTarget::from_input(
                        TargetId(index as u64 + 1),
                        &format!("host-{index}.net"),
                    )
                    .unwrap(),
                ));
        }
        monitor.input = "extra.example.net".to_owned();
        assert!(monitor.add_target().unwrap_err().contains("up to 16"));
        assert_eq!(monitor.targets.len(), MAX_TARGETS);
    }
}
