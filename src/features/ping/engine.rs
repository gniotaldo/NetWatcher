use ping_async::IcmpEchoStatus;
use std::collections::HashMap;
use std::future::Future;
use std::net::{IpAddr, ToSocketAddrs};
use std::pin::Pin;
use std::sync::Arc;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{self, MissedTickBehavior};

use crate::platform::windows::{icmp::IcmpSession, route::default_gateway_v4};
use crate::shared::events::EventEnvelope;

use super::models::{
    PROBE_INTERVAL, PROBE_TIMEOUT, PingTarget, ProbeOutcome, TargetId, TargetKind,
};

const EVENT_CHANNEL_CAPACITY: usize = 256;

type ResolveFuture = Pin<Box<dyn Future<Output = Result<IpAddr, String>> + Send>>;
type ProbeFuture<'a> = Pin<Box<dyn Future<Output = Result<ProbeOutcome, String>> + Send + 'a>>;

trait ProbeRequestor: Send {
    fn probe(&mut self) -> ProbeFuture<'_>;
}

trait PingBackend: Send + Sync {
    fn resolve(&self, target: TargetKind) -> ResolveFuture;
    fn open(&self, address: IpAddr) -> Result<Box<dyn ProbeRequestor>, String>;
}

#[derive(Clone, Debug)]
pub(crate) enum PingEvent {
    TargetResolved {
        target_id: TargetId,
        address: IpAddr,
    },
    ProbeCompleted {
        target_id: TargetId,
        outcome: ProbeOutcome,
    },
    TargetFailed {
        target_id: TargetId,
        message: String,
    },
}

struct WindowsPingBackend;

impl PingBackend for WindowsPingBackend {
    fn resolve(&self, target: TargetKind) -> ResolveFuture {
        match target {
            TargetKind::IpAddress(address) => Box::pin(async move { Ok(address) }),
            target => Box::pin(async move {
                tokio::task::spawn_blocking(move || resolve_blocking(target))
                    .await
                    .map_err(|error| format!("Target resolution worker failed: {error}"))?
            }),
        }
    }

    fn open(&self, address: IpAddr) -> Result<Box<dyn ProbeRequestor>, String> {
        let session = IcmpSession::open(address, PROBE_TIMEOUT)
            .map_err(|error| format!("Could not initialize ICMP for {address}: {error}"))?;
        Ok(Box::new(WindowsProbeRequestor(session)))
    }
}

fn resolve_blocking(target: TargetKind) -> Result<IpAddr, String> {
    match target {
        TargetKind::DefaultGateway => default_gateway_v4()
            .map(IpAddr::V4)
            .map_err(|message| format!("Local router unavailable: {message}")),
        TargetKind::IpAddress(address) => Ok(address),
        TargetKind::Hostname(hostname) => {
            let mut addresses = (hostname.as_str(), 0)
                .to_socket_addrs()
                .map_err(|error| format!("Could not resolve {hostname}: {error}"))?;
            addresses
                .next()
                .map(|address| address.ip())
                .ok_or_else(|| format!("The system resolver returned no addresses for {hostname}."))
        }
    }
}

struct WindowsProbeRequestor(IcmpSession);

impl ProbeRequestor for WindowsProbeRequestor {
    fn probe(&mut self) -> ProbeFuture<'_> {
        Box::pin(async move {
            let reply = self
                .0
                .send()
                .await
                .map_err(|error| format!("ICMP request failed: {error}"))?;
            Ok(match reply.status() {
                IcmpEchoStatus::Success => ProbeOutcome::Success(reply.round_trip_time()),
                IcmpEchoStatus::TimedOut => ProbeOutcome::Timeout,
                IcmpEchoStatus::Unreachable => ProbeOutcome::Unreachable,
                IcmpEchoStatus::Unknown => {
                    ProbeOutcome::Error("The ICMP API returned an unknown status.".to_owned())
                }
            })
        })
    }
}

struct WorkerHandle {
    cancel: watch::Sender<bool>,
    task: JoinHandle<()>,
}

pub(crate) struct PingEngine {
    backend: Arc<dyn PingBackend>,
    runtime: Option<Runtime>,
    workers: HashMap<TargetId, WorkerHandle>,
    event_sender: mpsc::Sender<EventEnvelope<PingEvent>>,
    event_receiver: mpsc::Receiver<EventEnvelope<PingEvent>>,
}

impl Default for PingEngine {
    fn default() -> Self {
        Self::new(Arc::new(WindowsPingBackend))
    }
}

impl PingEngine {
    fn new(backend: Arc<dyn PingBackend>) -> Self {
        let (event_sender, event_receiver) = mpsc::channel(EVENT_CHANNEL_CAPACITY);
        Self {
            backend,
            runtime: None,
            workers: HashMap::new(),
            event_sender,
            event_receiver,
        }
    }

    pub(crate) fn start_target(&mut self, target: PingTarget) -> Result<(), String> {
        if self
            .workers
            .get(&target.id)
            .is_some_and(|worker| !worker.task.is_finished())
        {
            return Err("This target is already being monitored.".to_owned());
        }
        self.workers.remove(&target.id);

        if self.runtime.is_none() {
            self.runtime = Some(
                Builder::new_multi_thread()
                    .worker_threads(2)
                    .thread_name("netwatcher-ping")
                    .enable_time()
                    .build()
                    .map_err(|error| format!("Could not start Ping Monitor runtime: {error}"))?,
            );
        }

        let Some(runtime) = self.runtime.as_ref() else {
            return Err("Ping Monitor runtime is unavailable.".to_owned());
        };
        let (cancel_sender, cancel_receiver) = watch::channel(false);
        let task = runtime.spawn(run_target_worker(
            target.clone(),
            Arc::clone(&self.backend),
            self.event_sender.clone(),
            cancel_receiver,
        ));
        self.workers.insert(
            target.id,
            WorkerHandle {
                cancel: cancel_sender,
                task,
            },
        );
        Ok(())
    }

    pub(crate) fn cancel_target(&self, target_id: TargetId) {
        if let Some(worker) = self.workers.get(&target_id) {
            worker.cancel.send_replace(true);
        }
    }

    pub(crate) fn cancel_all(&self) {
        for worker in self.workers.values() {
            worker.cancel.send_replace(true);
        }
    }

    pub(crate) fn active_worker_count(&self) -> usize {
        self.workers
            .values()
            .filter(|worker| !worker.task.is_finished())
            .count()
    }

    pub(crate) fn drain_events(&mut self) -> Vec<EventEnvelope<PingEvent>> {
        let mut events = Vec::new();
        while let Ok(event) = self.event_receiver.try_recv() {
            events.push(event);
        }
        events
    }

    pub(crate) fn prune_finished_workers(&mut self) -> Vec<TargetId> {
        let finished: Vec<_> = self
            .workers
            .iter()
            .filter_map(|(target_id, worker)| worker.task.is_finished().then_some(*target_id))
            .collect();
        for target_id in &finished {
            self.workers.remove(target_id);
        }
        if self.workers.is_empty() {
            if let Some(runtime) = self.runtime.take() {
                runtime.shutdown_background();
            }
        }
        finished
    }
}

impl Drop for PingEngine {
    fn drop(&mut self) {
        self.cancel_all();
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

async fn run_target_worker(
    target: PingTarget,
    backend: Arc<dyn PingBackend>,
    event_sender: mpsc::Sender<EventEnvelope<PingEvent>>,
    mut cancel: watch::Receiver<bool>,
) {
    let address = tokio::select! {
        biased;
        _ = wait_for_cancellation(&mut cancel) => return,
        result = backend.resolve(target.kind.clone()) => result,
    };
    let address = match address {
        Ok(address) => address,
        Err(message) => {
            let _ = send_event(
                &event_sender,
                &mut cancel,
                PingEvent::TargetFailed {
                    target_id: target.id,
                    message,
                },
            )
            .await;
            return;
        }
    };

    if !send_event(
        &event_sender,
        &mut cancel,
        PingEvent::TargetResolved {
            target_id: target.id,
            address,
        },
    )
    .await
    {
        return;
    }

    let mut requestor = match backend.open(address) {
        Ok(requestor) => requestor,
        Err(message) => {
            let _ = send_event(
                &event_sender,
                &mut cancel,
                PingEvent::TargetFailed {
                    target_id: target.id,
                    message,
                },
            )
            .await;
            return;
        }
    };

    let mut interval = time::interval(PROBE_INTERVAL);
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            biased;
            _ = wait_for_cancellation(&mut cancel) => return,
            _ = interval.tick() => {}
        }

        // Let an in-flight native request finish within its one-second timeout. Dropping the
        // request future could leave its operating-system callback pending during shutdown.
        let outcome = match requestor.probe().await {
            Ok(outcome) => outcome,
            Err(message) => ProbeOutcome::Error(message),
        };
        if *cancel.borrow() {
            return;
        }

        let is_error = matches!(outcome, ProbeOutcome::Error(_));
        if !send_event(
            &event_sender,
            &mut cancel,
            PingEvent::ProbeCompleted {
                target_id: target.id,
                outcome,
            },
        )
        .await
        {
            return;
        }
        if is_error {
            return;
        }
    }
}

async fn send_event(
    sender: &mpsc::Sender<EventEnvelope<PingEvent>>,
    cancel: &mut watch::Receiver<bool>,
    event: PingEvent,
) -> bool {
    if *cancel.borrow() {
        return false;
    }
    let envelope = EventEnvelope::now(event);
    tokio::select! {
        biased;
        _ = wait_for_cancellation(cancel) => false,
        result = sender.send(envelope) => result.is_ok(),
    }
}

async fn wait_for_cancellation(cancel: &mut watch::Receiver<bool>) {
    loop {
        if *cancel.borrow() {
            return;
        }
        if cancel.changed().await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        PingBackend, PingEvent, ProbeFuture, ProbeRequestor, ResolveFuture, run_target_worker,
    };
    use crate::features::ping::models::{
        PROBE_TIMEOUT, PingTarget, ProbeOutcome, TargetId, TargetKind,
    };
    use crate::shared::events::EventEnvelope;
    use std::collections::VecDeque;
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::{Arc, Mutex};
    use tokio::sync::{mpsc, watch};
    use tokio::task::JoinHandle;

    struct MockBackend {
        failures: Vec<IpAddr>,
    }

    impl PingBackend for MockBackend {
        fn resolve(&self, target: TargetKind) -> ResolveFuture {
            Box::pin(async move {
                match target {
                    TargetKind::IpAddress(address) => Ok(address),
                    TargetKind::Hostname(_) => Ok(IpAddr::V4(Ipv4Addr::LOCALHOST)),
                    TargetKind::DefaultGateway => Ok(IpAddr::V4(Ipv4Addr::LOCALHOST)),
                }
            })
        }

        fn open(&self, address: IpAddr) -> Result<Box<dyn ProbeRequestor>, String> {
            if self.failures.contains(&address) {
                Err("controlled adapter failure".to_owned())
            } else {
                Ok(Box::new(MockRequestor {
                    outcomes: Arc::new(Mutex::new(VecDeque::from([ProbeOutcome::Success(
                        PROBE_TIMEOUT / 10,
                    )]))),
                }))
            }
        }
    }

    struct MockRequestor {
        outcomes: Arc<Mutex<VecDeque<ProbeOutcome>>>,
    }

    impl ProbeRequestor for MockRequestor {
        fn probe(&mut self) -> ProbeFuture<'_> {
            let outcome = self
                .outcomes
                .lock()
                .expect("mock outcomes mutex is not poisoned")
                .pop_front()
                .unwrap_or(ProbeOutcome::Success(PROBE_TIMEOUT / 10));
            Box::pin(async move { Ok(outcome) })
        }
    }

    fn target(id: u64, address: [u8; 4]) -> PingTarget {
        PingTarget {
            id: TargetId(id),
            label: Ipv4Addr::from(address).to_string(),
            kind: TargetKind::IpAddress(IpAddr::V4(Ipv4Addr::from(address))),
        }
    }

    async fn receive_until(
        receiver: &mut mpsc::Receiver<EventEnvelope<PingEvent>>,
        mut predicate: impl FnMut(&PingEvent) -> bool,
    ) -> PingEvent {
        loop {
            let Some(envelope) = receiver.recv().await else {
                panic!("event stream closed before the expected event arrived");
            };
            if predicate(&envelope.payload) {
                return envelope.payload;
            }
        }
    }

    #[tokio::test]
    async fn one_target_failure_does_not_stop_another_target() {
        let failing_address = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1));
        let backend = Arc::new(MockBackend {
            failures: vec![failing_address],
        });
        let (event_sender, mut event_receiver) = mpsc::channel(8);
        let (failed_cancel, failed_receiver) = watch::channel(false);
        let (working_cancel, working_receiver) = watch::channel(false);
        let mut tasks: Vec<JoinHandle<()>> = vec![
            tokio::spawn(run_target_worker(
                target(1, [192, 0, 2, 1]),
                backend.clone(),
                event_sender.clone(),
                failed_receiver,
            )),
            tokio::spawn(run_target_worker(
                target(2, [192, 0, 2, 2]),
                backend,
                event_sender,
                working_receiver,
            )),
        ];

        let failed = receive_until(&mut event_receiver, |event| {
            matches!(event, PingEvent::TargetFailed { target_id, .. } if *target_id == TargetId(1))
        })
        .await;
        assert!(matches!(failed, PingEvent::TargetFailed { .. }));

        let successful = receive_until(&mut event_receiver, |event| {
            matches!(event, PingEvent::ProbeCompleted { target_id, .. } if *target_id == TargetId(2))
        })
        .await;
        assert!(matches!(successful, PingEvent::ProbeCompleted { .. }));

        failed_cancel.send_replace(true);
        assert!(tasks.remove(0).await.is_ok());
        assert!(!tasks[0].is_finished());
        working_cancel.send_replace(true);
        assert!(tasks.remove(0).await.is_ok());
    }

    #[tokio::test]
    async fn cancelling_one_worker_keeps_other_worker_running() {
        let backend = Arc::new(MockBackend { failures: vec![] });
        let (event_sender, mut event_receiver) = mpsc::channel(8);
        let (first_cancel, first_receiver) = watch::channel(false);
        let (second_cancel, second_receiver) = watch::channel(false);
        let first = tokio::spawn(run_target_worker(
            target(1, [192, 0, 2, 1]),
            backend.clone(),
            event_sender.clone(),
            first_receiver,
        ));
        let second = tokio::spawn(run_target_worker(
            target(2, [192, 0, 2, 2]),
            backend,
            event_sender,
            second_receiver,
        ));

        for id in [TargetId(1), TargetId(2)] {
            receive_until(&mut event_receiver, |event| {
                matches!(event, PingEvent::ProbeCompleted { target_id, .. } if *target_id == id)
            })
            .await;
        }

        first_cancel.send_replace(true);
        assert!(first.await.is_ok());
        assert!(!second.is_finished());
        second_cancel.send_replace(true);
        assert!(second.await.is_ok());
    }
}
