use std::net::IpAddr;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::sync::{mpsc, watch};
use tokio::time::{self, Instant, MissedTickBehavior};
use tokio_tungstenite::tungstenite::{
    Message,
    http::{Request, StatusCode},
};

use crate::platform::windows::icmp::IcmpSession;

use super::calculations::latency_average;
use super::engine::{BoxFuture, ProviderEndpoints, SpeedEvent, SpeedProvider, TransferError};
use super::models::{ICMP_TIMEOUT, MAX_SESSION_DURATION, TransferDirection};

const LOCATE_URL: &str = "https://locate.measurementlab.net/v2/nearest/ndt/ndt7";
const WEBSOCKET_PROTOCOL: &str = "net.measurementlab.ndt.v7";
const USER_AGENT: &str = concat!(
    "NetWatcher/",
    env!("CARGO_PKG_VERSION"),
    " ndt7-client-rust"
);
const UPLOAD_MESSAGE_BYTES: usize = 1 << 20;
const UPLOAD_CADENCE: Duration = Duration::from_millis(1);
const UI_UPDATE_CADENCE: Duration = Duration::from_millis(200);
const MAX_REDIRECTS: usize = 3;

#[derive(Default)]
pub(crate) struct MlabProvider {
    client: reqwest::Client,
}

#[derive(Deserialize)]
struct LocateResponse {
    #[serde(default)]
    results: Vec<LocateResult>,
}

#[derive(Deserialize)]
struct LocateResult {
    #[serde(default)]
    urls: std::collections::HashMap<String, String>,
}

impl SpeedProvider for MlabProvider {
    fn discover(&self) -> BoxFuture<'_, Result<ProviderEndpoints, TransferError>> {
        Box::pin(async move {
            let response = self
                .client
                .get(LOCATE_URL)
                .header(reqwest::header::USER_AGENT, USER_AGENT)
                .timeout(Duration::from_secs(10))
                .send()
                .await
                .map_err(|error| TransferError::Failed(format!("M-Lab Locate failed: {error}")))?;

            if response.status() == StatusCode::NO_CONTENT {
                return Err(TransferError::NoCapacity);
            }
            if !response.status().is_success() {
                return Err(TransferError::Failed(format!(
                    "M-Lab Locate returned HTTP {}.",
                    response.status()
                )));
            }

            let locate: LocateResponse = response.json().await.map_err(|error| {
                TransferError::Failed(format!("Could not read the M-Lab server list: {error}"))
            })?;
            select_endpoints(locate)
        })
    }

    fn transfer<'a>(
        &'a self,
        direction: TransferDirection,
        endpoints: ProviderEndpoints,
        events: mpsc::Sender<SpeedEvent>,
        cancel: watch::Receiver<bool>,
    ) -> BoxFuture<'a, Result<(), TransferError>> {
        Box::pin(run_transfer(direction, endpoints, events, cancel))
    }
}

fn select_endpoints(locate: LocateResponse) -> Result<ProviderEndpoints, TransferError> {
    let first = locate
        .results
        .into_iter()
        .next()
        .ok_or(TransferError::NoCapacity)?;
    let download_url = first
        .urls
        .values()
        .find(|url| is_ndt_url(url, "/ndt/v7/download"))
        .cloned()
        .ok_or_else(|| {
            TransferError::Failed("Locate returned no secure NDT7 download URL.".to_owned())
        })?;
    let upload_url = first
        .urls
        .values()
        .find(|url| is_ndt_url(url, "/ndt/v7/upload"))
        .cloned()
        .ok_or_else(|| {
            TransferError::Failed("Locate returned no secure NDT7 upload URL.".to_owned())
        })?;
    let host = reqwest::Url::parse(&download_url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .ok_or_else(|| TransferError::Failed("Locate returned an invalid test URL.".to_owned()))?;
    let download_url = add_client_metadata(&download_url)?;
    let upload_url = add_client_metadata(&upload_url)?;

    Ok(ProviderEndpoints {
        download_url,
        upload_url,
        server_host: host,
    })
}

fn add_client_metadata(value: &str) -> Result<String, TransferError> {
    let mut url = reqwest::Url::parse(value)
        .map_err(|_| TransferError::Failed("Locate returned an invalid test URL.".to_owned()))?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("client_name", "NetWatcher");
        query.append_pair("client_version", env!("CARGO_PKG_VERSION"));
        query.append_pair("client_os", std::env::consts::OS);
        query.append_pair("client_arch", std::env::consts::ARCH);
        query.append_pair("client_library_name", "NetWatcher");
        query.append_pair("client_library_version", env!("CARGO_PKG_VERSION"));
    }
    Ok(url.into())
}

fn is_ndt_url(value: &str, expected_path: &str) -> bool {
    reqwest::Url::parse(value).is_ok_and(|url| url.scheme() == "wss" && url.path() == expected_path)
}

async fn run_transfer(
    direction: TransferDirection,
    endpoints: ProviderEndpoints,
    events: mpsc::Sender<SpeedEvent>,
    mut cancel: watch::Receiver<bool>,
) -> Result<(), TransferError> {
    let url = match direction {
        TransferDirection::Download => &endpoints.download_url,
        TransferDirection::Upload => &endpoints.upload_url,
    };
    let address = tokio::select! {
        biased;
        _ = wait_cancelled(&mut cancel) => return Err(TransferError::Cancelled),
        address = resolve_server(&endpoints.server_host) => address,
    };
    let icmp = address.and_then(|address| IcmpSession::open(address, ICMP_TIMEOUT).ok());
    let baseline = measure_baseline(icmp.as_ref(), &mut cancel).await?;
    send_event(&events, SpeedEvent::BaselineLatency(baseline)).await?;
    send_event(
        &events,
        SpeedEvent::Status(super::models::SpeedStatus::Connecting),
    )
    .await?;

    let websocket = connect_websocket(url, &mut cancel).await?;

    send_event(
        &events,
        SpeedEvent::Connected {
            host: endpoints.server_host.clone(),
        },
    )
    .await?;
    send_event(
        &events,
        SpeedEvent::Status(super::models::SpeedStatus::Running),
    )
    .await?;
    let mut loaded_cancel = None;
    let loaded_task = if let Some(session) = icmp {
        let (sender, receiver) = watch::channel(false);
        loaded_cancel = Some(sender);
        Some(tokio::spawn(measure_loaded_latency(
            session,
            events.clone(),
            receiver,
        )))
    } else {
        send_event(&events, SpeedEvent::LoadedLatency(None)).await?;
        None
    };

    let result = transfer_loop(websocket, direction, events.clone(), cancel).await;
    if let Some(sender) = loaded_cancel {
        sender.send_replace(true);
    }
    if let Some(task) = loaded_task {
        let _ = task.await;
    }
    result
}

async fn transfer_loop(
    websocket: tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    direction: TransferDirection,
    events: mpsc::Sender<SpeedEvent>,
    mut cancel: watch::Receiver<bool>,
) -> Result<(), TransferError> {
    let started = Instant::now();
    let (mut sink, mut stream) = websocket.split();
    let mut update_tick = time::interval(UI_UPDATE_CADENCE);
    update_tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut upload_tick = time::interval(UPLOAD_CADENCE);
    upload_tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let upload_data = bytes::Bytes::from(random_payload(UPLOAD_MESSAGE_BYTES));
    let mut total_bytes = 0_u64;

    loop {
        tokio::select! {
            biased;
            _ = wait_cancelled(&mut cancel) => {
                send_event(&events, SpeedEvent::Progress { elapsed: started.elapsed(), total_bytes }).await?;
                let _ = time::timeout(Duration::from_millis(500), sink.send(Message::Close(None))).await;
                return Err(TransferError::Cancelled);
            }
            _ = time::sleep_until(started + MAX_SESSION_DURATION) => {
                let _ = time::timeout(Duration::from_millis(500), sink.send(Message::Close(None))).await;
                return Err(TransferError::Failed("The NDT7 server did not end the bounded test in time.".to_owned()));
            }
            _ = update_tick.tick() => {
                send_event(&events, SpeedEvent::Progress { elapsed: started.elapsed(), total_bytes }).await?;
            }
            _ = upload_tick.tick(), if direction == TransferDirection::Upload => {
                sink.send(Message::Binary(upload_data.clone())).await
                    .map_err(|error| TransferError::Failed(format!("NDT7 upload failed: {error}")))?;
                total_bytes = total_bytes.saturating_add(UPLOAD_MESSAGE_BYTES as u64);
            }
            message = stream.next() => {
                match message {
                    Some(Ok(Message::Binary(bytes))) if direction == TransferDirection::Download => {
                        total_bytes = total_bytes.saturating_add(bytes.len() as u64);
                    }
                    Some(Ok(Message::Binary(_))) => {
                        let _ = sink.send(Message::Close(None)).await;
                        return Err(TransferError::Failed("The NDT7 server sent unexpected transfer data during upload.".to_owned()));
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        sink.send(Message::Pong(payload)).await
                            .map_err(|error| TransferError::Failed(format!("NDT7 control response failed: {error}")))?;
                    }
                    Some(Ok(Message::Close(_))) | None => {
                        let _ = sink.close().await;
                        send_event(&events, SpeedEvent::Progress { elapsed: started.elapsed(), total_bytes }).await?;
                        return Ok(());
                    }
                    Some(Ok(Message::Text(_))) | Some(Ok(Message::Pong(_))) | Some(Ok(Message::Frame(_))) => {}
                    Some(Err(error)) => return Err(TransferError::Failed(format!("NDT7 transfer failed: {error}"))),
                }
            }
        }
    }
}

async fn connect_websocket(
    initial_url: &str,
    cancel: &mut watch::Receiver<bool>,
) -> Result<
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    TransferError,
> {
    let mut url = reqwest::Url::parse(initial_url)
        .map_err(|_| TransferError::Failed("M-Lab returned an invalid test URL.".to_owned()))?;
    for redirect_count in 0..=MAX_REDIRECTS {
        let request = Request::builder()
            .method("GET")
            .uri(url.as_str())
            .header("Sec-WebSocket-Protocol", WEBSOCKET_PROTOCOL)
            .header("User-Agent", USER_AGENT)
            .body(())
            .map_err(|_| TransferError::Failed("Could not prepare the NDT7 request.".to_owned()))?;
        let connect = tokio::time::timeout(
            Duration::from_secs(10),
            tokio_tungstenite::connect_async(request),
        );
        let result = tokio::select! {
            biased;
            _ = wait_cancelled(cancel) => return Err(TransferError::Cancelled),
            result = connect => result,
        };
        match result {
            Ok(Ok((websocket, _))) => return Ok(websocket),
            Ok(Err(tokio_tungstenite::tungstenite::Error::Http(response)))
                if response.status() == StatusCode::NO_CONTENT =>
            {
                return Err(TransferError::NoCapacity);
            }
            Ok(Err(tokio_tungstenite::tungstenite::Error::Http(response)))
                if response.status().is_redirection() =>
            {
                if redirect_count == MAX_REDIRECTS {
                    return Err(TransferError::Failed(
                        "The M-Lab test server exceeded the redirect limit.".to_owned(),
                    ));
                }
                let location = response
                    .headers()
                    .get("location")
                    .and_then(|value| value.to_str().ok())
                    .ok_or_else(|| {
                        TransferError::Failed(
                            "The M-Lab test server returned an invalid redirect.".to_owned(),
                        )
                    })?;
                url = url.join(location).map_err(|_| {
                    TransferError::Failed(
                        "The M-Lab test server returned an invalid redirect URL.".to_owned(),
                    )
                })?;
                if url.scheme() != "wss" {
                    return Err(TransferError::Failed(
                        "The M-Lab test server redirected to an insecure URL.".to_owned(),
                    ));
                }
            }
            Ok(Err(tokio_tungstenite::tungstenite::Error::Tls(error))) => {
                return Err(TransferError::Failed(format!(
                    "TLS negotiation with the M-Lab test server failed: {error}"
                )));
            }
            Ok(Err(tokio_tungstenite::tungstenite::Error::Http(response))) => {
                return Err(TransferError::Failed(format!(
                    "The M-Lab test server rejected the WebSocket handshake (HTTP {}).",
                    response.status()
                )));
            }
            Ok(Err(tokio_tungstenite::tungstenite::Error::Io(error))) => {
                return Err(TransferError::Failed(format!(
                    "Could not open the M-Lab WebSocket connection ({:?}).",
                    error.kind()
                )));
            }
            Ok(Err(_)) => {
                return Err(TransferError::Failed(
                    "The M-Lab WebSocket handshake failed.".to_owned(),
                ));
            }
            Err(_) => {
                return Err(TransferError::Failed(
                    "Connecting to the M-Lab test server timed out.".to_owned(),
                ));
            }
        }
    }
    Err(TransferError::Failed(
        "The M-Lab test server exceeded the redirect limit.".to_owned(),
    ))
}

fn random_payload(length: usize) -> Vec<u8> {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos() as u64);
    let mut state = 0x9e37_79b9_7f4a_7c15_u64 ^ seed;
    (0..length)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as u8
        })
        .collect()
}

async fn resolve_server(host: &str) -> Option<IpAddr> {
    tokio::net::lookup_host((host, 443))
        .await
        .ok()?
        .next()
        .map(|address| address.ip())
}

async fn measure_baseline(
    session: Option<&IcmpSession>,
    cancel: &mut watch::Receiver<bool>,
) -> Result<Option<Duration>, TransferError> {
    let Some(session) = session else {
        return Ok(None);
    };
    let mut samples = Vec::with_capacity(3);
    for index in 0..3 {
        if index > 0 {
            tokio::select! {
                biased;
                _ = wait_cancelled(cancel) => return Err(TransferError::Cancelled),
                _ = time::sleep(Duration::from_millis(150)) => {}
            }
        }
        let sample = tokio::select! {
            biased;
            _ = wait_cancelled(cancel) => return Err(TransferError::Cancelled),
            sample = icmp_rtt(session) => sample,
        };
        samples.push(sample);
    }
    Ok(latency_average(&samples))
}

async fn measure_loaded_latency(
    session: IcmpSession,
    events: mpsc::Sender<SpeedEvent>,
    mut cancel: watch::Receiver<bool>,
) {
    let mut interval = time::interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            biased;
            _ = wait_cancelled(&mut cancel) => return,
            _ = interval.tick() => {
                let _ = send_event(&events, SpeedEvent::LoadedLatency(icmp_rtt(&session).await)).await;
            }
        }
    }
}

async fn icmp_rtt(session: &IcmpSession) -> Option<Duration> {
    let reply = session.send().await.ok()?;
    match reply.status() {
        ping_async::IcmpEchoStatus::Success => Some(reply.round_trip_time()),
        ping_async::IcmpEchoStatus::TimedOut
        | ping_async::IcmpEchoStatus::Unreachable
        | ping_async::IcmpEchoStatus::Unknown => None,
    }
}

async fn send_event(
    events: &mpsc::Sender<SpeedEvent>,
    event: SpeedEvent,
) -> Result<(), TransferError> {
    events
        .send(event)
        .await
        .map_err(|_| TransferError::Cancelled)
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
    use super::{LocateResponse, select_endpoints};
    use std::collections::HashMap;

    #[test]
    fn selects_secure_ndt7_urls_and_uses_first_healthy_result() {
        let response = LocateResponse {
            results: vec![super::LocateResult {
                urls: HashMap::from([
                    (
                        "wss:///ndt/v7/download".to_owned(),
                        "wss://mlab.test/ndt/v7/download?access_token=secret".to_owned(),
                    ),
                    (
                        "wss:///ndt/v7/upload".to_owned(),
                        "wss://mlab.test/ndt/v7/upload?access_token=secret".to_owned(),
                    ),
                    (
                        "ws:///ndt/v7/download".to_owned(),
                        "ws://insecure.test/ndt/v7/download".to_owned(),
                    ),
                ]),
            }],
        };
        let endpoints = select_endpoints(response).unwrap();
        assert_eq!(endpoints.server_host, "mlab.test");
        assert!(endpoints.download_url.starts_with("wss://"));
        assert!(endpoints.upload_url.starts_with("wss://"));
        assert!(!endpoints.download_url.contains("insecure"));
        let download_url = reqwest::Url::parse(&endpoints.download_url).unwrap();
        let query = download_url.query_pairs().collect::<HashMap<_, _>>();
        assert!(query.contains_key("access_token"));
        assert_eq!(
            query.get("client_name").map(|value| value.as_ref()),
            Some("NetWatcher")
        );
    }
}
