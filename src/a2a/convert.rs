//! Conversion between [`Content`] parts and A2A parts, using ADK's
//! metadata keys so ADK agents in other languages read them the same way.

use std::collections::{BTreeSet, HashMap};

use ::a2a::{Part as A2aPart, PartContent};
use serde_json::Value;

use crate::types::{Blob, Content, FileData, Part, PartData, Role};

/// Prefix of ADK's metadata keys on A2A objects.
pub(crate) fn meta_key(key: &str) -> String {
    format!("adk_{key}")
}

const TYPE: &str = "adk_type";
const LONG_RUNNING: &str = "adk_is_long_running";
const THOUGHT: &str = "adk_thought";

const FUNCTION_CALL: &str = "function_call";
const FUNCTION_RESPONSE: &str = "function_response";
const EXECUTABLE_CODE: &str = "executable_code";
const CODE_EXECUTION_RESULT: &str = "code_execution_result";

fn with_meta(mut part: A2aPart, entries: &[(&str, Value)]) -> A2aPart {
    let meta = part.metadata.get_or_insert_with(HashMap::new);
    for (k, v) in entries {
        meta.insert((*k).to_owned(), v.clone());
    }
    part
}

fn data_part<T: serde::Serialize>(kind: &str, value: &T) -> A2aPart {
    let data = serde_json::to_value(value).unwrap_or(Value::Null);
    with_meta(A2aPart::data(data), &[(TYPE, Value::String(kind.into()))])
}

/// One of our parts as an A2A part. Function calls whose ids are in
/// `long_running` are marked `adk_is_long_running`.
pub(crate) fn to_a2a_part(part: &Part, long_running: &BTreeSet<String>) -> A2aPart {
    match &part.data {
        PartData::Text(text) => {
            let p = A2aPart::text(text.clone());
            if part.thought {
                with_meta(p, &[(THOUGHT, Value::Bool(true))])
            } else {
                p
            }
        }
        PartData::InlineData(blob) => {
            let mut p = A2aPart::raw(blob.data.clone()).with_media_type(blob.mime_type.clone());
            p.filename.clone_from(&blob.display_name);
            p
        }
        PartData::FileData(file) => {
            let mut p = A2aPart::url(file.file_uri.clone());
            p.media_type.clone_from(&file.mime_type);
            p.filename.clone_from(&file.display_name);
            p
        }
        PartData::FunctionCall(call) => {
            let is_long_running = call.id.as_ref().is_some_and(|id| long_running.contains(id));
            with_meta(
                data_part(FUNCTION_CALL, call),
                &[(LONG_RUNNING, Value::Bool(is_long_running))],
            )
        }
        PartData::FunctionResponse(response) => data_part(FUNCTION_RESPONSE, response),
        PartData::ExecutableCode(code) => data_part(EXECUTABLE_CODE, code),
        PartData::CodeExecutionResult(result) => data_part(CODE_EXECUTION_RESULT, result),
    }
}

/// The A2A parts of `content`.
pub(crate) fn to_a2a_parts(content: &Content, long_running: &BTreeSet<String>) -> Vec<A2aPart> {
    content
        .parts
        .iter()
        .map(|p| to_a2a_part(p, long_running))
        .collect()
}

fn meta_str<'a>(part: &'a A2aPart, key: &str) -> Option<&'a Value> {
    part.metadata.as_ref().and_then(|m| m.get(key))
}

/// An A2A part as one of ours. A data part without an ADK type becomes a
/// text part holding its JSON.
pub(crate) fn from_a2a_part(part: &A2aPart) -> Part {
    match &part.content {
        PartContent::Text(text) => {
            let mut p = Part::text(text.clone());
            p.thought = meta_str(part, THOUGHT)
                .and_then(Value::as_bool)
                .unwrap_or(false);
            p
        }
        PartContent::Raw(bytes) => Part::new(PartData::InlineData(Blob {
            mime_type: part
                .media_type
                .clone()
                .unwrap_or_else(|| "application/octet-stream".into()),
            data: bytes.clone(),
            display_name: part.filename.clone(),
        })),
        PartContent::Url(url) => Part::new(PartData::FileData(FileData {
            file_uri: url.clone(),
            mime_type: part.media_type.clone(),
            display_name: part.filename.clone(),
        })),
        PartContent::Data(value) => {
            let kind = meta_str(part, TYPE).and_then(Value::as_str);
            let typed = match kind {
                Some(FUNCTION_CALL) => serde_json::from_value(value.clone())
                    .ok()
                    .map(PartData::FunctionCall),
                Some(FUNCTION_RESPONSE) => serde_json::from_value(value.clone())
                    .ok()
                    .map(PartData::FunctionResponse),
                Some(EXECUTABLE_CODE) => serde_json::from_value(value.clone())
                    .ok()
                    .map(PartData::ExecutableCode),
                Some(CODE_EXECUTION_RESULT) => serde_json::from_value(value.clone())
                    .ok()
                    .map(PartData::CodeExecutionResult),
                _ => None,
            };
            match typed {
                Some(data) => Part::new(data),
                None => Part::text(value.to_string()),
            }
        }
    }
}

/// The function call ids marked long-running in `parts`.
pub(crate) fn long_running_ids(parts: &[A2aPart]) -> BTreeSet<String> {
    parts
        .iter()
        .filter(|p| meta_str(p, LONG_RUNNING).and_then(Value::as_bool) == Some(true))
        .filter_map(|p| match from_a2a_part(p).data {
            PartData::FunctionCall(call) => call.id,
            _ => None,
        })
        .collect()
}

/// A2A parts as content with `role`.
pub(crate) fn to_content(parts: &[A2aPart], role: Role) -> Content {
    Content::new(role, parts.iter().map(from_a2a_part))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{FunctionCall, FunctionResponse};
    use serde_json::json;

    #[test]
    fn parts_round_trip() {
        let mut thought = Part::text("hmm");
        thought.thought = true;
        let call =
            FunctionCall::new("f", json!({"x": 1}).as_object().unwrap().clone()).with_id("c1");
        let other = FunctionCall::new("g", Default::default()).with_id("c2");
        let parts = vec![
            Part::text("hi"),
            thought,
            Part::inline_data("image/png", vec![1, 2, 3]),
            Part::new(PartData::FileData(FileData {
                file_uri: "gs://b/o".into(),
                mime_type: Some("text/plain".into()),
                display_name: Some("o.txt".into()),
            })),
            Part::function_call(call),
            Part::function_call(other),
            Part::function_response(
                FunctionResponse::new("f", json!({"ok": true}).as_object().unwrap().clone())
                    .with_id("c1"),
            ),
        ];
        let content = Content::new(Role::Model, parts.clone());
        let long_running: BTreeSet<String> = ["c1".to_owned()].into();
        let a2a_parts = to_a2a_parts(&content, &long_running);

        // ADK's metadata on the wire.
        let call_json = serde_json::to_value(&a2a_parts[4]).unwrap();
        assert_eq!(call_json["metadata"]["adk_type"], "function_call");
        assert_eq!(call_json["metadata"]["adk_is_long_running"], true);
        assert_eq!(call_json["data"]["name"], "f");
        assert_eq!(
            serde_json::to_value(&a2a_parts[5]).unwrap()["metadata"]["adk_is_long_running"],
            false
        );
        assert_eq!(
            serde_json::to_value(&a2a_parts[1]).unwrap()["metadata"]["adk_thought"],
            true
        );
        assert_eq!(long_running_ids(&a2a_parts), long_running);

        assert_eq!(to_content(&a2a_parts, Role::Model), content);
    }

    #[test]
    fn untyped_data_becomes_json_text() {
        let part = A2aPart::data(json!({"a": [1, 2]}));
        assert_eq!(from_a2a_part(&part), Part::text(r#"{"a":[1,2]}"#));
        let raw = A2aPart::raw(vec![9]);
        match from_a2a_part(&raw).data {
            PartData::InlineData(b) => assert_eq!(b.mime_type, "application/octet-stream"),
            other => panic!("{other:?}"),
        }
    }
}
