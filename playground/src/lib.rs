//! adkit in a browser: one runner with in-memory sessions, driven from
//! JavaScript one event at a time.
//!
//! Nothing here imitates adkit. The page shows what `Runner`, the session
//! service and the tools do; only the model is [scripted](script).

mod script;
mod shop;

use std::cell::RefCell;
use std::future::poll_fn;
use std::rc::Rc;
use std::task::{Poll, Waker};

use adkit::agent::{EventStream, RunConfig, StreamingMode};
use adkit::prelude::*;
use futures::StreamExt;
use serde::Serialize;
use serde_json::json;
use wasm_bindgen::prelude::*;

const USER: &str = "visitor";

#[derive(Default)]
struct Turn {
    /// The turn being read. Setting this to `None` cancels it.
    stream: Option<EventStream>,
    /// Whoever waits for the next event.
    waker: Option<Waker>,
}

/// One session with the shop agent.
#[wasm_bindgen]
pub struct Playground {
    runner: Runner,
    model: script::ScriptedModel,
    session: String,
    turn: Rc<RefCell<Turn>>,
}

fn text(value: &impl Serialize) -> Result<String, JsError> {
    Ok(serde_json::to_string(value)?)
}

#[wasm_bindgen]
impl Playground {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Result<Playground, JsError> {
        let model = script::ScriptedModel::default();
        let runner = Runner::builder("shop", shop::agent(model.clone())?).build()?;
        Ok(Playground {
            runner,
            model,
            session: Platform::system().new_id(),
            turn: Rc::default(),
        })
    }

    /// Starts a turn with a text message. Like every adkit turn, it does
    /// nothing until `next` is called.
    pub fn say(&self, message: &str) {
        self.start(Content::user(message));
    }

    /// Starts a turn that answers the open confirmation request with `id`.
    pub async fn answer(&self, id: String, approve: bool) -> Result<(), JsError> {
        let request = self
            .load()
            .await?
            .and_then(|s| s.confirmation_requests().into_iter().find(|r| r.id == id))
            .ok_or_else(|| JsError::new("this request is no longer open"))?;
        let answer = if approve {
            request.approve()
        } else {
            request.reject()
        };
        self.start(Content::new(Role::User, [answer]));
        Ok(())
    }

    /// The next event as JSON, or `undefined` when the turn has ended or was
    /// dropped.
    pub async fn next(&self) -> Result<Option<String>, JsError> {
        let turn = self.turn.clone();
        let event = poll_fn(move |cx| {
            let mut turn = turn.borrow_mut();
            let Some(stream) = turn.stream.as_mut() else {
                return Poll::Ready(None);
            };
            let next = stream.poll_next_unpin(cx);
            match &next {
                Poll::Pending => turn.waker = Some(cx.waker().clone()),
                Poll::Ready(None) => turn.stream = None,
                Poll::Ready(Some(_)) => {}
            }
            next
        })
        .await;
        event.transpose()?.map(|e| text(&e)).transpose()
    }

    /// Drops the turn's stream, which cancels whatever it was doing.
    pub fn drop_turn(&self) {
        let mut turn = self.turn.borrow_mut();
        turn.stream = None;
        if let Some(waker) = turn.waker.take() {
            waker.wake();
        }
    }

    /// The stored session as JSON, with its open confirmation requests.
    pub async fn session(&self) -> Result<String, JsError> {
        let session = self.load().await?;
        let open: Vec<_> = session
            .iter()
            .flat_map(Session::confirmation_requests)
            .map(|r| json!({ "id": r.id, "call": r.call }))
            .collect();
        text(&json!({ "session": session, "open": open }))
    }

    /// The messages the model was last sent, as JSON.
    pub fn last_request(&self) -> Result<String, JsError> {
        text(&self.model.last_contents())
    }
}

impl Playground {
    fn start(&self, message: Content) {
        self.drop_turn();
        let config = RunConfig::default().streaming(StreamingMode::Sse);
        let stream = self
            .runner
            .run_with_config(USER, &self.session, message, config);
        self.turn.borrow_mut().stream = Some(stream);
    }

    async fn load(&self) -> adkit::Result<Option<Session>> {
        let key = SessionKey::new("shop", USER, &self.session);
        self.runner
            .session_service()
            .get_session(GetSessionRequest::new(key))
            .await
    }
}

/// The version of adkit in this build.
#[wasm_bindgen]
pub fn version() -> String {
    env!("ADKIT_VERSION").to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    async fn finish(p: &Playground) -> Vec<Value> {
        let mut events = Vec::new();
        while let Ok(Some(event)) = p.next().await {
            let event: Value = serde_json::from_str(&event).unwrap();
            if event["partial"] != true {
                events.push(event);
            }
        }
        events
    }

    async fn stored(p: &Playground) -> Value {
        serde_json::from_str(&p.session().await.ok().unwrap()).unwrap()
    }

    fn last_text(events: &[Value]) -> &str {
        events.last().unwrap()["content"]["parts"][0]["text"]
            .as_str()
            .unwrap()
    }

    #[tokio::test]
    async fn an_order_is_looked_up() {
        let p = Playground::new().ok().unwrap();
        p.say("Where is A-1042?");
        let events = finish(&p).await;
        assert_eq!(events.len(), 3);
        assert_eq!(
            last_text(&events),
            "Order A-1042 has shipped and is travelling by rail."
        );
        let s = stored(&p).await;
        assert_eq!(s["session"]["state"]["order"], "A-1042");
        assert_eq!(s["session"]["events"].as_array().unwrap().len(), 4);

        // Before the engine has loaded, the home page shows this turn.
        let page = std::fs::read_to_string("../docs/index.md").unwrap();
        for shown in [
            "Where is A-1042?",
            r#"lookup_order({"order": "A-1042"})"#,
            r#"{"carrier": "rail", "order": "A-1042", "status": "shipped"}"#,
            r#"order = "A-1042""#,
            last_text(&events),
        ] {
            assert!(page.contains(shown), "docs/index.md does not show {shown}");
        }
    }

    #[tokio::test]
    async fn a_large_refund_waits_for_the_answer() {
        for (approve, says) in [
            (true, "Done. 120 euros for order A-1042 is on its way back."),
            (false, "Understood. I have not refunded anything."),
        ] {
            let p = Playground::new().ok().unwrap();
            p.say("Refund 120 euros for A-1042");
            finish(&p).await;
            let s = stored(&p).await;
            assert!(s["session"]["state"].get("refunded_cents").is_none());
            let id = s["open"][0]["id"].as_str().unwrap().to_owned();
            p.answer(id, approve).await.ok().unwrap();
            assert_eq!(last_text(&finish(&p).await), says);
            assert_eq!(stored(&p).await["open"], json!([]));
        }
    }

    #[tokio::test]
    async fn a_dropped_turn_leaves_a_usable_session() {
        let p = Playground::new().ok().unwrap();
        p.say("Where is A-1042?");
        let call = p.next().await.ok().unwrap().unwrap();
        assert!(call.contains("lookup_order"));
        p.drop_turn();
        assert!(p.next().await.ok().unwrap().is_none());
        assert_eq!(
            stored(&p).await["session"]["events"]
                .as_array()
                .unwrap()
                .len(),
            2
        );

        p.say("Hello?");
        assert!(last_text(&finish(&p).await).starts_with("I am a scripted model"));
        assert!(!p.last_request().ok().unwrap().contains("functionCall"));
    }
}
