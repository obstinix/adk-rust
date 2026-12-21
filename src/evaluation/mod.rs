//! Agent evaluation against ADK eval sets (feature `eval`).
//!
//! An [`EvalSet`] holds eval cases: scripted conversations of user messages,
//! each with the tool calls and final response expected from the agent. An
//! [`AgentEvaluator`] replays every case against an agent, in a fresh session
//! per case, and scores what the agent did with the metrics of an
//! [`EvalConfig`]:
//!
//! - `tool_trajectory_avg_score`: per user message, 1 if the agent's tool
//!   calls match the expected ones ([`MatchType`]), else 0; averaged.
//! - `response_match_score`: per user message, ROUGE-1 F-measure of the final
//!   response against the expected one ([`rouge1`]); averaged.
//!
//! A metric passes when its score reaches its threshold, and a case passes
//! when all its metrics pass. The file formats (`*.evalset.json`,
//! `eval_config.json`) and the defaults (thresholds 1.0 and 0.8) are ADK
//! Python's, so eval sets recorded with `adk web` can be reused. ADK's other
//! metrics (LLM-as-judge, rubrics, hallucinations, safety), user simulation
//! and repeated runs are not supported.
//!
//! ```
//! # #[cfg(feature = "testing")]
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() -> adkit::Result<()> {
//! use adkit::agent::LlmAgent;
//! use adkit::evaluation::{AgentEvaluator, EvalSet};
//! use adkit::testing::MockModel;
//!
//! let set = EvalSet::from_json(r#"{
//!   "eval_set_id": "greetings",
//!   "eval_cases": [{
//!     "eval_id": "hello",
//!     "conversation": [{
//!       "user_content": {"role": "user", "parts": [{"text": "Hi!"}]},
//!       "final_response": {"role": "model", "parts": [{"text": "Hello! How can I help?"}]}
//!     }]
//!   }]
//! }"#)?;
//! let agent = LlmAgent::builder("greeter")
//!     .model(MockModel::new("mock").reply_text("Hello! How can I help you?"))
//!     .build()?;
//! let result = AgentEvaluator::new(agent).evaluate(&set).await?;
//! assert!(result.passed(), "{}", result.summary());
//! # Ok(())
//! # }
//! # #[cfg(not(feature = "testing"))]
//! # fn main() {}
//! ```

mod rouge;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use rouge::{RougeScore, rouge1};

use crate::agent::Agent;
use crate::runner::Runner;
use crate::session::{CreateSessionRequest, Event};
use crate::types::{Content, FunctionCall, FunctionResponse, Part};
use crate::{Error, Result};

/// Name of the trajectory metric.
pub const TOOL_TRAJECTORY_AVG_SCORE: &str = "tool_trajectory_avg_score";
/// Name of the response metric.
pub const RESPONSE_MATCH_SCORE: &str = "response_match_score";

/// Function calls the framework makes for itself, left out of trajectories
/// as in ADK.
const FRAMEWORK_CALLS: &[&str] = &["adk_request_confirmation", "adk_request_credential"];

// ---- Eval set format ---------------------------------------------------------

/// A named collection of eval cases (an ADK `*.evalset.json` file).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EvalSet {
    /// Identifier of the set.
    #[serde(alias = "evalSetId")]
    pub eval_set_id: String,
    /// Display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The cases.
    #[serde(alias = "evalCases")]
    pub eval_cases: Vec<EvalCase>,
    /// When the set was created, in seconds since the Unix epoch.
    #[serde(default, alias = "creationTimestamp")]
    pub creation_timestamp: f64,
}

impl EvalSet {
    /// Parses an eval set from ADK's JSON format.
    ///
    /// Both ADK's snake_case and camelCase field names are accepted, as is
    /// content written by ADK Python with snake_case part fields
    /// (`function_call`) and `null` for unset fields.
    pub fn from_json(json: &str) -> Result<EvalSet> {
        let mut value: Value = serde_json::from_str(json)?;
        normalize_python_json(&mut value);
        Ok(serde_json::from_value(value)?)
    }

    /// Reads an eval set file.
    pub fn load(path: impl AsRef<Path>) -> Result<EvalSet> {
        let path = path.as_ref();
        let json = std::fs::read_to_string(path).map_err(|e| {
            Error::InvalidArgument(format!("cannot read eval set {}: {e}", path.display()))
        })?;
        EvalSet::from_json(&json)
    }
}

/// One scripted conversation to replay.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EvalCase {
    /// Identifier of the case.
    #[serde(alias = "evalId")]
    pub eval_id: String,
    /// The user messages to send, each with the expected behavior.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<Vec<Invocation>>,
    /// ADK's user-simulation scenario. Not supported: such cases are reported
    /// as not evaluated.
    #[serde(
        default,
        alias = "conversationScenario",
        skip_serializing_if = "Option::is_none"
    )]
    pub conversation_scenario: Option<Value>,
    /// App, user and initial state of the case's session.
    #[serde(
        default,
        alias = "sessionInput",
        skip_serializing_if = "Option::is_none"
    )]
    pub session_input: Option<SessionInput>,
    /// When the case was created.
    #[serde(default, alias = "creationTimestamp")]
    pub creation_timestamp: f64,
}

/// One user message and what the agent did (or should do) in reply.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Invocation {
    /// Identifier of the invocation.
    #[serde(default, alias = "invocationId")]
    pub invocation_id: String,
    /// The user's message.
    #[serde(alias = "userContent")]
    pub user_content: Content,
    /// The agent's final response.
    #[serde(
        default,
        alias = "finalResponse",
        skip_serializing_if = "Option::is_none"
    )]
    pub final_response: Option<Content>,
    /// Tool calls and intermediate responses.
    #[serde(
        default,
        alias = "intermediateData",
        skip_serializing_if = "Option::is_none"
    )]
    pub intermediate_data: Option<IntermediateData>,
    /// When the invocation happened.
    #[serde(default, alias = "creationTimestamp")]
    pub creation_timestamp: f64,
}

impl Invocation {
    /// The tool calls made, without framework calls.
    pub fn tool_calls(&self) -> Vec<&FunctionCall> {
        self.intermediate_data
            .as_ref()
            .map(IntermediateData::tool_calls)
            .unwrap_or_default()
    }

    /// The final response's text (non-thought parts, one per line), as ADK
    /// extracts it for scoring.
    pub fn final_text(&self) -> String {
        self.final_response
            .as_ref()
            .map(|c| {
                c.parts
                    .iter()
                    .filter(|p| !p.thought)
                    .filter_map(Part::as_text)
                    .filter(|t| !t.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
    }
}

/// What happened between a user message and the final response. ADK writes
/// either the tool lists or `invocation_events`; both are read.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct IntermediateData {
    /// Tool calls, in order.
    #[serde(default, alias = "toolUses")]
    pub tool_uses: Vec<FunctionCall>,
    /// Tool results, in order.
    #[serde(default, alias = "toolResponses")]
    pub tool_responses: Vec<FunctionResponse>,
    /// `(author, parts)` of non-final agent messages.
    #[serde(default, alias = "intermediateResponses")]
    pub intermediate_responses: Vec<(String, Vec<Part>)>,
    /// The events between the user message and the final response, the
    /// alternative form.
    #[serde(
        default,
        alias = "invocationEvents",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub invocation_events: Vec<InvocationEvent>,
}

impl IntermediateData {
    /// The tool calls, from whichever form is present, without framework
    /// calls.
    pub fn tool_calls(&self) -> Vec<&FunctionCall> {
        let from_events = self
            .invocation_events
            .iter()
            .filter_map(|e| e.content.as_ref())
            .flat_map(Content::function_calls);
        self.tool_uses
            .iter()
            .chain(from_events)
            .filter(|c| !FRAMEWORK_CALLS.contains(&c.name.as_str()))
            .collect()
    }
}

/// An event in [`IntermediateData::invocation_events`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct InvocationEvent {
    /// Who produced it.
    pub author: String,
    /// Its content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<Content>,
}

/// The session a case runs in.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SessionInput {
    /// App name.
    #[serde(alias = "appName")]
    pub app_name: String,
    /// User id.
    #[serde(alias = "userId")]
    pub user_id: String,
    /// Initial session state.
    #[serde(default)]
    pub state: BTreeMap<String, Value>,
}

/// Rewrites JSON written by ADK Python (pydantic, snake_case, explicit nulls)
/// into the camelCase form [`Content`] reads. User data (`args`, `response`,
/// `state`, `payload`) is left as is.
fn normalize_python_json(value: &mut Value) {
    const RENAMES: &[(&str, &str)] = &[
        ("function_call", "functionCall"),
        ("function_response", "functionResponse"),
        ("inline_data", "inlineData"),
        ("file_data", "fileData"),
        ("executable_code", "executableCode"),
        ("code_execution_result", "codeExecutionResult"),
        ("thought_signature", "thoughtSignature"),
        ("mime_type", "mimeType"),
        ("file_uri", "fileUri"),
        ("display_name", "displayName"),
    ];
    const OPAQUE: &[&str] = &["args", "response", "state", "payload"];
    match value {
        Value::Object(map) => {
            map.retain(|_, v| !v.is_null());
            for (from, to) in RENAMES {
                if let Some(v) = map.remove(*from) {
                    map.entry(to.to_string()).or_insert(v);
                }
            }
            for (key, v) in map.iter_mut() {
                if !OPAQUE.contains(&key.as_str()) {
                    normalize_python_json(v);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(normalize_python_json),
        _ => {}
    }
}

// ---- Criteria ----------------------------------------------------------------

/// How actual tool calls are compared with expected ones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum MatchType {
    /// The same calls in the same order, nothing more.
    #[default]
    Exact,
    /// The expected calls in order, other calls allowed in between.
    InOrder,
    /// The expected calls in any order, other calls allowed.
    AnyOrder,
}

impl MatchType {
    fn parse(value: &Value) -> Result<MatchType> {
        match value {
            Value::String(s) if s.eq_ignore_ascii_case("exact") => Ok(MatchType::Exact),
            Value::String(s) if s.eq_ignore_ascii_case("in_order") => Ok(MatchType::InOrder),
            Value::String(s) if s.eq_ignore_ascii_case("any_order") => Ok(MatchType::AnyOrder),
            Value::Number(n) if n.as_u64() == Some(0) => Ok(MatchType::Exact),
            Value::Number(n) if n.as_u64() == Some(1) => Ok(MatchType::InOrder),
            Value::Number(n) if n.as_u64() == Some(2) => Ok(MatchType::AnyOrder),
            other => Err(Error::InvalidArgument(format!(
                "unknown match_type {other}; expected EXACT, IN_ORDER or ANY_ORDER"
            ))),
        }
    }
}

/// A metric's settings.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Criterion {
    /// `tool_trajectory_avg_score`.
    ToolTrajectory {
        /// Lowest passing score.
        threshold: f64,
        /// How calls are compared.
        match_type: MatchType,
        /// Compare tool names only.
        ignore_args: bool,
    },
    /// `response_match_score`.
    ResponseMatch {
        /// Lowest passing score.
        threshold: f64,
    },
}

impl Criterion {
    fn name(&self) -> &'static str {
        match self {
            Criterion::ToolTrajectory { .. } => TOOL_TRAJECTORY_AVG_SCORE,
            Criterion::ResponseMatch { .. } => RESPONSE_MATCH_SCORE,
        }
    }

    fn threshold(&self) -> f64 {
        match self {
            Criterion::ToolTrajectory { threshold, .. }
            | Criterion::ResponseMatch { threshold } => *threshold,
        }
    }
}

/// The metrics to compute and their thresholds (ADK's `eval_config.json`).
///
/// ```
/// use adkit::evaluation::{EvalConfig, MatchType};
///
/// let config = EvalConfig::new()
///     .tool_trajectory(1.0, MatchType::InOrder)
///     .response_match(0.7);
/// assert_eq!(config.criteria().len(), 2);
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct EvalConfig {
    criteria: Vec<Criterion>,
}

impl Default for EvalConfig {
    /// ADK's default: exact tool trajectory (threshold 1.0) and response
    /// match (threshold 0.8).
    fn default() -> Self {
        EvalConfig::new()
            .tool_trajectory(1.0, MatchType::Exact)
            .response_match(0.8)
    }
}

impl EvalConfig {
    /// A configuration with no metrics.
    pub fn new() -> Self {
        EvalConfig {
            criteria: Vec::new(),
        }
    }

    /// Adds (or replaces) the trajectory metric.
    pub fn tool_trajectory(mut self, threshold: f64, match_type: MatchType) -> Self {
        self.set(Criterion::ToolTrajectory {
            threshold,
            match_type,
            ignore_args: false,
        });
        self
    }

    /// Adds (or replaces) the response metric.
    pub fn response_match(mut self, threshold: f64) -> Self {
        self.set(Criterion::ResponseMatch { threshold });
        self
    }

    /// Adds or replaces a criterion.
    pub fn criterion(mut self, criterion: Criterion) -> Self {
        self.set(criterion);
        self
    }

    fn set(&mut self, criterion: Criterion) {
        self.criteria.retain(|c| c.name() != criterion.name());
        self.criteria.push(criterion);
        self.criteria.sort_by_key(Criterion::name);
    }

    /// The configured criteria, ordered by metric name.
    pub fn criteria(&self) -> &[Criterion] {
        &self.criteria
    }

    /// Parses ADK's `eval_config.json`:
    /// `{"criteria": {"tool_trajectory_avg_score": 1.0, "response_match_score": {"threshold": 0.6}}}`.
    ///
    /// A metric may be a bare threshold or an object with `threshold` and,
    /// for the trajectory metric, `match_type` and `ignore_args`. Metrics this
    /// crate does not implement are an error rather than silently skipped.
    pub fn from_json(json: &str) -> Result<EvalConfig> {
        let value: Value = serde_json::from_str(json)?;
        let criteria = value
            .get("criteria")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                Error::InvalidArgument("eval config has no \"criteria\" object".into())
            })?;
        let mut config = EvalConfig::new();
        for (name, spec) in criteria {
            let field = |snake: &str, camel: &str| spec.get(snake).or_else(|| spec.get(camel));
            let threshold = match spec {
                Value::Number(n) => n.as_f64(),
                _ => field("threshold", "threshold").and_then(Value::as_f64),
            }
            .ok_or_else(|| Error::InvalidArgument(format!("metric {name:?} has no threshold")))?;
            let criterion = match name.as_str() {
                TOOL_TRAJECTORY_AVG_SCORE => Criterion::ToolTrajectory {
                    threshold,
                    match_type: field("match_type", "matchType")
                        .map(MatchType::parse)
                        .transpose()?
                        .unwrap_or_default(),
                    ignore_args: field("ignore_args", "ignoreArgs")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                },
                RESPONSE_MATCH_SCORE => Criterion::ResponseMatch { threshold },
                other => {
                    return Err(Error::InvalidArgument(format!(
                        "metric {other:?} is not supported; supported: {TOOL_TRAJECTORY_AVG_SCORE}, {RESPONSE_MATCH_SCORE}"
                    )));
                }
            };
            config.set(criterion);
        }
        Ok(config)
    }

    /// Reads an `eval_config.json` file.
    pub fn load(path: impl AsRef<Path>) -> Result<EvalConfig> {
        let path = path.as_ref();
        let json = std::fs::read_to_string(path).map_err(|e| {
            Error::InvalidArgument(format!("cannot read eval config {}: {e}", path.display()))
        })?;
        EvalConfig::from_json(&json)
    }
}

// ---- Metrics -----------------------------------------------------------------

fn calls_equal(actual: &FunctionCall, expected: &FunctionCall, ignore_args: bool) -> bool {
    actual.name == expected.name && (ignore_args || actual.args == expected.args)
}

/// Whether the tool calls match, ADK's `TrajectoryEvaluator`.
pub fn tool_calls_match(
    actual: &[&FunctionCall],
    expected: &[&FunctionCall],
    match_type: MatchType,
    ignore_args: bool,
) -> bool {
    let eq = |a: &FunctionCall, e: &FunctionCall| calls_equal(a, e, ignore_args);
    match match_type {
        MatchType::Exact => {
            actual.len() == expected.len() && actual.iter().zip(expected).all(|(a, e)| eq(a, e))
        }
        MatchType::InOrder => {
            let mut remaining = expected.iter().peekable();
            for a in actual {
                if remaining.peek().is_some_and(|e| eq(a, e)) {
                    remaining.next();
                }
            }
            remaining.peek().is_none()
        }
        MatchType::AnyOrder => {
            let mut pool: Vec<&FunctionCall> = actual.to_vec();
            expected
                .iter()
                .all(|e| match pool.iter().position(|a| eq(a, e)) {
                    Some(i) => {
                        pool.remove(i);
                        true
                    }
                    None => false,
                })
        }
    }
}

/// Whether an evaluation passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum EvalStatus {
    /// The score reached the threshold.
    Passed,
    /// The score is below the threshold, or the run failed.
    Failed,
    /// Nothing was scored.
    NotEvaluated,
}

/// One metric's result for one case.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[non_exhaustive]
pub struct MetricResult {
    /// The metric's name.
    pub metric: String,
    /// The threshold.
    pub threshold: f64,
    /// The average score, if any invocation was scored.
    pub score: Option<f64>,
    /// The per-invocation scores.
    pub per_invocation: Vec<f64>,
    /// Pass or fail.
    pub status: EvalStatus,
}

fn score_metric(
    criterion: &Criterion,
    actual: &[Invocation],
    expected: &[Invocation],
) -> MetricResult {
    let per_invocation: Vec<f64> = actual
        .iter()
        .zip(expected)
        .map(|(a, e)| match criterion {
            Criterion::ToolTrajectory {
                match_type,
                ignore_args,
                ..
            } => {
                let matched =
                    tool_calls_match(&a.tool_calls(), &e.tool_calls(), *match_type, *ignore_args);
                if matched { 1.0 } else { 0.0 }
            }
            Criterion::ResponseMatch { .. } => rouge1(&a.final_text(), &e.final_text()).fmeasure,
        })
        .collect();
    let threshold = criterion.threshold();
    let score = (!per_invocation.is_empty())
        .then(|| per_invocation.iter().sum::<f64>() / per_invocation.len() as f64);
    let status = match score {
        None => EvalStatus::NotEvaluated,
        Some(s) if s >= threshold => EvalStatus::Passed,
        Some(_) => EvalStatus::Failed,
    };
    MetricResult {
        metric: criterion.name().to_owned(),
        threshold,
        score,
        per_invocation,
        status,
    }
}

// ---- Running -----------------------------------------------------------------

/// The result of one eval case.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[non_exhaustive]
pub struct EvalCaseResult {
    /// The case's id.
    pub eval_id: String,
    /// Passed when every metric passed.
    pub status: EvalStatus,
    /// Each metric's result.
    pub metrics: Vec<MetricResult>,
    /// What the agent actually did, one invocation per user message.
    pub actual: Vec<Invocation>,
    /// Why the case could not be run, if it could not.
    pub error: Option<String>,
}

/// The results of an eval set.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[non_exhaustive]
pub struct EvalSetResult {
    /// The set's id.
    pub eval_set_id: String,
    /// One result per case, in order.
    pub cases: Vec<EvalCaseResult>,
}

impl EvalSetResult {
    /// Whether every case passed.
    pub fn passed(&self) -> bool {
        self.cases.iter().all(|c| c.status == EvalStatus::Passed)
    }

    /// A plain-text report: one line per case and metric.
    pub fn summary(&self) -> String {
        let mut out = String::new();
        for case in &self.cases {
            let _ = writeln!(out, "{}: {:?}", case.eval_id, case.status);
            if let Some(error) = &case.error {
                let _ = writeln!(out, "  error: {error}");
            }
            for m in &case.metrics {
                let score = m.score.map_or("-".to_owned(), |s| format!("{s:.3}"));
                let _ = writeln!(
                    out,
                    "  {}: {score} (threshold {}) {:?}",
                    m.metric, m.threshold, m.status
                );
            }
        }
        out
    }
}

/// Replays eval cases against an agent and scores them.
#[derive(Clone)]
pub struct AgentEvaluator {
    agent: Arc<dyn Agent>,
    config: EvalConfig,
}

impl std::fmt::Debug for AgentEvaluator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentEvaluator")
            .field("agent", &self.agent.name())
            .field("config", &self.config)
            .finish()
    }
}

impl AgentEvaluator {
    /// An evaluator for `agent` with the [default](EvalConfig::default)
    /// criteria.
    pub fn new(agent: impl Agent) -> Self {
        AgentEvaluator::shared(Arc::new(agent))
    }

    /// An evaluator for an agent that is already shared.
    pub fn shared(agent: Arc<dyn Agent>) -> Self {
        AgentEvaluator {
            agent,
            config: EvalConfig::default(),
        }
    }

    /// Uses these criteria.
    pub fn config(mut self, config: EvalConfig) -> Self {
        self.config = config;
        self
    }

    /// Runs and scores every case of `set`, one after another, each in a new
    /// in-memory session.
    ///
    /// A case whose run fails is reported as failed with its error; the other
    /// cases still run. Fails only if the agent cannot be run at all.
    pub async fn evaluate(&self, set: &EvalSet) -> Result<EvalSetResult> {
        let mut cases = Vec::with_capacity(set.eval_cases.len());
        for case in &set.eval_cases {
            cases.push(self.evaluate_case(case).await?);
        }
        Ok(EvalSetResult {
            eval_set_id: set.eval_set_id.clone(),
            cases,
        })
    }

    /// Runs and scores one case.
    pub async fn evaluate_case(&self, case: &EvalCase) -> Result<EvalCaseResult> {
        let not_evaluated = |error: Option<String>| EvalCaseResult {
            eval_id: case.eval_id.clone(),
            status: if error.is_some() {
                EvalStatus::Failed
            } else {
                EvalStatus::NotEvaluated
            },
            metrics: Vec::new(),
            actual: Vec::new(),
            error,
        };
        let Some(expected) = &case.conversation else {
            return Ok(not_evaluated(Some(
                "the case has no conversation; user simulation is not supported".into(),
            )));
        };
        let (app, user) = case
            .session_input
            .as_ref()
            .map_or(("eval_app".to_owned(), "eval_user".to_owned()), |s| {
                (s.app_name.clone(), s.user_id.clone())
            });
        let runner = Runner::builder_shared(app.clone(), self.agent.clone()).build()?;
        let mut request = CreateSessionRequest::new(app, user.clone());
        if let Some(input) = &case.session_input {
            request.state = input.state.clone();
        }
        let session = runner.session_service().create_session(request).await?;

        let mut actual = Vec::with_capacity(expected.len());
        for invocation in expected {
            match run_invocation(&runner, &user, &session.id, invocation).await {
                Ok(done) => actual.push(done),
                Err(e) => {
                    let mut result = not_evaluated(Some(e.to_string()));
                    result.actual = actual;
                    return Ok(result);
                }
            }
        }

        let metrics: Vec<MetricResult> = self
            .config
            .criteria
            .iter()
            .map(|c| score_metric(c, &actual, expected))
            .collect();
        let status = if metrics.iter().any(|m| m.status == EvalStatus::Failed) {
            EvalStatus::Failed
        } else if metrics.iter().any(|m| m.status == EvalStatus::Passed) {
            EvalStatus::Passed
        } else {
            EvalStatus::NotEvaluated
        };
        Ok(EvalCaseResult {
            eval_id: case.eval_id.clone(),
            status,
            metrics,
            actual,
            error: None,
        })
    }
}

/// Sends one user message and records what the agent did.
async fn run_invocation(
    runner: &Runner,
    user: &str,
    session: &str,
    expected: &Invocation,
) -> Result<Invocation> {
    let mut events = runner.run(user, session, expected.user_content.clone());
    let mut invocation_id = String::new();
    let mut data = IntermediateData::default();
    let mut final_response: Option<Content> = None;
    while let Some(event) = events.next().await {
        let event: Event = event?;
        if event.partial || event.author == "user" {
            continue;
        }
        invocation_id.clone_from(&event.invocation_id);
        data.tool_uses.extend(event.function_calls().cloned());
        data.tool_responses
            .extend(event.function_responses().cloned());
        let Some(content) = &event.content else {
            continue;
        };
        let has_text = content.parts.iter().any(|p| p.as_text().is_some());
        if event.is_final_response() && !content.parts.is_empty() {
            if let Some(previous) = final_response.replace(content.clone()) {
                data.intermediate_responses
                    .push((String::new(), previous.parts));
            }
        } else if has_text {
            let parts = content
                .parts
                .iter()
                .filter(|p| p.as_text().is_some())
                .cloned()
                .collect();
            data.intermediate_responses
                .push((event.author.clone(), parts));
        }
    }
    Ok(Invocation {
        invocation_id,
        user_content: expected.user_content.clone(),
        final_response,
        intermediate_data: Some(data),
        creation_timestamp: 0.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn call(name: &str, args: Value) -> FunctionCall {
        FunctionCall::new(name, args.as_object().cloned().unwrap_or_default())
    }

    #[test]
    fn trajectory_match_types() {
        let (t1, t2, t3, x) = (
            call("t1", json!({})),
            call("t2", json!({"a": 1})),
            call("t3", json!(null)),
            call("x", json!({})),
        );
        let expected = [&t1, &t2, &t3];
        let m = |actual: &[&FunctionCall], mt| tool_calls_match(actual, &expected, mt, false);
        assert!(m(&[&t1, &t2, &t3], MatchType::Exact));
        assert!(!m(&[&t1, &x, &t2, &t3], MatchType::Exact));
        assert!(m(&[&t1, &x, &t2, &x, &t3], MatchType::InOrder));
        assert!(!m(&[&t2, &t1, &t3], MatchType::InOrder));
        assert!(m(&[&t3, &x, &t2, &t1], MatchType::AnyOrder));
        assert!(!m(&[&t1, &t2], MatchType::AnyOrder));
        // Arguments count unless ignored; missing args equal empty args.
        let t2b = call("t2", json!({"a": 2}));
        assert!(!tool_calls_match(
            &[&t1, &t2b, &t3],
            &expected,
            MatchType::Exact,
            false
        ));
        assert!(tool_calls_match(
            &[&t1, &t2b, &t3],
            &expected,
            MatchType::Exact,
            true
        ));
        assert!(tool_calls_match(&[], &[], MatchType::Exact, false));
        assert!(tool_calls_match(&[&x], &[], MatchType::InOrder, false));
    }

    #[test]
    fn config_parsing() {
        let c = EvalConfig::from_json(
            r#"{"criteria": {"tool_trajectory_avg_score": {"threshold": 1.0, "match_type": "IN_ORDER"},
                             "response_match_score": 0.6}}"#,
        )
        .unwrap();
        assert_eq!(
            c.criteria(),
            [
                Criterion::ResponseMatch { threshold: 0.6 },
                Criterion::ToolTrajectory {
                    threshold: 1.0,
                    match_type: MatchType::InOrder,
                    ignore_args: false
                },
            ]
        );
        let c = EvalConfig::from_json(
            r#"{"criteria": {"tool_trajectory_avg_score": {"threshold": 0.5, "matchType": 2, "ignoreArgs": true}}}"#,
        )
        .unwrap();
        assert_eq!(
            c.criteria(),
            [Criterion::ToolTrajectory {
                threshold: 0.5,
                match_type: MatchType::AnyOrder,
                ignore_args: true
            }]
        );
        let err = EvalConfig::from_json(r#"{"criteria": {"hallucinations_v1": 0.8}}"#).unwrap_err();
        assert!(err.to_string().contains("not supported"));
        assert!(EvalConfig::from_json(r#"{"criteria": {"response_match_score": {}}}"#).is_err());
        assert_eq!(EvalConfig::default().criteria().len(), 2);
    }

    #[test]
    fn python_style_json_is_read() {
        let set = EvalSet::from_json(
            r#"{"eval_set_id": "s", "eval_cases": [{"eval_id": "c", "conversation": [{
                "invocation_id": "i", "creation_timestamp": 1.5,
                "user_content": {"parts": [{"text": "hi", "thought": null, "inline_data": null,
                                            "video_metadata": null}], "role": "user"},
                "final_response": null,
                "intermediate_data": {"tool_uses": [{"id": null, "name": "f",
                    "args": {"device_id": "d2", "note": null}}],
                    "tool_responses": [], "intermediate_responses": []}}],
                "session_input": {"app_name": "a", "user_id": "u", "state": {"k": null}}}]}"#,
        )
        .unwrap();
        let inv = &set.eval_cases[0].conversation.as_ref().unwrap()[0];
        assert_eq!(inv.user_content, Content::user("hi"));
        assert_eq!(inv.final_response, None);
        // User data keeps its snake_case keys and nulls.
        assert_eq!(
            Value::Object(inv.tool_calls()[0].args.clone()),
            json!({"device_id": "d2", "note": null})
        );
        assert_eq!(
            set.eval_cases[0].session_input.as_ref().unwrap().state["k"],
            Value::Null
        );

        // camelCase works too, including function call parts.
        let set = EvalSet::from_json(
            r#"{"evalSetId": "s", "evalCases": [{"evalId": "c", "conversation": [{
                "userContent": {"role": "user", "parts": [{"text": "x"}]},
                "intermediateData": {"invocationEvents": [{"author": "a", "content":
                    {"role": "model", "parts": [{"functionCall": {"name": "g", "args": {}}},
                                                 {"function_call": {"name": "adk_request_confirmation"}}]}}]}}]}]}"#,
        )
        .unwrap();
        let inv = &set.eval_cases[0].conversation.as_ref().unwrap()[0];
        let names: Vec<_> = inv.tool_calls().iter().map(|c| c.name.clone()).collect();
        assert_eq!(names, ["g"]);
    }

    #[test]
    fn final_text_skips_thoughts() {
        let mut thought = Part::text("thinking");
        thought.thought = true;
        let inv = Invocation {
            final_response: Some(Content::new(
                crate::types::Role::Model,
                [thought, Part::text("a"), Part::text("b")],
            )),
            ..Invocation::default()
        };
        assert_eq!(inv.final_text(), "a\nb");
    }
}
