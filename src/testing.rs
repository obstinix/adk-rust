//! Test helpers. Enabled with the `testing` feature.
//!
//! [`MockModel`] plays back scripted responses and records every request, so
//! agents can be tested without network access or API keys.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use futures::stream::{self, StreamExt};

use crate::model::{LlmRequest, LlmResponse, LlmResponseStream, Model, StreamAggregator};
use crate::types::{Content, FunctionCall, JsonObject, Part, Role};
use crate::{Error, Result};

type Turn = Vec<Result<LlmResponse>>;

/// A [`Model`] that answers each request with the next scripted turn.
///
/// ```
/// use adkit::model::{LlmRequest, Model};
/// use adkit::testing::MockModel;
/// use adkit::types::Content;
/// use futures::StreamExt;
///
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() -> adkit::Result<()> {
/// let model = MockModel::new("mock").reply_text("Hello!");
/// let mut out = model.generate(LlmRequest::new([Content::user("Hi")]));
/// assert_eq!(out.next().await.unwrap()?.text_content(), "Hello!");
/// assert_eq!(model.requests().len(), 1);
/// # Ok(())
/// # }
/// ```
///
/// Each turn is yielded as scripted, whatever the request's `stream` flag.
/// When the script runs out, `generate` yields
/// [`Error::InvalidResponse`]. Clones share the script and the recording.
#[derive(Clone, Debug)]
pub struct MockModel {
    name: String,
    state: Arc<Mutex<MockState>>,
}

#[derive(Debug, Default)]
struct MockState {
    turns: VecDeque<Turn>,
    requests: Vec<LlmRequest>,
}

impl MockModel {
    /// A model named `name` with an empty script.
    pub fn new(name: impl Into<String>) -> Self {
        MockModel {
            name: name.into(),
            state: Arc::default(),
        }
    }

    fn push(self, turn: Turn) -> Self {
        self.lock().turns.push_back(turn);
        self
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, MockState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Scripts a turn answering with one complete text response.
    pub fn reply_text(self, text: impl Into<String>) -> Self {
        self.push(vec![Ok(LlmResponse::text(text))])
    }

    /// Scripts a turn answering with one complete response.
    pub fn reply(self, response: LlmResponse) -> Self {
        self.push(vec![Ok(response)])
    }

    /// Scripts a turn in which the model calls one function.
    pub fn reply_function_call(self, name: impl Into<String>, args: JsonObject) -> Self {
        let call = FunctionCall::new(name, args);
        self.reply(LlmResponse::from_content(Content::new(
            Role::Model,
            [Part::function_call(call)],
        )))
    }

    /// Scripts a streamed turn: one partial response per chunk, then the
    /// aggregated final response, as a real streaming model produces.
    pub fn reply_streamed_text<I, S>(self, chunks: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut aggregator = StreamAggregator::new();
        let mut turn: Turn = chunks
            .into_iter()
            .map(|c| {
                let fragment = LlmResponse {
                    content: Some(Content::model(c)),
                    ..Default::default()
                };
                Ok(aggregator.process(fragment))
            })
            .collect();
        if let Some(last) = turn.last_mut().and_then(|r| r.as_mut().ok()) {
            last.finish_reason = Some(crate::model::FinishReason::new("STOP"));
            last.turn_complete = true;
        }
        let mut done = aggregator.finish().unwrap_or_default();
        done.finish_reason = Some(crate::model::FinishReason::new("STOP"));
        turn.push(Ok(done));
        self.push(turn)
    }

    /// Scripts a turn that yields exactly these items.
    pub fn reply_items(self, items: Vec<Result<LlmResponse>>) -> Self {
        self.push(items)
    }

    /// Scripts a turn that fails with `error`.
    pub fn reply_error(self, error: Error) -> Self {
        self.push(vec![Err(error)])
    }

    /// Every request received so far, oldest first.
    pub fn requests(&self) -> Vec<LlmRequest> {
        self.lock().requests.clone()
    }

    /// Number of scripted turns not yet used.
    pub fn remaining(&self) -> usize {
        self.lock().turns.len()
    }
}

impl Model for MockModel {
    fn name(&self) -> &str {
        &self.name
    }

    fn generate(&self, req: LlmRequest) -> LlmResponseStream {
        let state = self.state.clone();
        stream::once(async move {
            let mut s = state.lock().unwrap_or_else(PoisonError::into_inner);
            s.requests.push(req);
            let turn = s.turns.pop_front().unwrap_or_else(|| {
                vec![Err(Error::InvalidResponse(
                    "MockModel has no scripted turn left".into(),
                ))]
            });
            stream::iter(turn)
        })
        .flatten()
        .boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn collect(m: &MockModel) -> Vec<Result<LlmResponse>> {
        m.generate(LlmRequest::new([Content::user("q")]))
            .collect()
            .await
    }

    #[tokio::test]
    async fn plays_turns_in_order_and_records_requests() {
        let m = MockModel::new("m")
            .reply_text("one")
            .reply_function_call("f", JsonObject::new());
        let first = collect(&m).await;
        assert_eq!(first[0].as_ref().unwrap().text_content(), "one");
        let second = collect(&m).await;
        let resp = second[0].as_ref().unwrap();
        assert_eq!(
            resp.content
                .as_ref()
                .unwrap()
                .function_calls()
                .next()
                .unwrap()
                .name,
            "f"
        );
        assert_eq!(m.requests().len(), 2);
        assert_eq!(m.remaining(), 0);
        assert!(matches!(
            collect(&m).await[0],
            Err(Error::InvalidResponse(_))
        ));
    }

    #[tokio::test]
    async fn streamed_turn_ends_with_aggregate() {
        let m = MockModel::new("m").reply_streamed_text(["Hel", "lo"]);
        let items: Vec<_> = collect(&m).await.into_iter().map(Result::unwrap).collect();
        assert_eq!(items.len(), 3);
        assert!(items[0].partial && items[1].partial);
        assert!(!items[2].partial);
        assert_eq!(items[2].text_content(), "Hello");
    }

    #[tokio::test]
    async fn nothing_is_consumed_until_polled() {
        let m = MockModel::new("m").reply_text("x");
        let s = m.generate(LlmRequest::new([]));
        assert_eq!(m.requests().len(), 0);
        drop(s);
        assert_eq!(m.remaining(), 1, "a dropped, unpolled stream uses no turn");
    }
}
