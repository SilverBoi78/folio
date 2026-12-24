use std::cell::RefCell;
use std::future::{Future, Ready, ready};
use std::rc::Rc;

use tokio::sync::mpsc;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{BinaryType, CloseEvent, Event, MessageEvent, WebSocket};

pub(crate) use wasmtimer::std::Instant;
pub(crate) use wasmtimer::tokio::{interval_at, sleep, sleep_until, timeout};

use super::{Incoming, Refused, Socket};
use crate::Client;

pub trait Shared {}

impl<T> Shared for T {}

pub(crate) const HEARS_PINGS: bool = false;

const FRAMES_WAITING: usize = 1 << 16;
const NOT_REACHED: &str = "Couldn't reach the server. Check your connection.";

pub(crate) type Finished = Ready<()>;

pub(crate) fn spawn(future: impl Future<Output = ()> + 'static) {
    wasm_bindgen_futures::spawn_local(future);
}

pub(crate) fn log(message: &str) {
    web_sys::console::warn_1(&JsValue::from_str(&format!("folio-sync: {message}")));
}

struct Handlers {
    _open: Closure<dyn FnMut(Event)>,
    _message: Closure<dyn FnMut(MessageEvent)>,
    _close: Closure<dyn FnMut(CloseEvent)>,
}

struct Open {
    socket: WebSocket,
    _handlers: Handlers,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.socket.set_onopen(None);
        self.socket.set_onmessage(None);
        self.socket.set_onclose(None);
        let _ = self.socket.close();
    }
}

pub(crate) async fn connect(client: Client) -> Result<Socket, Refused> {
    let failed = || Refused::Failed(NOT_REACHED.into());
    let url = crate::websocket_url(client.server()).map_err(|e| Refused::Failed(e.to_string()))?;
    let socket = WebSocket::new(&url).map_err(|_| failed())?;
    socket.set_binary_type(BinaryType::Arraybuffer);

    let (tx, incoming) = mpsc::channel::<Incoming>(FRAMES_WAITING);
    let (opened_tx, opened) = tokio::sync::oneshot::channel::<bool>();
    let opened_tx = Rc::new(RefCell::new(Some(opened_tx)));

    let open = {
        let opened_tx = opened_tx.clone();
        Closure::<dyn FnMut(Event)>::new(move |_| {
            if let Some(tx) = opened_tx.borrow_mut().take() {
                let _ = tx.send(true);
            }
        })
    };
    let message = {
        let (tx, socket) = (tx.clone(), socket.clone());
        Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
            if let Ok(buffer) = event.data().dyn_into::<js_sys::ArrayBuffer>() {
                let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
                if tx.try_send(Incoming::Frame(bytes)).is_err() {
                    let _ = socket.close();
                }
            }
        })
    };
    let close = Closure::<dyn FnMut(CloseEvent)>::new(move |event: CloseEvent| {
        log(&format!(
            "the connection closed ({} {})",
            event.code(),
            event.reason()
        ));
        if let Some(tx) = opened_tx.borrow_mut().take() {
            let _ = tx.send(false);
        }
        let _ = tx.try_send(Incoming::Closed(
            "The connection to the server was lost.".into(),
        ));
    });
    socket.set_onopen(Some(open.as_ref().unchecked_ref()));
    socket.set_onmessage(Some(message.as_ref().unchecked_ref()));
    socket.set_onclose(Some(close.as_ref().unchecked_ref()));
    let held = Open {
        socket,
        _handlers: Handlers {
            _open: open,
            _message: message,
            _close: close,
        },
    };

    if !opened.await.unwrap_or(false) {
        return Err(failed());
    }
    let (out, mut outbox) = mpsc::unbounded_channel::<Vec<u8>>();
    spawn(async move {
        while let Some(bytes) = outbox.recv().await {
            if held.socket.send_with_u8_array(&bytes).is_err() {
                break;
            }
        }
    });
    Ok(Socket {
        out,
        incoming,
        finished: ready(()),
    })
}
