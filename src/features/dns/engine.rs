use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use tokio::runtime::{Builder, Runtime};
use tokio::sync::{mpsc, watch};
use tokio::task::{JoinHandle, JoinSet};

use super::models::{DnsQuery, QueryState, ResolverId, ResolverResult};
use super::provider::{DnsProvider, DnsQueryError, HickoryProvider};

const EVENT_CAPACITY: usize = 16;

#[derive(Clone, Debug)]
pub(crate) enum DnsEvent {
    Result(ResolverResult),
    Completed,
    Stopped,
}

struct ActiveQuery {
    cancel: watch::Sender<bool>,
    task: JoinHandle<()>,
}

pub(crate) struct DnsEngine {
    providers: HashMap<ResolverId, Arc<dyn DnsProvider>>,
    runtime: Option<Runtime>,
    active: Option<ActiveQuery>,
    events: mpsc::Sender<DnsEvent>,
    receiver: mpsc::Receiver<DnsEvent>,
}

impl Default for DnsEngine {
    fn default() -> Self {
        Self::with_providers(
            [
                ResolverId::WindowsSystem,
                ResolverId::Google,
                ResolverId::Cloudflare,
                ResolverId::Quad9,
                ResolverId::Custom,
            ]
            .map(|id| Arc::new(HickoryProvider::new(id)) as Arc<dyn DnsProvider>),
        )
    }
}

impl DnsEngine {
    fn with_providers(providers: impl IntoIterator<Item = Arc<dyn DnsProvider>>) -> Self {
        let (events, receiver) = mpsc::channel(EVENT_CAPACITY);
        Self {
            providers: providers
                .into_iter()
                .map(|provider| (provider.resolver_id(), provider))
                .collect(),
            runtime: None,
            active: None,
            events,
            receiver,
        }
    }

    pub(crate) fn start(&mut self, query: DnsQuery) -> Result<(), String> {
        if self.is_active() {
            return Err("A DNS comparison is already running.".to_owned());
        }
        self.active = None;
        if self.runtime.is_none() {
            self.runtime = Some(
                Builder::new_multi_thread()
                    .worker_threads(2)
                    .thread_name("netwatcher-dns")
                    .enable_all()
                    .build()
                    .map_err(|error| format!("Could not start the DNS runtime: {error}"))?,
            );
        }
        let runtime = self
            .runtime
            .as_ref()
            .ok_or_else(|| "DNS runtime is unavailable.".to_owned())?;
        let providers = query
            .resolvers
            .iter()
            .filter_map(|id| {
                self.providers
                    .get(id)
                    .cloned()
                    .map(|provider| (*id, provider))
            })
            .collect();
        let (cancel, receiver) = watch::channel(false);
        let task = runtime.spawn(run_queries(query, providers, self.events.clone(), receiver));
        self.active = Some(ActiveQuery { cancel, task });
        Ok(())
    }

    pub(crate) fn stop(&self) {
        if let Some(active) = &self.active {
            active.cancel.send_replace(true);
        }
    }

    pub(crate) fn is_active(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| !active.task.is_finished())
    }

    pub(crate) fn drain_events(&mut self) -> Vec<DnsEvent> {
        let mut events = Vec::new();
        while let Ok(event) = self.receiver.try_recv() {
            events.push(event);
        }
        events
    }

    pub(crate) fn prune_finished(&mut self) {
        if self
            .active
            .as_ref()
            .is_some_and(|active| active.task.is_finished())
        {
            self.active.take();
        }
        if self.active.is_none() {
            if let Some(runtime) = self.runtime.take() {
                runtime.shutdown_background();
            }
        }
    }
}

impl Drop for DnsEngine {
    fn drop(&mut self) {
        self.stop();
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

async fn run_queries(
    query: DnsQuery,
    providers: Vec<(ResolverId, Arc<dyn DnsProvider>)>,
    events: mpsc::Sender<DnsEvent>,
    mut cancel: watch::Receiver<bool>,
) {
    let mut pending = JoinSet::new();
    for (id, provider) in providers {
        let query = query.clone();
        pending.spawn(async move {
            let started = Instant::now();
            let result = provider.query(&query).await;
            (id, started.elapsed(), result)
        });
    }

    while !pending.is_empty() {
        tokio::select! {
            biased;
            _ = wait_cancelled(&mut cancel) => {
                pending.abort_all();
                while pending.join_next().await.is_some() {}
                for id in query.resolvers {
                    let _ = events.send(DnsEvent::Result(ResolverResult {
                        resolver: id,
                        state: QueryState::Cancelled,
                        elapsed: None,
                        answers: Vec::new(),
                    })).await;
                }
                let _ = events.send(DnsEvent::Stopped).await;
                return;
            }
            joined = pending.join_next() => {
                let Some(Ok((id, elapsed, result))) = joined else { continue };
                let state_and_answers = match result {
                    Ok(response) if response.answers.is_empty() => (QueryState::NoData, Vec::new(), Some(response.elapsed)),
                    Ok(response) => (QueryState::Success, response.answers, Some(response.elapsed)),
                    Err(DnsQueryError::NxDomain) => (QueryState::NxDomain, Vec::new(), Some(elapsed)),
                    Err(DnsQueryError::NoData) => (QueryState::NoData, Vec::new(), Some(elapsed)),
                    Err(DnsQueryError::Timeout) => (QueryState::Timeout, Vec::new(), Some(elapsed)),
                    Err(DnsQueryError::Failed(message)) => (QueryState::Error(message), Vec::new(), Some(elapsed)),
                };
                if events.send(DnsEvent::Result(ResolverResult {
                    resolver: id,
                    state: state_and_answers.0,
                    elapsed: state_and_answers.2,
                    answers: state_and_answers.1,
                })).await.is_err() {
                    pending.abort_all();
                    return;
                }
            }
        }
    }
    let _ = events.send(DnsEvent::Completed).await;
}

async fn wait_cancelled(cancel: &mut watch::Receiver<bool>) {
    loop {
        if *cancel.borrow() || cancel.changed().await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DnsEvent, run_queries};
    use crate::features::dns::models::{
        DnsAnswer, DnsQuery, DnsRecordType, QueryState, ResolverId, ResolverResult,
    };
    use crate::features::dns::provider::{BoxFuture, DnsProvider, DnsQueryError, DnsResponse};
    use hickory_resolver::proto::rr::Name;
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::sync::{mpsc, watch};

    struct FixtureProvider(ResolverId, Result<Vec<DnsAnswer>, DnsQueryError>);
    impl DnsProvider for FixtureProvider {
        fn resolver_id(&self) -> ResolverId {
            self.0
        }
        fn query<'a>(
            &'a self,
            _: &'a DnsQuery,
        ) -> BoxFuture<'a, Result<DnsResponse, DnsQueryError>> {
            let result = self.1.clone();
            Box::pin(async move {
                result.map(|answers| DnsResponse {
                    elapsed: Duration::from_millis(12),
                    answers,
                })
            })
        }
    }

    fn query() -> DnsQuery {
        DnsQuery {
            name: Name::from_ascii("example.com.").unwrap(),
            record_type: DnsRecordType::A,
            custom_resolver: None,
            resolvers: vec![ResolverId::Google, ResolverId::Quad9],
        }
    }

    #[tokio::test]
    async fn results_from_independent_resolvers_keep_separate_states() {
        let providers: Vec<(ResolverId, Arc<dyn DnsProvider>)> = vec![
            (
                ResolverId::Google,
                Arc::new(FixtureProvider(
                    ResolverId::Google,
                    Ok(vec![DnsAnswer {
                        owner: "example.com.".to_owned(),
                        ttl_seconds: 10,
                        value: "192.0.2.2".to_owned(),
                    }]),
                )),
            ),
            (
                ResolverId::Quad9,
                Arc::new(FixtureProvider(
                    ResolverId::Quad9,
                    Err(DnsQueryError::NxDomain),
                )),
            ),
        ];
        let (events, mut receiver) = mpsc::channel(8);
        let (_cancel_sender, cancel) = watch::channel(false);
        run_queries(query(), providers, events, cancel).await;
        let mut results: Vec<ResolverResult> = Vec::new();
        let mut completed = false;
        while let Ok(event) = receiver.try_recv() {
            match event {
                DnsEvent::Result(result) => results.push(result),
                DnsEvent::Completed => completed = true,
                _ => {}
            }
        }
        assert!(completed);
        assert_eq!(results.len(), 2);
        assert!(
            results
                .iter()
                .any(|result| result.resolver == ResolverId::Google
                    && result.state == QueryState::Success
                    && result.answers[0].value == "192.0.2.2")
        );
        assert!(
            results
                .iter()
                .any(|result| result.resolver == ResolverId::Quad9
                    && result.state == QueryState::NxDomain)
        );
    }

    #[tokio::test]
    async fn cancellation_stops_pending_queries_and_emits_a_terminal_state() {
        struct WaitingProvider;
        impl DnsProvider for WaitingProvider {
            fn resolver_id(&self) -> ResolverId {
                ResolverId::Google
            }
            fn query<'a>(
                &'a self,
                _: &'a DnsQuery,
            ) -> BoxFuture<'a, Result<DnsResponse, DnsQueryError>> {
                Box::pin(async {
                    tokio::time::sleep(Duration::from_secs(30)).await;
                    Err(DnsQueryError::Timeout)
                })
            }
        }
        let (events, mut receiver) = mpsc::channel(8);
        let (cancel_sender, cancel) = watch::channel(false);
        let mut selected_query = query();
        selected_query.resolvers = vec![ResolverId::Google];
        let task = tokio::spawn(run_queries(
            selected_query,
            vec![(ResolverId::Google, Arc::new(WaitingProvider))],
            events,
            cancel,
        ));
        cancel_sender.send_replace(true);
        task.await.unwrap();
        assert!(matches!(
            receiver.recv().await,
            Some(DnsEvent::Result(ResolverResult {
                state: QueryState::Cancelled,
                ..
            }))
        ));
        assert!(matches!(receiver.recv().await, Some(DnsEvent::Stopped)));
    }
}
