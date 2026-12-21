//! Event compaction: summarizing old events so long sessions stay within the
//! model's context, as ADK's sliding-window compaction does.
//!
//! With a [`CompactionConfig`] on the [`Runner`](crate::runner::Runner),
//! after each invocation the runner checks whether `interval` new
//! invocations have completed since the last summary. If so, it asks the
//! [`EventsSummarizer`] to summarize those invocations, plus the `overlap`
//! invocations before them, and appends a summary event (author `user`, no
//! content, the summary in
//! [`EventActions::compaction`](crate::session::EventActions::compaction)).
//!
//! The raw events stay in the session. When an LLM agent builds its
//! history, each summary replaces the events it covers and appears as the
//! agent's own earlier message; a summary contained in a later one is
//! ignored.
//!
//! With `interval = 2` and `overlap = 1`, invocations 1–2 are summarized
//! together; invocation 3 alone triggers nothing; after invocation 4 the
//! next summary covers invocations 2–4.
//!
//! A window never ends between a function call and its response: it is cut
//! back to the longest prefix with no call left unanswered. Compaction is
//! best effort: if summarizing fails, the failure is logged with `tracing`
//! and the turn's events are unaffected.
//!
//! Not yet supported: ADK's token-threshold trigger, its check that a new
//! summary would actually be shorter than what it replaces, and recovery of
//! long-running tool calls whose response arrives after compaction.

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::Arc;

use futures::StreamExt;
use futures::future::BoxFuture;

use crate::model::{LlmRequest, Model, UsageMetadata};
use crate::platform::{Platform, Timestamp};
use crate::session::{Event, EventCompaction};
use crate::types::{Content, PartData, Role};
use crate::{Error, Result};

/// A summary returned by an [`EventsSummarizer`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Summary {
    /// The summary text (or other content).
    pub content: Content,
    /// Tokens spent producing it, if known.
    pub usage_metadata: Option<UsageMetadata>,
}

impl Summary {
    /// A summary with the given content.
    pub fn new(content: Content) -> Self {
        Summary {
            content,
            usage_metadata: None,
        }
    }
}

/// Turns a run of events into a summary.
pub trait EventsSummarizer: Send + Sync + 'static {
    /// Summarizes `events`, or returns `Ok(None)` to skip this compaction.
    fn summarize<'a>(&'a self, events: &'a [Event]) -> BoxFuture<'a, Result<Option<Summary>>>;
}

/// The prompt ADK Python's `LlmEventSummarizer` uses.
const DEFAULT_PROMPT: &str = "The following is a conversation history between a user and an AI agent. It may or may not start from a compacted history. Please identify and reiterate the user request, summarize the context so far, focusing on key decisions made and information obtained, as well as any unresolved questions or tasks. CRITICAL INSTRUCTIONS: 1. Explicitly identify and state the primary language used by the user at the top of your summary (e.g., \"Conversation Language: English\"). 2. If the agent called any tools, accurately list the exact tool names used to maintain tool grounding. The rest of the summary should be concise and capture the essence of the interaction.\n\n{conversation_history}";

/// The most characters of one tool call's arguments or result shown to the
/// summarizer.
const MAX_TOOL_CHARS: usize = 2000;

/// Summarizes events with a language model, using ADK's summarization
/// prompt by default.
#[derive(Clone)]
pub struct LlmEventSummarizer {
    model: Arc<dyn Model>,
    prompt_template: String,
}

impl std::fmt::Debug for LlmEventSummarizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LlmEventSummarizer")
            .field("model", &self.model.name())
            .finish_non_exhaustive()
    }
}

impl LlmEventSummarizer {
    /// A summarizer using `model`.
    pub fn new(model: impl Model) -> Self {
        Self::shared(Arc::new(model))
    }

    /// A summarizer using a shared model.
    pub fn shared(model: Arc<dyn Model>) -> Self {
        LlmEventSummarizer {
            model,
            prompt_template: DEFAULT_PROMPT.into(),
        }
    }

    /// Replaces the prompt. `{conversation_history}` is replaced with the
    /// formatted events; fails if the template does not contain it.
    pub fn with_prompt_template(mut self, template: impl Into<String>) -> Result<Self> {
        let template = template.into();
        if !template.contains("{conversation_history}") {
            return Err(Error::InvalidArgument(
                "the summarizer prompt must contain {conversation_history}".into(),
            ));
        }
        self.prompt_template = template;
        Ok(self)
    }

    /// The events as prompt text: one line per message, thought, tool call
    /// and tool result (tool payloads truncated).
    fn format(events: &[Event]) -> String {
        let mut lines = Vec::new();
        for event in events {
            let Some(content) = &event.content else {
                continue;
            };
            let author = &event.author;
            for part in &content.parts {
                match &part.data {
                    PartData::Text(t) if t.is_empty() => {}
                    PartData::Text(t) if part.thought => {
                        lines.push(format!("{author} (thought): {t}"))
                    }
                    PartData::Text(t) => lines.push(format!("{author}: {t}")),
                    PartData::FunctionCall(fc) => lines.push(format!(
                        "{author} called tool: {}({})",
                        fc.name,
                        truncate(&serde_json::Value::Object(fc.args.clone()).to_string())
                    )),
                    PartData::FunctionResponse(fr) => lines.push(format!(
                        "Tool response from {}: {}",
                        fr.name,
                        truncate(&serde_json::Value::Object(fr.response.clone()).to_string())
                    )),
                    _ => {}
                }
            }
        }
        lines.join("\n")
    }
}

fn truncate(text: &str) -> String {
    let count = text.chars().count();
    if count <= MAX_TOOL_CHARS {
        return text.to_owned();
    }
    let kept: String = text.chars().take(MAX_TOOL_CHARS).collect();
    format!("{kept}... [truncated {} chars]", count - MAX_TOOL_CHARS)
}

impl EventsSummarizer for LlmEventSummarizer {
    fn summarize<'a>(&'a self, events: &'a [Event]) -> BoxFuture<'a, Result<Option<Summary>>> {
        Box::pin(async move {
            let prompt = self
                .prompt_template
                .replace("{conversation_history}", &Self::format(events));
            let mut responses = self
                .model
                .generate(LlmRequest::new([Content::user(prompt)]));
            while let Some(response) = responses.next().await {
                let response = response?;
                if response.partial {
                    continue;
                }
                if let Some(code) = response.error_code {
                    return Err(Error::ModelError {
                        code,
                        message: response.error_message,
                    });
                }
                let Some(mut content) = response.content.filter(|c| !c.parts.is_empty()) else {
                    return Ok(None);
                };
                content.role = Some(Role::Model);
                return Ok(Some(Summary {
                    content,
                    usage_metadata: response.usage_metadata,
                }));
            }
            Ok(None)
        })
    }
}

/// When and how the runner compacts a session.
///
/// ```
/// # #[cfg(feature = "testing")]
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() -> adkit::Result<()> {
/// use adkit::agent::LlmAgent;
/// use adkit::compaction::{CompactionConfig, LlmEventSummarizer};
/// use adkit::runner::Runner;
/// # use adkit::testing::MockModel;
///
/// # let (model, small_model) = (MockModel::new("a"), MockModel::new("b"));
/// // Every 10 turns, summarize them together with the 2 turns before.
/// let compaction = CompactionConfig::new(10, 2, LlmEventSummarizer::new(small_model))?;
/// let agent = LlmAgent::builder("assistant").model(model).build()?;
/// let runner = Runner::builder("app", agent).compaction(compaction).build()?;
/// # Ok(())
/// # }
/// # #[cfg(not(feature = "testing"))]
/// # fn main() {}
/// ```
#[derive(Clone)]
pub struct CompactionConfig {
    interval: usize,
    overlap: usize,
    summarizer: Arc<dyn EventsSummarizer>,
}

impl std::fmt::Debug for CompactionConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompactionConfig")
            .field("interval", &self.interval)
            .field("overlap", &self.overlap)
            .finish_non_exhaustive()
    }
}

impl CompactionConfig {
    /// Summarize after every `interval` new invocations, including the
    /// `overlap` invocations before them for continuity. Fails if
    /// `interval` is 0.
    pub fn new(interval: usize, overlap: usize, summarizer: impl EventsSummarizer) -> Result<Self> {
        if interval == 0 {
            return Err(Error::InvalidArgument(
                "the compaction interval must be at least 1".into(),
            ));
        }
        Ok(CompactionConfig {
            interval,
            overlap,
            summarizer: Arc::new(summarizer),
        })
    }

    /// Summarizes the next window of `events`, if one is due, and returns
    /// the summary event to append.
    pub(crate) async fn compact(
        &self,
        events: &[Event],
        platform: &Platform,
    ) -> Result<Option<Event>> {
        let window = window(events, self.interval, self.overlap);
        let (Some(first), Some(last)) = (window.first(), window.last()) else {
            return Ok(None);
        };
        let (start, end) = (first.timestamp, last.timestamp);
        let Some(summary) = self.summarizer.summarize(&window).await? else {
            return Ok(None);
        };
        let mut event = Event::new(platform, platform.new_id(), "user");
        event.actions.compaction = Some(EventCompaction::new(start, end, summary.content));
        event.usage_metadata = summary.usage_metadata;
        Ok(Some(event))
    }
}

/// The events to summarize next: empty unless `interval` invocations have
/// completed since the last summary. Port of ADK Python's sliding window.
pub(crate) fn window(events: &[Event], interval: usize, overlap: usize) -> Vec<Event> {
    let last_end = events
        .iter()
        .rev()
        .find_map(|e| e.actions.compaction.as_ref())
        .map_or(Timestamp::from_secs_f64(f64::NEG_INFINITY), |c| {
            c.end_timestamp
        });

    // Invocations in first-seen order, with their latest timestamps.
    let mut invocations: Vec<(&str, Timestamp)> = Vec::new();
    for e in events
        .iter()
        .filter(|e| e.actions.compaction.is_none() && !e.invocation_id.is_empty())
    {
        match invocations
            .iter_mut()
            .find(|(id, _)| *id == e.invocation_id)
        {
            Some((_, latest)) if e.timestamp > *latest => *latest = e.timestamp,
            Some(_) => {}
            None => invocations.push((&e.invocation_id, e.timestamp)),
        }
    }
    let new: Vec<usize> = (0..invocations.len())
        .filter(|&i| invocations[i].1 > last_end)
        .collect();
    if new.len() < interval {
        return Vec::new();
    }
    let start_inv = invocations[new[0].saturating_sub(overlap)].0;
    let end_inv = invocations[*new.last().expect("new is not empty")].0;
    let (Some(first), Some(last)) = (
        events.iter().position(|e| e.invocation_id == start_inv),
        events.iter().rposition(|e| e.invocation_id == end_inv),
    ) else {
        return Vec::new();
    };
    if first > last {
        return Vec::new();
    }
    let candidates: Vec<Event> = events[first..=last]
        .iter()
        .filter(|e| e.actions.compaction.is_none() && !e.partial)
        .cloned()
        .collect();
    let safe = self_contained_len(&candidates);
    candidates.into_iter().take(safe).collect()
}

/// The length of the longest prefix of `events` that leaves no function
/// call without its response. A call that was cut short, with the user
/// already on to something else, will never have one and does not count; a
/// long-running call may still get one.
fn self_contained_len(events: &[Event]) -> usize {
    let mut open: HashSet<&str> = HashSet::new();
    let mut waiting: HashSet<&str> = HashSet::new();
    let mut safe = 0;
    for (i, e) in events.iter().enumerate() {
        if e.author == "user" && e.function_responses().next().is_none() {
            open.retain(|id| waiting.contains(id));
        }
        waiting.extend(e.long_running_tool_ids.iter().map(String::as_str));
        if let Some(content) = &e.content {
            for r in content.function_responses() {
                if let Some(id) = &r.id {
                    open.remove(id.as_str());
                }
            }
            for c in content.function_calls() {
                if let Some(id) = &c.id {
                    open.insert(id.as_str());
                }
            }
        }
        // The response so far only stands in for the user's answer.
        for id in e.actions.requested_tool_confirmations.keys() {
            open.insert(id);
            waiting.insert(id);
        }
        if open.is_empty() {
            safe = i + 1;
        }
    }
    safe
}

/// `events` with summaries applied: each kept summary becomes a message from
/// `agent_name` at its end timestamp, and raw events inside any kept
/// summary's range are dropped. A summary whose range is contained in
/// another's is dropped too. Port of ADK Python's
/// `_process_compaction_events`.
pub(crate) fn apply<'a>(events: &'a [Event], agent_name: &str) -> Vec<Cow<'a, Event>> {
    if events.iter().all(|e| e.actions.compaction.is_none()) {
        return events.iter().map(Cow::Borrowed).collect();
    }
    // (index, start, end) of every summary, then keep those not contained
    // in another (identical ranges keep the latest).
    let mut ranges: Vec<(usize, f64, f64)> = events
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let c = e.actions.compaction.as_ref()?;
            Some((
                i,
                c.start_timestamp.as_secs_f64(),
                c.end_timestamp.as_secs_f64(),
            ))
        })
        .collect();
    ranges.sort_by(|a, b| {
        a.1.total_cmp(&b.1)
            .then(b.2.total_cmp(&a.2))
            .then(b.0.cmp(&a.0))
    });
    let mut kept = HashSet::new();
    let mut max_end = f64::NEG_INFINITY;
    for (i, _, end) in &ranges {
        if *end > max_end {
            kept.insert(*i);
            max_end = *end;
        }
    }
    let mut coverage: Vec<(f64, f64)> = Vec::new();
    let mut spans: Vec<(f64, f64)> = ranges
        .iter()
        .filter(|(i, s, e)| kept.contains(i) && s <= e)
        .map(|(_, s, e)| (*s, *e))
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (s, e) in spans {
        match coverage.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => coverage.push((s, e)),
        }
    }
    let covered = |t: f64| coverage.iter().any(|(s, e)| *s <= t && t <= *e);

    let mut items: Vec<(f64, usize, Cow<'a, Event>)> = Vec::new();
    for (i, e) in events.iter().enumerate() {
        match &e.actions.compaction {
            Some(c) if kept.contains(&i) => {
                let mut summary = e.clone();
                summary.author = if agent_name.is_empty() {
                    "model".into()
                } else {
                    agent_name.into()
                };
                summary.timestamp = c.end_timestamp;
                summary.content = Some(c.compacted_content.clone());
                summary.actions = Default::default();
                items.push((c.end_timestamp.as_secs_f64(), i, Cow::Owned(summary)));
            }
            Some(_) => {}
            None if covered(e.timestamp.as_secs_f64()) => {}
            None => items.push((e.timestamp.as_secs_f64(), i, Cow::Borrowed(e))),
        }
    }
    items.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    items.into_iter().map(|(_, _, e)| e).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{FunctionCall, FunctionResponse, Part};
    use serde_json::Map;

    fn at(t: f64, inv: &str, author: &str, text: &str) -> Event {
        let mut e =
            Event::new(&Platform::system(), inv, author).with_content(if author == "user" {
                Content::user(text)
            } else {
                Content::model(text)
            });
        e.timestamp = Timestamp::from_secs_f64(t);
        e
    }

    fn summary(t: f64, start: f64, end: f64, text: &str) -> Event {
        let mut e = Event::new(&Platform::system(), "c", "user");
        e.timestamp = Timestamp::from_secs_f64(t);
        e.actions.compaction = Some(EventCompaction::new(
            Timestamp::from_secs_f64(start),
            Timestamp::from_secs_f64(end),
            Content::model(text),
        ));
        e
    }

    fn texts<E: std::borrow::Borrow<Event>>(events: &[E]) -> Vec<String> {
        events
            .iter()
            .map(|e| {
                e.borrow()
                    .content
                    .as_ref()
                    .map(Content::text)
                    .unwrap_or_default()
            })
            .collect()
    }

    /// Two events per invocation: user at 10*n, agent at 10*n+1.
    fn invocations(n: usize) -> Vec<Event> {
        (1..=n)
            .flat_map(|i| {
                let t = 10.0 * i as f64;
                let inv = format!("i{i}");
                [
                    at(t, &inv, "user", &format!("q{i}")),
                    at(t + 1.0, &inv, "a", &format!("r{i}")),
                ]
            })
            .collect()
    }

    #[test]
    fn window_follows_the_adk_example() {
        // interval 2, overlap 1.
        let mut events = invocations(1);
        assert!(
            window(&events, 2, 1).is_empty(),
            "one invocation is not enough"
        );
        events = invocations(2);
        assert_eq!(texts(&window(&events, 2, 1)), ["q1", "r1", "q2", "r2"]);
        // Summarized 1-2 (ends at 21); invocation 3 alone triggers nothing.
        events.push(summary(22.0, 10.0, 21.0, "s12"));
        events.extend(invocations(3).split_off(4));
        assert!(window(&events, 2, 1).is_empty());
        // After invocation 4 the window is 2..=4 (overlap of one).
        events.extend(invocations(4).split_off(6));
        assert_eq!(
            texts(&window(&events, 2, 1)),
            ["q2", "r2", "q3", "r3", "q4", "r4"]
        );
    }

    #[test]
    fn window_never_splits_a_call_from_its_response() {
        let mut events = invocations(1);
        let mut call = at(15.0, "i1", "a", "");
        call.content = Some(Content::new(
            Role::Model,
            [Part::function_call(
                FunctionCall::new("f", Map::new()).with_id("c1"),
            )],
        ));
        events.insert(2, call);
        // The response never arrived: the window stops before the call.
        let w = window(&events, 1, 0);
        assert_eq!(texts(&w), ["q1", "r1"]);

        let mut response = at(16.0, "i1", "user", "");
        response.content = Some(Content::new(
            Role::User,
            [Part::function_response(
                FunctionResponse::new("f", Map::new()).with_id("c1"),
            )],
        ));
        events.insert(3, response);
        assert_eq!(window(&events, 1, 0).len(), 4);
    }

    #[test]
    fn a_window_ends_before_a_call_that_waits_for_the_user() {
        let with_id = |part: fn(&str) -> Part, role| Content::new(role, [part("c1")]);
        let call = |id: &str| Part::function_call(FunctionCall::new("f", Map::new()).with_id(id));
        let answer =
            |id: &str| Part::function_response(FunctionResponse::new("f", Map::new()).with_id(id));

        let mut events = invocations(3);
        events[1].content = Some(with_id(call, Role::Model));
        assert_eq!(
            self_contained_len(&events),
            6,
            "cut short: nobody answers it"
        );

        events[1].long_running_tool_ids.insert("c1".into());
        assert_eq!(
            self_contained_len(&events),
            1,
            "a long-running call may be answered"
        );

        events[1].long_running_tool_ids.clear();
        let mut placeholder = at(11.5, "i1", "agent", "");
        placeholder.content = Some(with_id(answer, Role::User));
        placeholder
            .actions
            .requested_tool_confirmations
            .insert("c1".into(), crate::tool::ToolConfirmation::default());
        events.insert(2, placeholder);
        assert_eq!(self_contained_len(&events), 1, "the user has not decided");

        let mut result = at(32.0, "i3", "agent", "");
        result.content = Some(with_id(answer, Role::User));
        events.push(result);
        assert_eq!(self_contained_len(&events), 8);
    }

    #[test]
    fn apply_replaces_covered_events_and_drops_contained_summaries() {
        let mut events = invocations(4);
        events.insert(4, summary(22.0, 10.0, 21.0, "s12"));
        events.push(summary(42.0, 20.0, 41.0, "s24"));
        let out = apply(&events, "agent");
        // s12 covers 10-21, s24 covers 20-41: they overlap partially, so
        // both are kept; every raw event from 10 to 41 is dropped.
        assert_eq!(texts(&out), ["s12", "s24"]);
        assert!(out.iter().all(|e| e.author == "agent"));

        let mut nested = invocations(3);
        nested.push(summary(22.0, 20.0, 21.0, "inner"));
        nested.push(summary(32.0, 10.0, 31.0, "outer"));
        nested.extend(invocations(4).split_off(6));
        assert_eq!(texts(&apply(&nested, "agent")), ["outer", "q4", "r4"]);
    }

    #[test]
    fn apply_without_summaries_is_identity() {
        let events = invocations(2);
        let out = apply(&events, "a");
        assert!(out.iter().all(|e| matches!(e, Cow::Borrowed(_))));
        assert_eq!(out.len(), events.len());
    }

    #[test]
    fn summarizer_prompt_formats_tools_and_truncates() {
        let mut args = Map::new();
        args.insert("q".into(), serde_json::json!("x".repeat(3000)));
        let mut e = at(1.0, "i", "agent", "");
        e.content = Some(Content::new(
            Role::Model,
            [
                Part::text("hello"),
                Part::function_call(FunctionCall::new("search", args)),
            ],
        ));
        let text = LlmEventSummarizer::format(&[e]);
        assert!(
            text.starts_with("agent: hello\nagent called tool: search("),
            "{text}"
        );
        assert!(text.contains("[truncated"), "{text}");
    }
}
