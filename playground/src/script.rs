//! A model that follows rules instead of a neural network. It reads the same
//! requests a provider would get and streams its replies word by word.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use adkit::model::{LlmRequest, LlmResponse, LlmResponseStream, Model};
use adkit::platform::Platform;
use adkit::types::{Content, FunctionCall, JsonObject, Part, PartData, Role};
use futures::StreamExt;
use futures::stream;
use serde_json::{Value, json};

#[derive(Clone, Default)]
pub struct ScriptedModel {
    last_request: Arc<Mutex<Option<LlmRequest>>>,
}

impl ScriptedModel {
    /// The messages of the last request, as a provider would receive them.
    pub fn last_contents(&self) -> Vec<Content> {
        self.last_request
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|r| r.contents.clone())
            .unwrap_or_default()
    }
}

enum Reply {
    Say(String),
    Call(&'static str, Value),
}

impl Model for ScriptedModel {
    fn name(&self) -> &str {
        "scripted"
    }

    fn generate(&self, request: LlmRequest) -> LlmResponseStream {
        let reply = decide(&request.contents);
        *self
            .last_request
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(request);
        let responses = match reply {
            Reply::Call(name, args) => {
                let args = args.as_object().cloned().unwrap_or_default();
                let part = Part::function_call(FunctionCall::new(name, args));
                vec![LlmResponse::from_content(Content::new(Role::Model, [part]))]
            }
            Reply::Say(text) => {
                let mut all: Vec<_> = text.split_inclusive(' ').map(fragment).collect();
                all.push(LlmResponse::text(text));
                all
            }
        };
        let platform = Platform::system();
        Box::pin(stream::iter(responses).enumerate().then(move |(i, r)| {
            let pause = match i {
                0 => 700,
                _ if r.partial => 45,
                _ => 0,
            };
            let wait = platform.sleep(Duration::from_millis(pause));
            async move {
                wait.await;
                Ok(r)
            }
        }))
    }
}

fn fragment(text: &str) -> LlmResponse {
    let mut response = LlmResponse::text(text);
    response.partial = true;
    response
}

/// What to answer, judging by the last message alone.
fn decide(contents: &[Content]) -> Reply {
    let Some(last) = contents.last() else {
        return Reply::Say("Hello.".into());
    };
    if let Some(PartData::FunctionResponse(r)) = last.parts.last().map(|p| &p.data) {
        return Reply::Say(report(&r.name, &r.response));
    }
    let text = last.text();
    let lower = text.to_lowercase();
    let order = order_number(&text);
    if lower.contains("refund") {
        return match (order, amount_in_cents(&text)) {
            (Some(order), Some(cents)) => {
                Reply::Call("refund", json!({ "order": order, "cents": cents }))
            }
            _ => Reply::Say(
                "Which order, and how much? For example: refund 120 euros for A-1042.".into(),
            ),
        };
    }
    match order {
        Some(order) => Reply::Call("lookup_order", json!({ "order": order })),
        None => Reply::Say(
            "I am a scripted model, so I only know two things: finding an order like A-1042, and refunding one."
                .into(),
        ),
    }
}

fn report(tool: &str, response: &JsonObject) -> String {
    let field = |key: &str| response.get(key).and_then(Value::as_str).unwrap_or("?");
    if let Some(error) = response.get("error").and_then(Value::as_str) {
        return if error.contains("rejected") {
            "Understood. I have not refunded anything.".into()
        } else {
            format!("That did not work: {error}")
        };
    }
    match tool {
        "lookup_order" => format!(
            "Order {} has {} and is travelling by {}.",
            field("order"),
            field("status"),
            field("carrier")
        ),
        _ => {
            let cents = response
                .get("refunded_cents")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            format!(
                "Done. {} for order {} is on its way back.",
                euros(cents),
                field("order")
            )
        }
    }
}

pub fn euros(cents: u64) -> String {
    if cents.is_multiple_of(100) {
        format!("{} euros", cents / 100)
    } else {
        format!("{}.{:02} euros", cents / 100, cents % 100)
    }
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty())
}

/// The first word like `A-1042`.
fn order_number(text: &str) -> Option<String> {
    words(text).find_map(|w| {
        let (letter, digits) = w.split_once('-')?;
        let ok = letter.len() == 1
            && letter.chars().all(|c| c.is_ascii_alphabetic())
            && (1..=8).contains(&digits.len())
            && digits.chars().all(|c| c.is_ascii_digit());
        ok.then(|| w.to_uppercase())
    })
}

/// The first plain number, read as euros.
fn amount_in_cents(text: &str) -> Option<u64> {
    words(text).find_map(|w| {
        let (whole, cents) = w.split_once(['.', ',']).unwrap_or((w, ""));
        let whole: u64 = whole.parse().ok().filter(|n| *n <= 1_000_000)?;
        let cents: u64 = match cents.len() {
            0 => 0,
            1 => cents.parse::<u64>().ok()? * 10,
            2 => cents.parse().ok()?,
            _ => return None,
        };
        Some(whole * 100 + cents)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_understood() {
        assert_eq!(
            order_number("Where is order a-1042?"),
            Some("A-1042".into())
        );
        assert_eq!(order_number("covid-19 or x-ray"), None);
        assert_eq!(
            amount_in_cents("Refund 120 euros for A-1042."),
            Some(12_000)
        );
        assert_eq!(amount_in_cents("Refund €12.50, please"), Some(1_250));
        assert_eq!(amount_in_cents("refund A-1042"), None);
        assert_eq!(euros(1_205), "12.05 euros");
    }
}
