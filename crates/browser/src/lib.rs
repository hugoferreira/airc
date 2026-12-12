//! Browser-only conversation client. The page owns socket and visibility events.
#![cfg(any(target_arch = "wasm32", test))]
use airc_web::{Event, Operation, Page};
#[cfg(target_arch = "wasm32")]
use {
    airc_web::{Offer, Request, Response, Status, Token},
    eframe::egui,
    std::{cell::RefCell, rc::Rc},
    wasm_bindgen::prelude::*,
    web_sys::{HtmlCanvasElement, WebSocket},
};

#[cfg(target_arch = "wasm32")]
mod conversation;

#[derive(Default, PartialEq, Eq)]
enum Pending {
    #[default]
    Idle,
    Read,
    Send,
    // A refusal can belong to the preceding follow. Wait for the
    // ordered latest-page response before allowing another edit.
    RecoverSend,
}

#[derive(Default)]
struct View {
    #[cfg(target_arch = "wasm32")]
    socket: Option<WebSocket>,
    #[cfg(target_arch = "wasm32")]
    status: Option<Status>,
    page: Option<Page>,
    before: Option<String>,
    sub: Option<String>,
    draft: String,
    reply: Option<String>,
    pending: Pending,
    refused: bool,
    #[cfg(target_arch = "wasm32")]
    ctx: Option<egui::Context>,
}

impl View {
    #[cfg(target_arch = "wasm32")]
    fn send(&self, op: Operation) -> Option<()> {
        let socket = self.socket.as_ref()?;
        let bytes = serde_json::to_string(&Request::V1(op)).ok()?;
        if bytes.len() > airc_web::INPUT || socket.buffered_amount() > airc_web::INPUT as u32 {
            return None;
        }
        socket.send_with_str(&bytes).ok()
    }

    fn busy(&self) -> bool {
        self.pending != Pending::Idle
    }

    fn read(&mut self, before: Option<String>) -> Operation {
        self.pending = Pending::Read;
        self.before = before;
        Operation::Read {
            before: self.before.clone(),
            sub: self.sub.clone(),
        }
    }

    fn post(&mut self, idem: [u8; 16]) -> Option<Operation> {
        if self.busy() {
            return None;
        }
        self.pending = Pending::Send;
        self.refused = false;
        Some(Operation::Send {
            text: self.draft.clone(),
            idem,
            reply: self.reply.clone(),
            sub: self.sub.clone(),
        })
    }

    fn update(&mut self, event: Event) -> Option<Operation> {
        match event {
            // A follow can already be on the wire when a send supersedes it.
            Event::Page(page) if self.pending != Pending::Send => {
                self.pending = Pending::Idle;
                let follow = Operation::Follow {
                    cursor: page.cursor.clone(),
                    before: self.before.clone(),
                    sub: self.sub.clone(),
                };
                self.page = Some(page);
                Some(follow)
            }
            Event::Sent if matches!(self.pending, Pending::Send | Pending::RecoverSend) => {
                self.reply = None;
                self.draft.clear();
                self.refused = false;
                if self.pending == Pending::RecoverSend {
                    self.pending = Pending::Read;
                    None
                } else {
                    Some(self.read(None))
                }
            }
            Event::Refused => {
                self.refused = true;
                let sending = self.pending == Pending::Send;
                if sending || self.before.is_some() || self.sub.is_some() {
                    self.sub = None;
                    let read = self.read(None);
                    if sending {
                        self.pending = Pending::RecoverSend;
                    }
                    Some(read)
                } else {
                    // Do not retry a refused latest-page read indefinitely.
                    self.pending = Pending::Idle;
                    None
                }
            }
            _ => None,
        }
    }
}

#[cfg(target_arch = "wasm32")]
/// In-memory page state. The signing key never enters egui or a network frame.
#[wasm_bindgen]
pub struct Client {
    token: Option<Token>,
    offer: Option<Offer>,
    view: Rc<RefCell<View>>,
    runner: eframe::WebRunner,
}

#[cfg(target_arch = "wasm32")]
impl Default for Client {
    fn default() -> Self {
        Self {
            token: None,
            offer: None,
            view: Rc::default(),
            runner: eframe::WebRunner::new(),
        }
    }
}
#[cfg(target_arch = "wasm32")]
fn failed() -> JsValue {
    JsValue::from_str("Browser session unavailable")
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
impl Client {
    /// Create a fresh sign-in screen.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    /// Start the shared conversation renderer.
    pub async fn start(&self, canvas: HtmlCanvasElement) -> Result<(), JsValue> {
        let view = self.view.clone();
        self.runner
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(move |cc| {
                    cc.egui_ctx.set_visuals(egui::Visuals::light());
                    view.borrow_mut().ctx = Some(cc.egui_ctx.clone());
                    Ok(Box::new(conversation::Conversation(view)))
                }),
            )
            .await
    }

    /// Import a private token locally.
    pub fn import(&mut self, input: &str) -> bool {
        self.token = Token::parse(input);
        self.offer = None;
        self.token.is_some()
    }

    /// Select only one of the offered groups.
    pub fn guest(&mut self, offer: &str) -> Result<(), JsValue> {
        self.offer = Some(serde_json::from_str(offer).map_err(|_| failed())?);
        self.token = None;
        Ok(())
    }

    /// Start a fresh connection or resume with an existing key.
    pub fn connect(&self, socket: WebSocket) -> Result<(), JsValue> {
        let op = if let Some(t) = &self.token {
            Operation::Login { id: t.id }
        } else {
            Operation::Guest {
                id: self.offer.as_ref().ok_or_else(failed)?.id,
            }
        };
        let mut v = self.view.borrow_mut();
        v.socket = Some(socket);
        v.send(op).ok_or_else(failed)
    }

    /// Process one server frame. Returns true once a new view can be shown.
    pub fn receive(&mut self, frame: &str) -> Result<bool, JsValue> {
        if frame.len() > airc_web::OUTPUT {
            return Err(failed());
        }
        let Response::V1(event) = serde_json::from_str(frame).map_err(|_| failed())?;
        let mut v = self.view.borrow_mut();
        match event {
            Event::Offers(_) => return Ok(false),
            Event::Challenge(c) => {
                if self.offer != c.guest || v.status.is_some() {
                    return Err(failed());
                }
                let key = if self.offer.take().is_some() {
                    let token = Token::generate(c.id).map_err(|_| failed())?;
                    let key = token.public().map_err(|_| failed())?;
                    self.token = Some(token);
                    Some(key)
                } else {
                    None
                };
                let origin = web_sys::window().ok_or_else(failed)?.location().origin()?;
                let signature = self
                    .token
                    .as_ref()
                    .ok_or_else(failed)?
                    .prove(&origin, &c)
                    .map_err(|_| failed())?;
                v.send(Operation::Proof { key, signature })
                    .ok_or_else(failed)?;
            }
            Event::Status(status) => {
                v.clear();
                v.status = Some(status);
                let read = v.read(None);
                v.send(read).ok_or_else(failed)?;
            }
            event if v.status.is_some() => {
                if let Some(op) = v.update(event) {
                    v.send(op).ok_or_else(failed)?;
                }
            }
            _ => return Err(failed()),
        }
        if let Some(ctx) = &v.ctx {
            ctx.request_repaint();
        }
        Ok(v.page.is_some())
    }

    /// Public admission details for the page header.
    pub fn status(&self) -> String {
        serde_json::to_string(&self.view.borrow().status).unwrap_or_default()
    }

    /// Only an explicit guest copy gesture can export the current guest token.
    pub fn copy_guest(&self) -> Result<String, JsValue> {
        if !self.view.borrow().status.as_ref().is_some_and(|s| s.guest) {
            return Err(failed());
        }
        Ok(self.token.as_ref().ok_or_else(failed)?.export().to_string())
    }

    /// Discard rendered and queued work before a fresh proof.
    pub fn suspend(&self) {
        let mut v = self.view.borrow_mut();
        v.clear();
        v.socket = None;
    }

    /// Forget the private key and all pending work.
    pub fn logout(&mut self) {
        let _ = self.view.borrow().send(Operation::Logout {});
        self.suspend();
        self.token = None;
        self.offer = None;
    }
}

#[cfg(target_arch = "wasm32")]
impl View {
    fn clear(&mut self) {
        self.status = None;
        self.page = None;
        self.before = None;
        self.sub = None;
        self.draft.clear();
        self.reply = None;
        self.pending = Pending::Idle;
        self.refused = false;
        if let Some(ctx) = &self.ctx {
            ctx.memory_mut(|m| *m = Default::default());
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests;
