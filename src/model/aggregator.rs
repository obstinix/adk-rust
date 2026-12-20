//! Turns streaming fragments into the final aggregated response.

use super::{FinishReason, LlmResponse, UsageMetadata};
use crate::types::{Content, Part, PartData, Role};

/// Builds the final response of a streamed generation from its fragments.
///
/// Feed each fragment to [`process`](Self::process), which marks it partial
/// and returns it for the caller to yield; then call
/// [`finish`](Self::finish) for the final response. Consecutive text parts
/// with the same `thought` flag are merged; function calls and other parts
/// are kept in order. A thought signature seen on an earlier part is
/// attached to the next function call that has none, as ADK does.
///
/// Model providers use this to meet the [`Model`](super::Model) streaming
/// contract.
#[derive(Debug, Default)]
pub struct StreamAggregator {
    seen_any: bool,
    sequence: Vec<Part>,
    text: String,
    text_is_thought: bool,
    text_signature: Option<Vec<u8>>,
    pending_signature: Option<Vec<u8>>,
    finish_reason: Option<FinishReason>,
    usage: Option<UsageMetadata>,
    model_version: Option<String>,
    error_code: Option<String>,
    error_message: Option<String>,
}

impl StreamAggregator {
    /// An empty aggregator.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a fragment and returns it marked `partial`.
    pub fn process(&mut self, mut fragment: LlmResponse) -> LlmResponse {
        self.seen_any = true;
        if fragment.usage_metadata.is_some() {
            self.usage.clone_from(&fragment.usage_metadata);
        }
        if fragment.finish_reason.is_some() {
            self.finish_reason.clone_from(&fragment.finish_reason);
        }
        if fragment.model_version.is_some() {
            self.model_version.clone_from(&fragment.model_version);
        }
        self.error_code.clone_from(&fragment.error_code);
        self.error_message.clone_from(&fragment.error_message);

        if let Some(content) = &fragment.content {
            for part in &content.parts {
                self.add_part(part.clone());
            }
        }
        fragment.partial = true;
        fragment
    }

    fn add_part(&mut self, mut part: Part) {
        if part.thought_signature.is_some() {
            self.pending_signature.clone_from(&part.thought_signature);
        }
        match &part.data {
            PartData::Text(t) => {
                if t.is_empty() && part.thought_signature.is_none() {
                    return;
                }
                if !self.text.is_empty() && part.thought != self.text_is_thought {
                    self.flush_text();
                }
                if self.text.is_empty() {
                    self.text_is_thought = part.thought;
                }
                self.text.push_str(t);
                if self.text_signature.is_none() {
                    self.text_signature = part.thought_signature;
                }
            }
            PartData::FunctionCall(_) => {
                self.flush_text();
                if part.thought_signature.is_none() {
                    part.thought_signature = self.pending_signature.take();
                } else {
                    self.pending_signature = None;
                }
                self.sequence.push(part);
            }
            _ => {
                self.flush_text();
                self.sequence.push(part);
            }
        }
    }

    fn flush_text(&mut self) {
        if self.text.is_empty() && self.text_signature.is_none() {
            return;
        }
        let mut part = Part::text(std::mem::take(&mut self.text));
        part.thought = std::mem::take(&mut self.text_is_thought);
        part.thought_signature = self.text_signature.take();
        self.sequence.push(part);
    }

    /// The final aggregated response, or `None` if no fragment was seen.
    ///
    /// Error fields of the last fragment are kept unless the stream finished
    /// with [`FinishReason::STOP`].
    pub fn finish(mut self) -> Option<LlmResponse> {
        if !self.seen_any {
            return None;
        }
        self.flush_text();
        let stopped = self
            .finish_reason
            .as_ref()
            .is_some_and(FinishReason::is_stop);
        Some(LlmResponse {
            content: Some(Content::new(Role::Model, self.sequence)),
            partial: false,
            turn_complete: true,
            finish_reason: self.finish_reason,
            error_code: if stopped { None } else { self.error_code },
            error_message: if stopped { None } else { self.error_message },
            usage_metadata: self.usage,
            model_version: self.model_version,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{FunctionCall, JsonObject};

    fn frag(parts: Vec<Part>) -> LlmResponse {
        LlmResponse {
            content: Some(Content::new(Role::Model, parts)),
            ..Default::default()
        }
    }

    fn thought(t: &str) -> Part {
        let mut p = Part::text(t);
        p.thought = true;
        p
    }

    #[test]
    fn empty_stream_has_no_final() {
        assert!(StreamAggregator::new().finish().is_none());
    }

    #[test]
    fn merges_text_and_marks_fragments_partial() {
        let mut a = StreamAggregator::new();
        let f1 = a.process(frag(vec![Part::text("Hel")]));
        let mut last = frag(vec![Part::text("lo")]);
        last.finish_reason = Some(FinishReason::new("STOP"));
        last.usage_metadata = Some(UsageMetadata {
            total_token_count: Some(5),
            ..Default::default()
        });
        last.model_version = Some("v1".into());
        let f2 = a.process(last);
        assert!(f1.partial && f2.partial);

        let done = a.finish().unwrap();
        assert!(!done.partial);
        assert!(done.turn_complete);
        assert_eq!(
            done.content.as_ref().unwrap().parts,
            vec![Part::text("Hello")]
        );
        assert_eq!(done.finish_reason.unwrap().as_str(), "STOP");
        assert_eq!(done.usage_metadata.unwrap().total_token_count, Some(5));
        assert_eq!(done.model_version.as_deref(), Some("v1"));
    }

    #[test]
    fn keeps_thoughts_separate_and_calls_in_order() {
        let mut a = StreamAggregator::new();
        a.process(frag(vec![thought("plan "), thought("more")]));
        a.process(frag(vec![Part::text("answer ")]));
        a.process(frag(vec![
            Part::function_call(FunctionCall::new("f", JsonObject::new())),
            Part::text("after"),
        ]));
        let done = a.finish().unwrap();
        let parts = done.content.unwrap().parts;
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[0], thought("plan more"));
        assert_eq!(parts[1], Part::text("answer "));
        assert!(matches!(parts[2].data, PartData::FunctionCall(_)));
        assert_eq!(parts[3], Part::text("after"));
    }

    #[test]
    fn carries_thought_signature_to_next_function_call() {
        let mut a = StreamAggregator::new();
        let mut signed = thought("thinking");
        signed.thought_signature = Some(vec![1, 2]);
        a.process(frag(vec![signed]));
        a.process(frag(vec![Part::function_call(FunctionCall::new(
            "f",
            JsonObject::new(),
        ))]));
        let parts = a.finish().unwrap().content.unwrap().parts;
        assert_eq!(parts[0].thought_signature, Some(vec![1, 2]));
        assert_eq!(parts[1].thought_signature, Some(vec![1, 2]));
    }

    #[test]
    fn signature_only_text_part_is_kept() {
        let mut a = StreamAggregator::new();
        let mut p = Part::text("");
        p.thought_signature = Some(vec![7]);
        a.process(frag(vec![Part::text("hi"), p]));
        let parts = a.finish().unwrap().content.unwrap().parts;
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].as_text(), Some("hi"));
        assert_eq!(parts[0].thought_signature, Some(vec![7]));
    }

    #[test]
    fn error_kept_unless_stopped() {
        let mut a = StreamAggregator::new();
        let mut f = frag(vec![Part::text("partial answer")]);
        f.finish_reason = Some(FinishReason::new("SAFETY"));
        f.error_code = Some("SAFETY".into());
        a.process(f);
        let done = a.finish().unwrap();
        assert_eq!(done.error_code.as_deref(), Some("SAFETY"));

        let mut b = StreamAggregator::new();
        let mut f = frag(vec![Part::text("ok")]);
        f.finish_reason = Some(FinishReason::new("STOP"));
        f.error_code = Some("IGNORED".into());
        b.process(f);
        assert!(b.finish().unwrap().error_code.is_none());
    }
}
