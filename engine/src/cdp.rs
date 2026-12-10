//! La línea con el navegador: su protocolo de depuración (CDP), por un WebSocket de esta misma máquina. Lo que se le
//! pide lleva un número y se contesta con él; lo demás que dice son avisos, que se entregan en orden.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

/// Un aviso del navegador: de qué pestaña (su sesión), qué pasó, y con qué.
pub struct Event {
    pub session: Option<String>,
    pub method: String,
    pub params: Value,
}

type Waiting = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;

pub struct Cdp {
    out: mpsc::UnboundedSender<String>,
    waiting: Waiting,
    next: AtomicU64,
}

/// Cuánto se espera a que conteste algo que se le pidió.
const PATIENCE: Duration = Duration::from_secs(20);

impl Cdp {
    pub async fn connect(at: &str) -> Result<(Arc<Self>, mpsc::UnboundedReceiver<Event>), String> {
        let (socket, _) = tokio_tungstenite::connect_async(at).await.map_err(|wrong| wrong.to_string())?;
        let (mut write, mut read) = socket.split();
        let (out, mut said) = mpsc::unbounded_channel::<String>();
        let (heard, events) = mpsc::unbounded_channel();
        let waiting: Waiting = Arc::default();
        tokio::spawn(async move {
            while let Some(line) = said.recv().await {
                if write.send(Message::text(line)).await.is_err() {
                    break;
                }
            }
        });
        tokio::spawn({
            let waiting = waiting.clone();
            async move {
                while let Some(Ok(message)) = read.next().await {
                    let Message::Text(text) = message else { continue };
                    let Ok(mut said) = serde_json::from_str::<Value>(text.as_str()) else { continue };
                    if let Some(id) = said["id"].as_u64() {
                        let asked = waiting.lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
                        if let Some(asked) = asked {
                            let answer = match said.get("error") {
                                Some(error) => Err(error["message"].as_str().unwrap_or("error").to_owned()),
                                None => Ok(said["result"].take()),
                            };
                            let _ = asked.send(answer);
                        }
                    } else if let Some(method) = said["method"].as_str().map(str::to_owned) {
                        let session = said["sessionId"].as_str().map(str::to_owned);
                        if heard.send(Event { session, method, params: said["params"].take() }).is_err() {
                            break;
                        }
                    }
                }
                // Quien aún espera sabe que no se le contestará: ya no hay quien.
                waiting.lock().unwrap_or_else(PoisonError::into_inner).clear();
            }
        });
        Ok((Arc::new(Self { out, waiting, next: AtomicU64::new(1) }), events))
    }

    fn written(&self, session: Option<&str>, method: &str, params: Value) -> (u64, String) {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut said = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            said["sessionId"] = json!(session);
        }
        (id, said.to_string())
    }

    /// Le pide algo y espera a lo que conteste.
    pub async fn send(&self, session: Option<&str>, method: &str, params: Value) -> Result<Value, String> {
        let (id, line) = self.written(session, method, params);
        let (asked, answered) = oneshot::channel();
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner).insert(id, asked);
        if self.out.send(line).is_err() {
            self.waiting.lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
            return Err("El navegador se cerró.".into());
        }
        match tokio::time::timeout(PATIENCE, answered).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(_)) => Err("El navegador se cerró.".into()),
            Err(_) => {
                self.waiting.lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
                Err("El navegador no contestó.".into())
            }
        }
    }

    /// Le dice algo sin esperar a lo que conteste: en el orden en que se dice.
    pub fn fire(&self, session: Option<&str>, method: &str, params: Value) {
        let _ = self.out.send(self.written(session, method, params).1);
    }
}
