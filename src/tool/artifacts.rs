//! [`LoadArtifactsTool`].

use futures::future::BoxFuture;
use serde_json::{Value, json};

use super::memory::append_instruction;
use super::{Tool, ToolContext};
use crate::Result;
use crate::model::{FunctionDeclaration, LlmRequest};
use crate::types::{Blob, Content, JsonObject, Part, PartData, Role};

const NAME: &str = "load_artifacts";

/// Lets the model load the session's artifacts on demand, as ADK's
/// `load_artifacts` does.
///
/// On every model call the tool lists the visible artifacts in the
/// instruction. When the model calls `load_artifacts` with some names, the
/// next model request carries those artifacts' contents right after the
/// function response. The contents are added to that request only, not to
/// the session, so the model has to load them again in later turns.
///
/// Before an artifact is sent, it is made safe for the model: text and
/// text-like data (`text/*`, JSON, CSV, XML) become text; images, audio,
/// video and PDFs are sent as inline data; other binary data is replaced by a
/// short description. Requires an artifact service on the runner.
#[derive(Clone, Copy, Debug, Default)]
pub struct LoadArtifactsTool;

impl LoadArtifactsTool {
    /// The tool.
    pub fn new() -> Self {
        LoadArtifactsTool
    }
}

impl Tool for LoadArtifactsTool {
    fn name(&self) -> &str {
        NAME
    }

    fn declaration(&self) -> FunctionDeclaration {
        FunctionDeclaration::new(
            NAME,
            "Loads artifacts into the session for this request.\n\nNOTE: Call when you need access to artifacts (for example, uploads saved by the\nweb UI).",
        )
        .with_parameters(json!({
            "type": "object",
            "properties": {
                "artifact_names": { "type": "array", "items": { "type": "string" } }
            }
        }))
    }

    fn run(&self, _ctx: ToolContext, args: JsonObject) -> BoxFuture<'_, Result<Value>> {
        let names = match args.get("artifact_names") {
            None => Ok(Vec::new()),
            Some(Value::Array(items)) => items
                .iter()
                .map(|v| v.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
                .ok_or(()),
            Some(_) => Err(()),
        };
        Box::pin(async move {
            Ok(match names {
                Ok(names) => json!({
                    "artifact_names": names,
                    "status": "artifact contents temporarily inserted and removed. to access these artifacts, call load_artifacts tool again.",
                }),
                Err(()) => json!({
                    "error": "'artifact_names' must be a list of strings.",
                    "error_code": "INVALID_ARGUMENTS",
                }),
            })
        })
    }

    fn process_request<'a>(
        &'a self,
        ctx: ToolContext,
        request: &'a mut LlmRequest,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            if ctx.invocation().artifact_service().is_none() {
                return Ok(());
            }
            let available = ctx.list_artifacts().await?;
            if available.is_empty() {
                return Ok(());
            }
            let listing = serde_json::to_string(&available).unwrap_or_default();
            append_instruction(
                request,
                &format!(
                    "You have a list of artifacts:\n  {listing}\n\n  When the user asks questions about any of the artifacts, you should call the\n  `load_artifacts` function to load the artifact. Always call load_artifacts\n  before answering questions related to the artifacts, regardless of whether the\n  artifacts have been loaded before. Do not depend on prior answers about the\n  artifacts."
                ),
            );

            // If the model just called load_artifacts, attach what it asked for.
            let requested: Vec<String> = request
                .contents
                .last()
                .map(|last| {
                    last.function_responses()
                        .filter(|r| r.name == NAME)
                        .filter_map(|r| {
                            r.response
                                .get("artifact_names")
                                .and_then(Value::as_array)
                                .cloned()
                        })
                        .flatten()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            for name in requested {
                let resolved = if available.contains(&name) {
                    name.clone()
                } else if available.contains(&format!("user:{name}")) {
                    format!("user:{name}")
                } else {
                    continue;
                };
                let Some(artifact) = ctx.load_artifact(&resolved, None).await? else {
                    continue;
                };
                request.contents.push(Content::new(
                    Role::User,
                    [
                        Part::text(format!("Artifact {name} is:")),
                        safe_for_model(artifact, &name),
                    ],
                ));
            }
            Ok(())
        })
    }
}

fn is_text_like(mime: &str) -> bool {
    mime.starts_with("text/")
        || matches!(
            mime,
            "application/json"
                | "application/csv"
                | "application/xml"
                | "application/svg+xml"
                | "image/svg+xml"
        )
}

fn is_inline_supported(mime: &str) -> bool {
    (mime.starts_with("image/")
        || mime.starts_with("audio/")
        || mime.starts_with("video/")
        || mime == "application/pdf")
        && !mime.starts_with("image/svg")
        && mime != "image/xml"
}

/// The form of `artifact` to put in a model request.
fn safe_for_model(artifact: Part, name: &str) -> Part {
    let PartData::InlineData(Blob {
        mime_type, data, ..
    }) = &artifact.data
    else {
        return artifact;
    };
    let mime = mime_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    if is_text_like(&mime) {
        return Part::text(String::from_utf8_lossy(data).into_owned());
    }
    if is_inline_supported(&mime) {
        return artifact;
    }
    Part::text(format!(
        "[Artifact {name} has type {mime} ({} bytes), which cannot be shown to the model.]",
        data.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_conversion() {
        let text = safe_for_model(
            Part::inline_data("text/csv; charset=utf-8", b"a,b".to_vec()),
            "t.csv",
        );
        assert_eq!(text.as_text(), Some("a,b"));
        let json = safe_for_model(Part::inline_data("application/json", b"{}".to_vec()), "j");
        assert_eq!(json.as_text(), Some("{}"));
        let png = Part::inline_data("image/png", vec![1, 2]);
        assert_eq!(safe_for_model(png.clone(), "p"), png);
        let svg = safe_for_model(Part::inline_data("image/svg+xml", b"<svg/>".to_vec()), "s");
        assert_eq!(svg.as_text(), Some("<svg/>"));
        let zip = safe_for_model(Part::inline_data("application/zip", vec![0; 10]), "z.zip");
        assert_eq!(
            zip.as_text(),
            Some(
                "[Artifact z.zip has type application/zip (10 bytes), which cannot be shown to the model.]"
            )
        );
        assert_eq!(
            safe_for_model(Part::text("plain"), "x"),
            Part::text("plain")
        );
    }
}
