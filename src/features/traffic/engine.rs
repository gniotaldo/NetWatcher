use std::time::SystemTime;

use tokio::runtime::{Builder, Runtime};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::platform::windows::traffic as windows_traffic;

use super::models::TrafficSnapshot;

const EVENT_CAPACITY: usize = 2;

#[derive(Clone, Debug)]
pub(crate) enum TrafficEvent {
    Snapshot(TrafficSnapshot),
    Failed(String),
    Stopped,
}

struct ActiveRefresh {
    cancel: watch::Sender<bool>,
    task: JoinHandle<()>,
}

pub(crate) struct TrafficEngine {
    runtime: Option<Runtime>,
    active: Option<ActiveRefresh>,
    events: mpsc::Sender<TrafficEvent>,
    receiver: mpsc::Receiver<TrafficEvent>,
}

impl Default for TrafficEngine {
    fn default() -> Self {
        let (events, receiver) = mpsc::channel(EVENT_CAPACITY);
        Self {
            runtime: None,
            active: None,
            events,
            receiver,
        }
    }
}

impl TrafficEngine {
    pub(crate) fn refresh(&mut self) -> Result<(), String> {
        if self.is_active() {
            return Err("A traffic refresh is already running.".to_owned());
        }
        self.active = None;
        if self.runtime.is_none() {
            self.runtime = Some(
                Builder::new_multi_thread()
                    .worker_threads(2)
                    .thread_name("netwatcher-traffic")
                    .enable_all()
                    .build()
                    .map_err(|error| format!("Could not start the traffic runtime: {error}"))?,
            );
        }
        let runtime = self
            .runtime
            .as_ref()
            .ok_or_else(|| "Traffic runtime is unavailable.".to_owned())?;
        let (cancel, receiver) = watch::channel(false);
        let task = runtime.spawn(run_refresh(self.events.clone(), receiver));
        self.active = Some(ActiveRefresh { cancel, task });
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

    pub(crate) fn drain_events(&mut self) -> Vec<TrafficEvent> {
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

impl Drop for TrafficEngine {
    fn drop(&mut self) {
        self.stop();
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

async fn run_refresh(events: mpsc::Sender<TrafficEvent>, mut cancel: watch::Receiver<bool>) {
    let capture = async {
        tokio::task::spawn_blocking(|| {
            let mut snapshot = windows_traffic::enumerate()?;
            let names = windows_traffic::process_names(&snapshot.entries);
            snapshot.attach_process_names(names);
            Ok::<_, String>(snapshot)
        })
        .await
        .map_err(|error| format!("Traffic refresh worker failed: {error}"))?
    };
    run_refresh_with(events, &mut cancel, capture).await;
}

async fn run_refresh_with<F>(
    events: mpsc::Sender<TrafficEvent>,
    cancel: &mut watch::Receiver<bool>,
    capture: F,
) where
    F: std::future::Future<Output = Result<TrafficSnapshot, String>> + Send,
{
    tokio::select! {
        biased;
        _ = wait_cancelled(cancel) => {
            let _ = events.send(TrafficEvent::Stopped).await;
        }
        result = capture => {
            match result {
                Ok(mut snapshot) => {
                    snapshot.captured_at.get_or_insert_with(SystemTime::now);
                    let _ = events.send(TrafficEvent::Snapshot(snapshot)).await;
                }
                Err(error) => { let _ = events.send(TrafficEvent::Failed(error)).await; }
            }
        }
    }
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
    use super::{TrafficEvent, run_refresh_with};
    use tokio::sync::{mpsc, watch};

    #[tokio::test]
    async fn cancellation_emits_a_stopped_state_without_waiting_for_a_worker() {
        let (cancel_sender, cancel) = watch::channel(false);
        let (events, mut receiver) = mpsc::channel(2);
        let task = tokio::spawn(async move {
            let mut cancel = cancel;
            run_refresh_with(events, &mut cancel, std::future::pending()).await;
        });
        cancel_sender.send_replace(true);
        task.await.unwrap();
        assert!(matches!(receiver.recv().await, Some(TrafficEvent::Stopped)));
    }
}
