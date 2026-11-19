use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use tokio::runtime::{Builder, Runtime};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use super::models::{SpeedStatus, TransferDirection};
use super::provider::MlabProvider;

const EVENT_CAPACITY: usize = 64;

pub(crate) type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Clone, Debug)]
pub(crate) struct ProviderEndpoints {
    pub(crate) download_url: String,
    pub(crate) upload_url: String,
    pub(crate) server_host: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum TransferError {
    NoCapacity,
    Cancelled,
    Failed(String),
}

pub(crate) trait SpeedProvider: Send + Sync {
    fn discover(&self) -> BoxFuture<'_, Result<ProviderEndpoints, TransferError>>;

    fn transfer<'a>(
        &'a self,
        direction: TransferDirection,
        endpoints: ProviderEndpoints,
        events: mpsc::Sender<SpeedEvent>,
        cancel: watch::Receiver<bool>,
    ) -> BoxFuture<'a, Result<(), TransferError>>;
}

#[derive(Clone, Debug)]
pub(crate) enum SpeedEvent {
    Status(SpeedStatus),
    ServerSelected { host: String },
    Connected { host: String },
    Progress { elapsed: Duration, total_bytes: u64 },
    BaselineLatency(Option<Duration>),
    LoadedLatency(Option<Duration>),
}

struct ActiveTest {
    cancel: watch::Sender<bool>,
    task: JoinHandle<()>,
}

pub(crate) struct SpeedEngine {
    provider: Arc<dyn SpeedProvider>,
    runtime: Option<Runtime>,
    active: Option<ActiveTest>,
    events: mpsc::Sender<SpeedEvent>,
    receiver: mpsc::Receiver<SpeedEvent>,
}

impl Default for SpeedEngine {
    fn default() -> Self {
        Self::new(Arc::new(MlabProvider::default()))
    }
}

impl SpeedEngine {
    fn new(provider: Arc<dyn SpeedProvider>) -> Self {
        let (events, receiver) = mpsc::channel(EVENT_CAPACITY);
        Self {
            provider,
            runtime: None,
            active: None,
            events,
            receiver,
        }
    }

    pub(crate) fn start(&mut self, direction: TransferDirection) -> Result<(), String> {
        if self
            .active
            .as_ref()
            .is_some_and(|active| !active.task.is_finished())
        {
            return Err("A Speed Test session is already running.".to_owned());
        }
        self.active = None;
        if self.runtime.is_none() {
            self.runtime = Some(
                Builder::new_multi_thread()
                    .worker_threads(2)
                    .thread_name("netwatcher-speedtest")
                    .enable_all()
                    .build()
                    .map_err(|error| format!("Could not start the Speed Test runtime: {error}"))?,
            );
        }
        let Some(runtime) = self.runtime.as_ref() else {
            return Err("Speed Test runtime is unavailable.".to_owned());
        };
        let (cancel, receiver) = watch::channel(false);
        let task = runtime.spawn(run_session(
            Arc::clone(&self.provider),
            direction,
            self.events.clone(),
            receiver,
        ));
        self.active = Some(ActiveTest { cancel, task });
        Ok(())
    }

    pub(crate) fn stop(&self) {
        if let Some(active) = &self.active {
            active.cancel.send_replace(true);
        }
    }

    pub(crate) fn drain_events(&mut self) -> Vec<SpeedEvent> {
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

impl Drop for SpeedEngine {
    fn drop(&mut self) {
        self.stop();
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

async fn run_session(
    provider: Arc<dyn SpeedProvider>,
    direction: TransferDirection,
    events: mpsc::Sender<SpeedEvent>,
    mut cancel: watch::Receiver<bool>,
) {
    let _ = events
        .send(SpeedEvent::Status(SpeedStatus::Discovering))
        .await;
    let endpoints = tokio::select! {
        biased;
        _ = wait_cancelled(&mut cancel) => Err(TransferError::Cancelled),
        result = provider.discover() => result,
    };
    let endpoints = match endpoints {
        Ok(endpoints) => endpoints,
        Err(error) => {
            emit_terminal_status(&events, error).await;
            return;
        }
    };
    if events
        .send(SpeedEvent::ServerSelected {
            host: endpoints.server_host.clone(),
        })
        .await
        .is_err()
    {
        return;
    }
    if events
        .send(SpeedEvent::Status(SpeedStatus::MeasuringBaseline))
        .await
        .is_err()
    {
        return;
    }
    let result = provider
        .transfer(direction, endpoints, events.clone(), cancel)
        .await;
    match result {
        Ok(()) => {
            let _ = events
                .send(SpeedEvent::Status(SpeedStatus::Completed))
                .await;
        }
        Err(error) => emit_terminal_status(&events, error).await,
    }
}

async fn emit_terminal_status(events: &mpsc::Sender<SpeedEvent>, error: TransferError) {
    let status = match error {
        TransferError::Cancelled => SpeedStatus::Stopped,
        TransferError::NoCapacity => SpeedStatus::NoCapacity,
        TransferError::Failed(message) => SpeedStatus::Error(message),
    };
    let _ = events.send(SpeedEvent::Status(status)).await;
}

async fn wait_cancelled(cancel: &mut watch::Receiver<bool>) {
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
        BoxFuture, ProviderEndpoints, SpeedEvent, SpeedProvider, TransferError, run_session,
    };
    use crate::features::speedtest::models::{SpeedStatus, TransferDirection};
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::sync::{mpsc, watch};

    struct MockProvider;

    impl SpeedProvider for MockProvider {
        fn discover(&self) -> BoxFuture<'_, Result<ProviderEndpoints, TransferError>> {
            Box::pin(async {
                Ok(ProviderEndpoints {
                    download_url: "wss://test/ndt/v7/download".to_owned(),
                    upload_url: "wss://test/ndt/v7/upload".to_owned(),
                    server_host: "test".to_owned(),
                })
            })
        }

        fn transfer<'a>(
            &'a self,
            _direction: TransferDirection,
            _endpoints: ProviderEndpoints,
            _events: mpsc::Sender<SpeedEvent>,
            mut cancel: watch::Receiver<bool>,
        ) -> BoxFuture<'a, Result<(), TransferError>> {
            Box::pin(async move {
                loop {
                    if *cancel.borrow() {
                        return Err(TransferError::Cancelled);
                    }
                    if cancel.changed().await.is_err() {
                        return Err(TransferError::Cancelled);
                    }
                }
            })
        }
    }

    #[tokio::test]
    async fn controlled_provider_session_is_cancellable_without_public_network() {
        let (events, mut receiver) = mpsc::channel(8);
        let (cancel, cancel_receiver) = watch::channel(false);
        let task = tokio::spawn(run_session(
            Arc::new(MockProvider),
            TransferDirection::Download,
            events,
            cancel_receiver,
        ));
        assert!(matches!(
            receiver.recv().await,
            Some(SpeedEvent::Status(SpeedStatus::Discovering))
        ));
        assert!(matches!(
            receiver.recv().await,
            Some(SpeedEvent::ServerSelected { .. })
        ));
        assert!(matches!(
            receiver.recv().await,
            Some(SpeedEvent::Status(SpeedStatus::MeasuringBaseline))
        ));
        cancel.send_replace(true);
        task.await.unwrap();
        assert!(matches!(
            receiver.recv().await,
            Some(SpeedEvent::Status(SpeedStatus::Stopped))
        ));
    }

    #[tokio::test]
    async fn no_capacity_is_an_explicit_terminal_state() {
        struct EmptyProvider;
        impl SpeedProvider for EmptyProvider {
            fn discover(&self) -> BoxFuture<'_, Result<ProviderEndpoints, TransferError>> {
                Box::pin(async { Err(TransferError::NoCapacity) })
            }
            fn transfer<'a>(
                &'a self,
                _: TransferDirection,
                _: ProviderEndpoints,
                _: mpsc::Sender<SpeedEvent>,
                _: watch::Receiver<bool>,
            ) -> BoxFuture<'a, Result<(), TransferError>> {
                Box::pin(async {
                    Err(TransferError::Failed("unexpected mock transfer".to_owned()))
                })
            }
        }
        let (events, mut receiver) = mpsc::channel(4);
        let (_cancel_sender, cancel) = watch::channel(false);
        run_session(
            Arc::new(EmptyProvider),
            TransferDirection::Upload,
            events,
            cancel,
        )
        .await;
        assert!(matches!(
            receiver.recv().await,
            Some(SpeedEvent::Status(SpeedStatus::Discovering))
        ));
        assert!(matches!(
            receiver.recv().await,
            Some(SpeedEvent::Status(SpeedStatus::NoCapacity))
        ));
    }

    #[tokio::test]
    async fn short_transfer_completes_and_provider_errors_are_visible() {
        struct OutcomeProvider(bool);
        impl SpeedProvider for OutcomeProvider {
            fn discover(&self) -> BoxFuture<'_, Result<ProviderEndpoints, TransferError>> {
                Box::pin(async {
                    Ok(ProviderEndpoints {
                        download_url: "wss://test/ndt/v7/download".to_owned(),
                        upload_url: "wss://test/ndt/v7/upload".to_owned(),
                        server_host: "test".to_owned(),
                    })
                })
            }

            fn transfer<'a>(
                &'a self,
                _: TransferDirection,
                _: ProviderEndpoints,
                events: mpsc::Sender<SpeedEvent>,
                _: watch::Receiver<bool>,
            ) -> BoxFuture<'a, Result<(), TransferError>> {
                Box::pin(async move {
                    let _ = events
                        .send(SpeedEvent::Progress {
                            elapsed: Duration::from_millis(150),
                            total_bytes: 128,
                        })
                        .await;
                    if self.0 {
                        Ok(())
                    } else {
                        Err(TransferError::Failed("mock disconnect".to_owned()))
                    }
                })
            }
        }

        for (success, expected) in [
            (true, SpeedStatus::Completed),
            (false, SpeedStatus::Error("mock disconnect".to_owned())),
        ] {
            let (events, mut receiver) = mpsc::channel(8);
            let (_cancel_sender, cancel) = watch::channel(false);
            run_session(
                Arc::new(OutcomeProvider(success)),
                TransferDirection::Download,
                events,
                cancel,
            )
            .await;
            let mut saw_progress = false;
            let mut terminal = None;
            while let Ok(event) = receiver.try_recv() {
                match event {
                    SpeedEvent::Progress { total_bytes, .. } => saw_progress = total_bytes == 128,
                    SpeedEvent::Status(status)
                        if matches!(status, SpeedStatus::Completed | SpeedStatus::Error(_)) =>
                    {
                        terminal = Some(status);
                    }
                    _ => {}
                }
            }
            assert!(saw_progress);
            assert_eq!(terminal, Some(expected));
        }
    }
}
