//! `{placeholder}` substitution in instruction templates.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::{Error, Result};

/// Replaces `{key}` placeholders with session state values, following ADK's
/// rules:
///
/// - A placeholder is one or more `{`, text without braces, one or more `}`.
///   The name is the text between them, trimmed.
/// - `{key?}` is optional: a missing key becomes an empty string. A missing
///   required key is an error.
/// - Only valid state names are replaced: an identifier, optionally prefixed
///   with `app:`, `user:` or `temp:`. Anything else (e.g. `{ "json": 1 }`) is
///   left unchanged.
/// - String values are inserted as is, `null` as an empty string, and other
///   values as compact JSON (ADK Python uses Python's `str()` here, so
///   booleans render as `true` rather than `True`).
pub(crate) fn render(
    template: &str,
    state: &BTreeMap<String, Value>,
    agent_name: &str,
) -> Result<String> {
    if !template.contains('{') {
        return Ok(template.to_owned());
    }
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let candidate = &rest[start..];
        match placeholder_len(candidate) {
            Some(len) => {
                let raw = &candidate[..len];
                out.push_str(&substitute(raw, state, agent_name)?);
                rest = &candidate[len..];
            }
            None => {
                out.push('{');
                rest = &candidate[1..];
            }
        }
    }
    out.push_str(rest);
    Ok(out)
}

/// Length of the placeholder at the start of `s` (which starts with `{`).
fn placeholder_len(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i] == b'{' {
        i += 1;
    }
    while i < bytes.len() && bytes[i] != b'{' && bytes[i] != b'}' {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b'}' {
        return None;
    }
    while i < bytes.len() && bytes[i] == b'}' {
        i += 1;
    }
    Some(i)
}

fn substitute(raw: &str, state: &BTreeMap<String, Value>, agent_name: &str) -> Result<String> {
    let name = raw.trim_start_matches('{').trim_end_matches('}').trim();
    let (name, optional) = match name.strip_suffix('?') {
        Some(n) => (n, true),
        None => (name, false),
    };
    if name.starts_with("artifact.") {
        return Err(Error::Configuration(format!(
            "instruction of agent '{agent_name}' references {{{name}}}, but artifacts are not supported yet"
        )));
    }
    if !is_valid_state_name(name) {
        return Ok(raw.to_owned());
    }
    match state.get(name) {
        Some(Value::Null) => Ok(String::new()),
        Some(Value::String(s)) => Ok(s.clone()),
        Some(other) => Ok(other.to_string()),
        None if optional => Ok(String::new()),
        None => Err(Error::Configuration(format!(
            "context variable not found: `{name}` in agent '{agent_name}'"
        ))),
    }
}

fn is_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && chars.all(|c| c.is_alphanumeric() || c == '_')
}

fn is_valid_state_name(name: &str) -> bool {
    match name.split_once(':') {
        None => is_identifier(name),
        Some((prefix, rest)) => matches!(prefix, "app" | "user" | "temp") && is_identifier(rest),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn state() -> BTreeMap<String, Value> {
        [
            ("name", json!("Ada")),
            ("user:lang", json!("en")),
            ("count", json!(3)),
            ("flag", json!(true)),
            ("obj", json!({"a": 1})),
            ("nothing", Value::Null),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect()
    }

    fn r(t: &str) -> Result<String> {
        render(t, &state(), "agent")
    }

    #[test]
    fn substitutes_values() {
        assert_eq!(r("Hi {name}, lang={user:lang}").unwrap(), "Hi Ada, lang=en");
        assert_eq!(
            r("{count} {flag} {obj} [{nothing}]").unwrap(),
            r#"3 true {"a":1} []"#
        );
        assert_eq!(r("{ name }").unwrap(), "Ada");
        assert_eq!(
            r("{{name}}").unwrap(),
            "Ada",
            "ADK strips all surrounding braces"
        );
    }

    #[test]
    fn optional_and_missing() {
        assert_eq!(r("[{missing?}]").unwrap(), "[]");
        let err = r("{missing}").unwrap_err();
        assert!(err.to_string().contains("missing"), "{err}");
    }

    #[test]
    fn non_state_names_are_left_alone() {
        for t in [
            r#"{"json": 1}"#,
            "{a b}",
            "{other:x}",
            "{1abc}",
            "{}",
            "{ }",
        ] {
            assert_eq!(r(t).unwrap(), t, "{t}");
        }
    }

    #[test]
    fn unbalanced_braces_are_literal() {
        assert_eq!(r("a { b").unwrap(), "a { b");
        assert_eq!(r("a } b {name").unwrap(), "a } b {name");
        assert_eq!(r("{{name} x").unwrap(), "Ada x");
    }

    #[test]
    fn artifacts_are_rejected_explicitly() {
        assert!(matches!(
            r("{artifact.report}"),
            Err(Error::Configuration(_))
        ));
    }

    #[test]
    fn no_braces_fast_path() {
        assert_eq!(r("plain text").unwrap(), "plain text");
    }
}
