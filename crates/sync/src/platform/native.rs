use std::future::Future;

use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode, header};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{self, Message};

pub(crate) use tokio::time::{Instant, interval_at, sleep, sleep_until, timeout};

use super::{Incoming, Refused, Socket};
use crate::Client;

pub trait Shared: Send + Sync {}

impl<T: Send + Sync> Shared for T {}

pub(crate) const HEARS_PINGS: bool = true;

const FRAMES_WAITING: usize = 64;
const MAX_MESSAGE_BYTES: usize = 32 << 20;

pub(crate) type Finished = JoinHandle<()>;

pub(crate) fn spawn(future: impl Future<Output = ()> + Send + 'static) {
    tokio::spawn(future);
}

pub(crate) fn log(message: &str) {
    eprintln!("folio-sync: {message}");
}

pub(crate) async fn connect(client: Client) -> Result<Socket, Refused> {
    let request = request(&client).map_err(Refused::Failed)?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE_BYTES))
        .max_frame_size(Some(MAX_MESSAGE_BYTES));
    let connector = client
        .pin()
        .map(|pin| tokio_tungstenite::Connector::Rustls(crate::tls::pinned_config(pin)));
    let pinned = client.pin().is_some();
    let socket = match tokio_tungstenite::connect_async_tls_with_config(
        request,
        Some(config),
        false,
        connector,
    )
    .await
    {
        Ok((socket, _)) => socket,
        Err(tungstenite::Error::Http(res)) if res.status() == StatusCode::UNAUTHORIZED => {
            return Err(Refused::SignedOut);
        }
        Err(e) => return Err(Refused::Failed(describe(&e, pinned))),
    };

    let (mut sink, mut stream) = socket.split();
    let (out, mut outbox) = mpsc::unbounded_channel::<Vec<u8>>();
    let finished = tokio::spawn(async move {
        while let Some(message) = outbox.recv().await {
            let mut next = Some(message);
            while let Some(message) = next {
                if sink.feed(Message::Binary(message.into())).await.is_err() {
                    return;
                }
                next = outbox.try_recv().ok();
            }
            if sink.flush().await.is_err() {
                return;
            }
        }
        let _ = sink.close().await;
    });
    let (tx, incoming) = mpsc::channel(FRAMES_WAITING);
    tokio::spawn(async move {
        loop {
            let next = tokio::select! {
                next = stream.next() => next,
                () = tx.closed() => return,
            };
            let (event, last) = match next {
                None | Some(Ok(Message::Close(_))) => (
                    Incoming::Closed("The server closed the connection.".into()),
                    true,
                ),
                Some(Err(e)) => (Incoming::Closed(describe(&e, pinned)), true),
                Some(Ok(Message::Binary(bytes))) => (Incoming::Frame(bytes.into()), false),
                Some(Ok(_)) => (Incoming::Alive, false),
            };
            if tx.send(event).await.is_err() || last {
                return;
            }
        }
    });
    Ok(Socket {
        out,
        incoming,
        finished,
    })
}

fn request(client: &Client) -> Result<tungstenite::handshake::client::Request, String> {
    let url = crate::websocket_url(client.server()).map_err(|e| e.to_string())?;
    let mut request = url.into_client_request().map_err(|e| e.to_string())?;
    if let Some(token) = client.token() {
        let value = HeaderValue::from_str(&format!("Bearer {token}")).map_err(|e| e.to_string())?;
        request.headers_mut().insert(header::AUTHORIZATION, value);
    }
    Ok(request)
}

fn describe(e: &tungstenite::Error, pinned: bool) -> String {
    if let Some(problem) = crate::tls::certificate_problem(e, pinned) {
        return problem.into();
    }
    match e {
        tungstenite::Error::Io(e) => format!("Couldn't reach the server ({e})."),
        tungstenite::Error::Tls(e) => {
            format!("The server's security certificate isn't trusted ({e}).")
        }
        tungstenite::Error::Http(res) => {
            format!("The server refused the connection ({}).", res.status())
        }
        other => other.to_string(),
    }
}
