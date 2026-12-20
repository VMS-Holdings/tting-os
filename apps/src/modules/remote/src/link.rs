//! tting 과의 연결 하나: 연결 표 → WebSocket → ping · 명령 · 이벤트. 끊기면 쉬었다 새 표로 다시 붙는다.

use std::sync::Arc;
use std::time::Duration;

use futures::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::net::TcpStream;
use tokio::sync::broadcast::{Receiver, error::RecvError};
use tokio::time::{Instant, MissedTickBehavior};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_server_kit::{Rpc, ServerEvent};
use tting_task_manager_tting::{LiveTting, paths};

use crate::events::Uplink;
use crate::wire::{Down, PING};
use crate::{Gate, Service, State, calls};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// 명령 본문은 16KB 까지다. 그보다 훨씬 큰 프레임은 받지 않는다.
const DOWN_MAX: usize = 256 * 1024;
/// 이 환경에 리모트 배포 설정이 없을 때 서버가 503 과 함께 주는 코드.
const UNAVAILABLE: &str = "REMOTE_UNAVAILABLE";
const GATE_SCOPES: [&str; 3] = ["settings", "tting", "accounts"];

#[derive(Debug, Clone)]
pub struct Timing {
    /// 연결 표가 더 짧은 `pingSeconds` 를 주면 그 값을 쓴다.
    pub ping: Duration,
    /// ping 을 보내고 이 안에 아무것도 오지 않으면 끊긴 것으로 본다.
    pub pong: Duration,
    pub backoff_min: Duration,
    pub backoff_max: Duration,
    /// 이만큼 붙어 있던 연결이 끊기면 처음 간격부터 다시 센다.
    pub stable: Duration,
    /// 서버가 리모트를 쓸 수 없다고 했을 때 다시 보기까지.
    pub unavailable: Duration,
    /// 꺼져 있거나 로그인이 없을 때 설정 · 로그인을 다시 보는 간격. 바뀜 이벤트를 놓쳤을 때만 뜻이 있다.
    pub recheck: Duration,
    pub connect: Duration,
    pub text_flush: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            ping: Duration::from_secs(4 * 60),
            pong: Duration::from_secs(30),
            backoff_min: Duration::from_secs(1),
            backoff_max: Duration::from_secs(60),
            stable: Duration::from_secs(30),
            unavailable: Duration::from_secs(10 * 60),
            recheck: Duration::from_secs(30),
            connect: Duration::from_secs(20),
            text_flush: Duration::from_millis(250),
        }
    }
}

enum End {
    /// 설정 · 로그인이 바뀌었다.
    Gate,
    /// 서버가 이 로그인을 받지 않았다 (401 · 403).
    Refused,
    Unavailable,
    Dropped {
        stable: bool,
    },
    /// 앱 서버가 내려간다.
    Stopped,
}

const DROPPED: End = End::Dropped { stable: false };

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ticket {
    url: String,
    ticket: String,
    #[serde(default)]
    ping_seconds: u64,
}

struct Backoff {
    next: Duration,
    min: Duration,
    max: Duration,
}

impl Backoff {
    fn pause(&mut self, stable: bool) -> Duration {
        if stable {
            self.next = self.min;
        }
        let pause = self.next;
        self.next = (pause * 2).min(self.max);
        pause
    }
}

pub(crate) async fn run(svc: Arc<Service>, rpc: Arc<Rpc>, timing: Timing) {
    let mut bus = svc.ctx.events.subscribe();
    let mut backoff = Backoff {
        next: timing.backoff_min,
        min: timing.backoff_min,
        max: timing.backoff_max,
    };
    loop {
        let pause = match svc.gate().await {
            Gate::Off => {
                svc.set(State::Off);
                timing.recheck
            }
            Gate::SignedOut => {
                svc.set(State::LoginRequired);
                timing.recheck
            }
            Gate::Open => match session(&svc, &rpc, &timing, &mut bus).await {
                End::Stopped => return,
                End::Gate => continue,
                End::Refused => {
                    svc.set(State::LoginRequired);
                    timing.unavailable
                }
                End::Unavailable => {
                    svc.set(State::Unavailable);
                    timing.unavailable
                }
                End::Dropped { stable } => {
                    svc.set(State::Connecting);
                    backoff.pause(stable)
                }
            },
        };
        if !hold(&mut bus, pause).await {
            return;
        }
    }
}

fn gate_changed(e: &ServerEvent) -> bool {
    e.kind == "changed" && GATE_SCOPES.iter().any(|s| e.data["scope"] == *s)
}

/// `pause` 동안 쉰다. 설정 · 로그인이 바뀌면 바로 깬다. 버스가 닫혔으면 `false`.
async fn hold(bus: &mut Receiver<ServerEvent>, pause: Duration) -> bool {
    let sleep = tokio::time::sleep(pause);
    tokio::pin!(sleep);
    loop {
        tokio::select! {
            _ = &mut sleep => return true,
            e = bus.recv() => match e {
                Ok(e) if !gate_changed(&e) => {}
                Ok(_) | Err(RecvError::Lagged(_)) => return true,
                Err(RecvError::Closed) => return false,
            },
        }
    }
}

async fn session(
    svc: &Arc<Service>,
    rpc: &Arc<Rpc>,
    timing: &Timing,
    bus: &mut Receiver<ServerEvent>,
) -> End {
    // 서버가 쓸 수 없다고 한 뒤의 재시도는 그 상태를 그대로 보인다.
    if svc.link() != State::Unavailable {
        svc.set(State::Connecting);
    }
    let t = tting_task_manager_tting::adapter(&svc.ctx);
    let ticket = match ticket(&t).await {
        Ok(t) => t,
        Err(end) => return end,
    };
    let socket = match tokio::time::timeout(timing.connect, connect(&ticket)).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            tracing::debug!(error = %e, "remote socket not opened");
            return DROPPED;
        }
        Err(_) => return DROPPED,
    };
    svc.set(State::Online);
    let since = Instant::now();
    let ping = match ticket.ping_seconds {
        0 => timing.ping,
        s => timing.ping.min(Duration::from_secs(s)),
    };
    match pump(svc, rpc, timing, bus, socket, ping, &t.api_url).await {
        End::Dropped { .. } => End::Dropped {
            stable: since.elapsed() >= timing.stable,
        },
        end => end,
    }
}

async fn ticket(t: &LiveTting) -> Result<Ticket, End> {
    let r = match t.call("POST", paths::REMOTE_TICKETS, &[], None).await {
        Ok(r) => r,
        Err(AppError::Forbidden(_)) => return Err(End::Refused),
        Err(e) => {
            tracing::debug!(error = %e, "remote ticket not issued");
            return Err(DROPPED);
        }
    };
    match r.status {
        200..300 => serde_json::from_str(&r.body).map_err(|e| {
            tracing::warn!(error = %e, "remote ticket not understood");
            DROPPED
        }),
        401 | 403 => Err(End::Refused),
        // 404: 리모트를 아직 모르는 서버.
        404 => Err(End::Unavailable),
        503 if r.json()["code"] == UNAVAILABLE => Err(End::Unavailable),
        status => {
            tracing::debug!(status, "remote ticket not issued");
            Err(DROPPED)
        }
    }
}

/// `wss` 만 받는다. 이 컴퓨터에 띄운 개발용 서버는 `ws` 도 된다.
fn socket_url(t: &Ticket) -> AppResult<url::Url> {
    let mut url = url::Url::parse(&t.url).map_err(|e| AppError::invalid(format!("url: {e}")))?;
    let loopback = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    if !(url.scheme() == "wss" || (url.scheme() == "ws" && loopback)) {
        return Err(AppError::invalid("remote socket must be wss"));
    }
    url.query_pairs_mut().append_pair("ticket", &t.ticket);
    Ok(url)
}

async fn connect(t: &Ticket) -> AppResult<Socket> {
    let url = socket_url(t)?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(DOWN_MAX))
        .max_frame_size(Some(DOWN_MAX));
    let opened = tokio_tungstenite::connect_async_with_config(url.as_str(), Some(config), false);
    let (socket, _) = opened
        .await
        .map_err(|e| AppError::unavailable(e.to_string()))?;
    Ok(socket)
}

async fn until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

async fn pump(
    svc: &Arc<Service>,
    rpc: &Arc<Rpc>,
    timing: &Timing,
    bus: &mut Receiver<ServerEvent>,
    socket: Socket,
    ping: Duration,
    api_url: &str,
) -> End {
    let (mut tx, mut rx) = socket.split();
    let mut up = Uplink::default();
    let mut ping = tokio::time::interval_at(Instant::now() + ping, ping);
    let mut flush = tokio::time::interval(timing.text_flush);
    // 글이 없는 동안 지나간 회차를 몰아서 돌리면 모으지 못한다.
    flush.set_missed_tick_behavior(MissedTickBehavior::Delay);
    ping.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut pong_due = None;
    loop {
        let frames = tokio::select! {
            m = rx.next() => {
                pong_due = None;
                match m {
                    Some(Ok(Message::Text(text))) => on_frame(svc, rpc, text.as_str()),
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return DROPPED,
                    Some(Ok(_)) => {}
                }
                continue;
            }
            _ = ping.tick() => {
                pong_due.get_or_insert(Instant::now() + timing.pong);
                vec![PING.to_string()]
            }
            _ = until(pong_due) => return DROPPED,
            _ = flush.tick(), if up.has_text() => up.flush(None),
            e = bus.recv() => match e {
                Ok(e) => {
                    if gate_changed(&e) && !still_wanted(svc, api_url).await {
                        let _ = tx.close().await;
                        return End::Gate;
                    }
                    up.frames(svc, &e)
                }
                Err(RecvError::Lagged(_)) if still_wanted(svc, api_url).await => continue,
                Err(RecvError::Lagged(_)) => return End::Gate,
                Err(RecvError::Closed) => return End::Stopped,
            },
        };
        for f in frames {
            // 받는 쪽이 멎은 연결에서는 보내기가 끝나지 않는다.
            let sent = tokio::time::timeout(timing.pong, tx.send(Message::text(f))).await;
            if !matches!(sent, Ok(Ok(()))) {
                return DROPPED;
            }
        }
    }
}

async fn still_wanted(svc: &Service, api_url: &str) -> bool {
    svc.gate().await == Gate::Open && svc.ctx.config().tting.api_url == api_url
}

fn on_frame(svc: &Arc<Service>, rpc: &Arc<Rpc>, text: &str) {
    match serde_json::from_str::<Down>(text) {
        Ok(Down::Pong) => {}
        Ok(Down::Cmd(cmd)) => {
            tokio::spawn(calls::handle(svc.clone(), rpc.clone(), cmd));
        }
        Err(e) => tracing::debug!(error = %e, "remote frame not understood"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticket(url: &str) -> Ticket {
        Ticket {
            url: url.into(),
            ticket: "t/1 2".into(),
            ping_seconds: 240,
        }
    }

    #[test]
    fn the_ticket_goes_in_the_query_and_only_wss_is_dialed() {
        let url = socket_url(&ticket("wss://remote.test/prod")).unwrap();
        assert_eq!(url.as_str(), "wss://remote.test/prod?ticket=t%2F1+2");
        assert!(socket_url(&ticket("ws://127.0.0.1:9/ws")).is_ok());
        assert!(socket_url(&ticket("ws://remote.test/prod")).is_err());
        assert!(socket_url(&ticket("https://remote.test/prod")).is_err());
        assert!(socket_url(&ticket("remote.test")).is_err());
    }

    /// TLS 를 쓸 수 없는 빌드면 여기서 오류가 아니라 패닉이 난다.
    #[tokio::test]
    async fn a_wss_address_is_dialed_with_tls() {
        let plain = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = plain.local_addr().unwrap().port();
        tokio::spawn(async move { drop(plain.accept().await) });
        let refused = connect(&ticket(&format!("wss://127.0.0.1:{port}/"))).await;
        assert!(matches!(refused, Err(AppError::Unavailable(_))));
    }

    #[test]
    fn pauses_double_from_a_second_to_a_minute_and_start_over_after_a_steady_link() {
        let t = Timing::default();
        let mut b = Backoff {
            next: t.backoff_min,
            min: t.backoff_min,
            max: t.backoff_max,
        };
        let secs: Vec<_> = (0..8).map(|_| b.pause(false).as_secs()).collect();
        assert_eq!(secs, [1, 2, 4, 8, 16, 32, 60, 60]);
        assert_eq!(b.pause(true).as_secs(), 1);
        assert_eq!(b.pause(false).as_secs(), 2);
        assert_eq!((t.ping.as_secs(), t.unavailable.as_secs()), (240, 600));
    }

    #[test]
    fn a_ticket_reads_the_server_answer() {
        let t: Ticket = serde_json::from_str(
            r#"{"url":"wss://x.test","ticket":"abc","expiresInSeconds":60,"pingSeconds":240}"#,
        )
        .unwrap();
        assert_eq!(
            (t.url.as_str(), t.ticket.as_str(), t.ping_seconds),
            ("wss://x.test", "abc", 240)
        );
    }
}
