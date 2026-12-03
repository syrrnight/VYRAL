use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;

use crate::backend::Backend;

const HOST: &str = "aveu.syrrnight.workers.dev";
const ENDPOINT: &str = "wss://aveu.syrrnight.workers.dev/ws/listeners";
const PING_INTERVAL: Duration = Duration::from_secs(30);
const TIMEOUT: Duration = Duration::from_secs(10);
const INITIAL_RETRY: Duration = Duration::from_secs(5);

pub struct ListeningPresence {
    pub enabled: bool,
    socket: Option<JoinHandle<()>>,
}

impl ListeningPresence {
    pub fn new(enabled: bool) -> Self {
        Self { enabled, socket: None }
    }

    pub fn sync(&mut self, backend: &Backend, playing: bool) {
        if self.enabled && playing && !cfg!(debug_assertions) {
            if self.socket.is_none() {
                self.socket = Some(backend.spawn(run()));
            }
        } else if let Some(socket) = self.socket.take() {
            socket.abort();
        }
    }
}

async fn run() {
    let mut retry = INITIAL_RETRY;
    loop {
        let connect = async {
            let tcp = crate::proxy::connect(HOST, 443).await?;
            let (socket, _) = tokio_tungstenite::client_async_tls(ENDPOINT, tcp).await?;
            anyhow::Ok(socket)
        };
        if let Ok(Ok(mut socket)) = tokio::time::timeout(TIMEOUT, connect).await {
            loop {
                let check = async {
                    socket.send(Message::Text("ping".into())).await?;
                    while let Some(frame) = socket.next().await {
                        match frame? {
                            Message::Text(reply) if reply == "pong" => return Ok(true),
                            Message::Close(_) => break,
                            _ => {}
                        }
                    }
                    anyhow::Ok(false)
                };
                if !matches!(tokio::time::timeout(TIMEOUT, check).await, Ok(Ok(true))) {
                    break;
                }
                tokio::time::sleep(PING_INTERVAL).await;
                retry = INITIAL_RETRY;
            }
        }
        tokio::time::sleep(retry).await;
        retry = (retry * 2).min(Duration::from_secs(60));
    }
}
