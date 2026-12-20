# Evaluation

<div class="requires" markdown><span>Feature `eval`</span></div>

An evaluation replays recorded conversations against an agent and scores
what it did. adkit reads ADK Python's eval files, so eval sets recorded with
`adk web` can be reused.

```rust
--8<-- "tests/snippets/evaluation.rs:evaluate"
```

## Eval sets

An eval set (`*.evalset.json`) holds eval cases: scripted conversations of
user messages, each with the tool calls and final response expected from the
agent. Each case runs in a fresh session.

## Metrics

| Metric | Score per user message | Default threshold |
|---|---|---|
| `tool_trajectory_avg_score` | 1 if the agent's tool calls match the expected ones, else 0 | 1.0 |
| `response_match_score` | ROUGE-1 F-measure of the final response against the expected one | 0.8 |

Scores are averaged over a case. A metric passes when its score reaches its
threshold; a case passes when all its metrics pass.

Tool calls match in one of three ways (`MatchType`): `Exact` (the same calls
in the same order, nothing more), `InOrder` (the expected calls in order,
others allowed in between) or `AnyOrder`.

ROUGE-1 ports ADK's tokenizer and NLTK's Porter stemmer, and gives the same
scores as Python's `rouge-score`, including for Chinese, Japanese, Thai and
Hindi text.

## Configuration

`eval_config.json` sets thresholds, in ADK Python's format. A criterion is a
threshold, or an object with a threshold and, for tool trajectories, a match
type:

```json
--8<-- "tests/fixtures/eval/eval_config.json"
```

or in code: `EvalConfig::new().tool_trajectory(1.0, MatchType::InOrder).response_match(0.7)`.

## Not supported yet

ADK's LLM-judged and rubric metrics, hallucination and safety metrics, user
simulation and repeated runs.
