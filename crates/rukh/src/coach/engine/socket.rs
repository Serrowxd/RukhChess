//! The socket each open Rukh page keeps to host the engine.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{close_code, CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::Response;
use tokio::sync::mpsc;
use tokio::time::Instant;

use super::wire;
use crate::http::AppState;
use crate::ws::{is_too_large, send_message, too_large_close, HARD_LIMIT_BYTES, MAX_MESSAGE_BYTES};

/// A page that sends more than this many messages in one window is dropped.
const MAX_MESSAGES: u32 = 100;

const WINDOW: Duration = Duration::from_secs(5);

pub async fn upgrade(State(state): State<Arc<AppState>>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(HARD_LIMIT_BYTES)
        .max_frame_size(HARD_LIMIT_BYTES)
        .on_upgrade(move |socket| run(socket, state))
}

struct Flood {
    started: Instant,
    count: u32,
}

impl Flood {
    /// False once the page has sent too many in this window.
    fn allows_one_more(&mut self) -> bool {
        let now = Instant::now();
        if now.duration_since(self.started) >= WINDOW {
            self.started = now;
            self.count = 0;
        }

        self.count += 1;
        self.count <= MAX_MESSAGES
    }
}

fn flood_close() -> Message {
    Message::Close(Some(CloseFrame {
        code: close_code::POLICY,
        reason: format!(
            "More than {MAX_MESSAGES} messages in {} seconds.",
            WINDOW.as_secs()
        )
        .into(),
    }))
}

async fn run(mut socket: WebSocket, state: Arc<AppState>) {
    let engine = state.engine.clone();
    let mut shutdown = state.shutdown.clone();

    let (to_page, mut outbox) = mpsc::unbounded_channel();
    let page = engine.join(to_page);

    let mut flood = Flood {
        started: Instant::now(),
        count: 0,
    };

    loop {
        tokio::select! {
            _ = shutdown.changed() => break,
            out = outbox.recv() => {
                let Some(text) = out else {
                    break;
                };

                if !send_message(&mut socket, Message::Text(text.into())).await {
                    break;
                }
            }
            message = socket.recv() => {
                let message = match message {
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(error)) if is_too_large(&error) => {
                        send_message(&mut socket, too_large_close()).await;
                        engine.left(page);
                        return;
                    }
                    Some(Err(_)) => break,
                    Some(Ok(message)) => message,
                };

                if !flood.allows_one_more() {
                    send_message(&mut socket, flood_close()).await;
                    engine.left(page);
                    return;
                }

                let Message::Text(text) = message else {
                    continue;
                };

                if text.len() > MAX_MESSAGE_BYTES {
                    continue;
                }

                if let Some(said) = wire::read(text.as_str()) {
                    engine.said(page, said);
                }
            }
        }
    }

    engine.left(page);
    send_message(&mut socket, Message::Close(None)).await;
}
