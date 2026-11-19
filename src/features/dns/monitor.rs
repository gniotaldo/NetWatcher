use std::collections::HashSet;
use std::net::IpAddr;

use crate::shared::models::FeatureStatus;

use super::engine::{DnsEngine, DnsEvent};
use super::models::{
    DnsQuery, DnsRecordType, QueryState, ResolverId, ResolverResult, validate_custom_resolver,
    validate_domain,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DnsRunState {
    Ready,
    Running,
    Stopping,
    Completed,
}

impl DnsRunState {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Ready => "Ready",
            Self::Running => "Querying resolvers",
            Self::Stopping => "Stopping",
            Self::Completed => "Completed",
        }
    }
}

pub(crate) struct DnsAnalyzer {
    engine: DnsEngine,
    pub(crate) domain: String,
    pub(crate) record_type: DnsRecordType,
    pub(crate) custom_resolver: String,
    pub(crate) selected: HashSet<ResolverId>,
    pub(crate) results: Vec<ResolverResult>,
    pub(crate) state: DnsRunState,
    pub(crate) status_message: Option<String>,
}

impl Default for DnsAnalyzer {
    fn default() -> Self {
        Self {
            engine: DnsEngine::default(),
            domain: String::new(),
            record_type: DnsRecordType::A,
            custom_resolver: String::new(),
            selected: [
                ResolverId::WindowsSystem,
                ResolverId::Google,
                ResolverId::Cloudflare,
                ResolverId::Quad9,
            ]
            .into(),
            results: Vec::new(),
            state: DnsRunState::Ready,
            status_message: None,
        }
    }
}

impl DnsAnalyzer {
    pub(crate) fn poll(&mut self) {
        for event in self.engine.drain_events() {
            match event {
                DnsEvent::Result(result) => {
                    if let Some(existing) = self
                        .results
                        .iter_mut()
                        .find(|existing| existing.resolver == result.resolver)
                    {
                        *existing = result;
                    } else {
                        self.results.push(result);
                    }
                }
                DnsEvent::Completed => self.state = DnsRunState::Completed,
                DnsEvent::Stopped => self.state = DnsRunState::Ready,
            }
        }
        self.engine.prune_finished();
    }

    pub(crate) fn start(&mut self) -> Result<(), String> {
        if self.engine.is_active() {
            return Err("A DNS comparison is already running.".to_owned());
        }
        let name = validate_domain(&self.domain)?;
        if self.selected.is_empty() {
            return Err("Select at least one resolver.".to_owned());
        }
        let custom_resolver = if self.selected.contains(&ResolverId::Custom) {
            Some(validate_custom_resolver(&self.custom_resolver)?)
        } else {
            parse_custom_if_present(&self.custom_resolver)?
        };
        let mut resolvers = vec![
            ResolverId::WindowsSystem,
            ResolverId::Google,
            ResolverId::Cloudflare,
            ResolverId::Quad9,
            ResolverId::Custom,
        ]
        .into_iter()
        .filter(|id| self.selected.contains(id))
        .collect::<Vec<_>>();
        if !self.selected.contains(&ResolverId::Custom) {
            resolvers.retain(|id| *id != ResolverId::Custom);
        }

        self.results = resolvers
            .iter()
            .copied()
            .map(|id| {
                let mut result = ResolverResult::pending(id);
                result.state = QueryState::Running;
                result
            })
            .collect();
        self.state = DnsRunState::Running;
        self.status_message = None;
        if let Err(error) = self.engine.start(DnsQuery {
            name,
            record_type: self.record_type,
            custom_resolver,
            resolvers,
        }) {
            self.state = DnsRunState::Ready;
            self.status_message = Some(error.clone());
            return Err(error);
        }
        Ok(())
    }

    pub(crate) fn stop(&mut self) {
        if self.engine.is_active() {
            self.state = DnsRunState::Stopping;
            self.engine.stop();
        }
    }

    pub(crate) fn is_active(&self) -> bool {
        self.engine.is_active()
    }

    pub(crate) fn feature_status(&self) -> FeatureStatus {
        match self.state {
            DnsRunState::Running => FeatureStatus::Running,
            DnsRunState::Stopping => FeatureStatus::Stopping,
            DnsRunState::Ready | DnsRunState::Completed => {
                if self.results.iter().any(|result| {
                    matches!(result.state, QueryState::Timeout | QueryState::Error(_))
                }) {
                    FeatureStatus::Error
                } else {
                    FeatureStatus::Ready
                }
            }
        }
    }

    pub(crate) fn toggle_resolver(&mut self, resolver: ResolverId, selected: bool) {
        if selected {
            self.selected.insert(resolver);
        } else {
            self.selected.remove(&resolver);
        }
    }
}

fn parse_custom_if_present(input: &str) -> Result<Option<IpAddr>, String> {
    if input.trim().is_empty() {
        return Ok(None);
    }
    validate_custom_resolver(input).map(Some)
}

#[cfg(test)]
mod tests {
    use super::{DnsAnalyzer, DnsRunState};
    use crate::features::dns::models::{DnsRecordType, QueryState, ResolverId};

    #[test]
    fn start_validates_domain_and_custom_resolver_before_network_work() {
        let mut analyzer = DnsAnalyzer::default();
        assert!(analyzer.start().is_err());
        analyzer.domain = "example.com".to_owned();
        analyzer.selected.insert(ResolverId::Custom);
        assert!(analyzer.start().is_err());
        analyzer.custom_resolver = "10.0.0.53".to_owned();
        analyzer.record_type = DnsRecordType::Txt;
        analyzer.start().unwrap();
        assert_eq!(analyzer.state, DnsRunState::Running);
        assert!(
            analyzer
                .results
                .iter()
                .any(|result| result.resolver == ResolverId::Custom
                    && result.state == QueryState::Running)
        );
        analyzer.stop();
    }

    #[test]
    fn dashboard_status_tracks_dns_lifecycle_and_partial_failures() {
        let mut analyzer = DnsAnalyzer::default();
        analyzer.state = DnsRunState::Running;
        assert_eq!(
            analyzer.feature_status(),
            crate::shared::models::FeatureStatus::Running
        );
        analyzer.state = DnsRunState::Completed;
        analyzer
            .results
            .push(crate::features::dns::models::ResolverResult {
                resolver: ResolverId::Google,
                state: QueryState::Timeout,
                elapsed: None,
                answers: Vec::new(),
            });
        assert_eq!(
            analyzer.feature_status(),
            crate::shared::models::FeatureStatus::Error
        );
    }
}
