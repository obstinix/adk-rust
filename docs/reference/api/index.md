---
title: API reference
description: Every public module, type, trait and function of the adkit crate, with its real signature.
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# API reference

Every public item of the crate, by module, with all features on. The pages are
made from the compiler's description of the crate and the comments in its
source, and CI fails when they fall behind the code. Items that need a [Cargo
feature](../cargo-features.md) say so.

The same reference in the usual Rust form, with every trait implementation and
the source, is in [rustdoc](https://obstinix.github.io/adk-rust/api/adkit/).

| Module | What it holds | Feature |
|---|---|---|
| [`agent`](agent.md) | Agents: the [`Agent`](agent.md#Agent) trait, [`LlmAgent`](agent.md#LlmAgent), the workflow agents [`SequentialAgent`](agent.md#SequentialAgent), [`ParallelAgent`](agent.md#ParallelAgent) and [`LoopAgent`](agent.md#LoopAgent), and the closure-based [`FnAgent`](agent.md#FnAgent). |  |
| [`runner`](runner.md) | [`Runner`](runner.md#Runner): runs an agent against a session. |  |
| [`session`](session.md) | Sessions: the event log and state of one conversation. |  |
| [`types`](types.md) | Conversation content: [`Content`](types.md#Content), [`Part`](types.md#Part) and function calls. |  |
| [`tool`](tool.md) | Tools: functions an LLM agent lets the model call. |  |
| [`model`](model.md) | The model layer: the [`Model`](model.md#Model) trait and its request and response types. |  |
| [`model::gemini`](model-gemini.md) | A [`Model`](model.md#Model) for Gemini, through the Gemini Developer API (API key) or Vertex AI (OAuth access tokens). | `gemini` |
| [`model::openai`](model-openai.md) | Models behind OpenAI's APIs (feature `openai`). | `openai` |
| [`model::anthropic`](model-anthropic.md) | A [`Model`](model.md#Model) for Claude, through Anthropic's official Rust SDK (feature `anthropic`, which needs Rust 1.94.1). | `anthropic` |
| [`graph`](graph.md) | Graph workflows (ADK 2.0): nodes connected by edges, with routing, joins, retries and human-in-the-loop pauses. |  |
| [`artifact`](artifact.md) | Artifacts: named, versioned binary or text files attached to a session or a user. |  |
| [`memory`](memory.md) | Memory: searchable knowledge from a user's past sessions. |  |
| [`compaction`](compaction.md) | Event compaction: summarizing old events so long sessions stay within the model's context, as ADK's sliding-window compaction does. |  |
| [`plugin`](plugin.md) | Plugins: runner-wide hooks into every agent, model call and tool call. |  |
| [`mcp`](mcp.md) | Tools from [Model Context Protocol](https://modelcontextprotocol.io) servers, through the official `rmcp` SDK (feature `mcp`). | `mcp` |
| [`a2a`](a2a.md) | The Agent2Agent (A2A) protocol (feature `a2a`), through the official [`a2a-rs`](https://github.com/a2aproject/a2a-rs) SDK. | `a2a` |
| [`evaluation`](evaluation.md) | Agent evaluation against ADK eval sets (feature `eval`). | `eval` |
| [`testing`](testing.md) | Test helpers. Enabled with the `testing` feature. | `testing` |
| [`telemetry`](telemetry.md) | Tracing spans. |  |
| [`telemetry::otel`](telemetry-otel.md) | OpenTelemetry export of `adkit`'s spans (feature `otel`). | `otel` |
| [`platform`](platform.md) | Time and identifier sources. |  |
| [`error`](error.md) | The crate-wide error type. |  |
| [`prelude`](prelude.md) | The most commonly used items. |  |

[Architecture](../../get-started/architecture.md) shows how the modules fit together.

## All items

| Item | Kind | Module |
|---|---|---|
| [`A2aExecutor`](a2a.md#A2aExecutor) | struct | [`a2a`](a2a.md) |
| [`A2aServer`](a2a.md#A2aServer) | struct | [`a2a`](a2a.md) |
| [`AccessTokenSource`](model-gemini.md#AccessTokenSource) | trait | [`model::gemini`](model-gemini.md) |
| [`Agent`](agent.md#Agent) | trait | [`agent`](agent.md) |
| [`agent_card`](a2a.md#agent_card) | function | [`a2a`](a2a.md) |
| [`AgentEvaluator`](evaluation.md#AgentEvaluator) | struct | [`evaluation`](evaluation.md) |
| [`AgentNode`](graph.md#AgentNode) | struct | [`graph`](graph.md) |
| [`AgentTool`](tool.md#AgentTool) | struct | [`tool`](tool.md) |
| [`APP_PREFIX`](session.md#APP_PREFIX) | constant | [`session`](session.md) |
| [`apply_event`](session.md#apply_event) | function | [`session`](session.md) |
| [`ArtifactKey`](artifact.md#ArtifactKey) | struct | [`artifact`](artifact.md) |
| [`ArtifactService`](artifact.md#ArtifactService) | trait | [`artifact`](artifact.md) |
| [`BeforeModel`](agent.md#BeforeModel) | enum | [`agent`](agent.md) |
| [`BeforeTool`](agent.md#BeforeTool) | enum | [`agent`](agent.md) |
| [`Blob`](types.md#Blob) | struct | [`types`](types.md) |
| [`BusySession`](runner.md#BusySession) | enum | [`runner`](runner.md) |
| [`CallbackContext`](agent.md#CallbackContext) | struct | [`agent`](agent.md) |
| [`Claude`](model-anthropic.md#Claude) | struct | [`model::anthropic`](model-anthropic.md) |
| [`Clock`](platform.md#Clock) | trait | [`platform`](platform.md) |
| [`CodeExecutionResult`](types.md#CodeExecutionResult) | struct | [`types`](types.md) |
| [`CompactionConfig`](compaction.md#CompactionConfig) | struct | [`compaction`](compaction.md) |
| [`ConfirmationRequest`](tool.md#ConfirmationRequest) | struct | [`tool`](tool.md) |
| [`Content`](types.md#Content) | struct | [`types`](types.md) |
| [`CreateSessionRequest`](session.md#CreateSessionRequest) | struct | [`session`](session.md) |
| [`Criterion`](evaluation.md#Criterion) | enum | [`evaluation`](evaluation.md) |
| [`Error`](error.md#Error) | enum | [`error`](error.md) |
| [`EvalCase`](evaluation.md#EvalCase) | struct | [`evaluation`](evaluation.md) |
| [`EvalCaseResult`](evaluation.md#EvalCaseResult) | struct | [`evaluation`](evaluation.md) |
| [`EvalConfig`](evaluation.md#EvalConfig) | struct | [`evaluation`](evaluation.md) |
| [`EvalSet`](evaluation.md#EvalSet) | struct | [`evaluation`](evaluation.md) |
| [`EvalSetResult`](evaluation.md#EvalSetResult) | struct | [`evaluation`](evaluation.md) |
| [`EvalStatus`](evaluation.md#EvalStatus) | enum | [`evaluation`](evaluation.md) |
| [`Event`](session.md#Event) | struct | [`session`](session.md) |
| [`EventActions`](session.md#EventActions) | struct | [`session`](session.md) |
| [`EventCompaction`](session.md#EventCompaction) | struct | [`session`](session.md) |
| [`EventsSummarizer`](compaction.md#EventsSummarizer) | trait | [`compaction`](compaction.md) |
| [`EventStream`](agent.md#EventStream) | type | [`agent`](agent.md) |
| [`ExecutableCode`](types.md#ExecutableCode) | struct | [`types`](types.md) |
| [`ExitLoopTool`](tool.md#ExitLoopTool) | struct | [`tool`](tool.md) |
| [`FileArtifactService`](artifact.md#FileArtifactService) | struct | [`artifact`](artifact.md) |
| [`FileData`](types.md#FileData) | struct | [`types`](types.md) |
| [`FinishReason`](model.md#FinishReason) | struct | [`model`](model.md) |
| [`FnAgent`](agent.md#FnAgent) | struct | [`agent`](agent.md) |
| [`FnNode`](graph.md#FnNode) | struct | [`graph`](graph.md) |
| [`FunctionCall`](types.md#FunctionCall) | struct | [`types`](types.md) |
| [`FunctionDeclaration`](model.md#FunctionDeclaration) | struct | [`model`](model.md) |
| [`FunctionResponse`](types.md#FunctionResponse) | struct | [`types`](types.md) |
| [`FunctionTool`](tool.md#FunctionTool) | struct | [`tool`](tool.md) |
| [`Gemini`](model-gemini.md#Gemini) | struct | [`model::gemini`](model-gemini.md) |
| [`GeminiBuilder`](model-gemini.md#GeminiBuilder) | struct | [`model::gemini`](model-gemini.md) |
| [`GenerateConfig`](model.md#GenerateConfig) | struct | [`model`](model.md) |
| [`GetSessionRequest`](session.md#GetSessionRequest) | struct | [`session`](session.md) |
| [`HttpServer`](mcp.md#HttpServer) | struct | [`mcp`](mcp.md) |
| [`IdGenerator`](platform.md#IdGenerator) | trait | [`platform`](platform.md) |
| [`IncludeContents`](agent.md#IncludeContents) | enum | [`agent`](agent.md) |
| [`InMemoryArtifactService`](artifact.md#InMemoryArtifactService) | struct | [`artifact`](artifact.md) |
| [`InMemoryMemoryService`](memory.md#InMemoryMemoryService) | struct | [`memory`](memory.md) |
| [`InMemorySessionService`](session.md#InMemorySessionService) | struct | [`session`](session.md) |
| [`IntermediateData`](evaluation.md#IntermediateData) | struct | [`evaluation`](evaluation.md) |
| [`Invocation`](evaluation.md#Invocation) | struct | [`evaluation`](evaluation.md) |
| [`InvocationContext`](agent.md#InvocationContext) | struct | [`agent`](agent.md) |
| [`InvocationEvent`](evaluation.md#InvocationEvent) | struct | [`evaluation`](evaluation.md) |
| [`JsonObject`](types.md#JsonObject) | type | [`types`](types.md) |
| [`layer`](telemetry-otel.md#layer) | function | [`telemetry::otel`](telemetry-otel.md) |
| [`ListSessionsRequest`](session.md#ListSessionsRequest) | struct | [`session`](session.md) |
| [`LlmAgent`](agent.md#LlmAgent) | struct | [`agent`](agent.md) |
| [`LlmAgentBuilder`](agent.md#LlmAgentBuilder) | struct | [`agent`](agent.md) |
| [`LlmEventSummarizer`](compaction.md#LlmEventSummarizer) | struct | [`compaction`](compaction.md) |
| [`LlmRequest`](model.md#LlmRequest) | struct | [`model`](model.md) |
| [`LlmResponse`](model.md#LlmResponse) | struct | [`model`](model.md) |
| [`LlmResponseStream`](model.md#LlmResponseStream) | type | [`model`](model.md) |
| [`LoadArtifactsTool`](tool.md#LoadArtifactsTool) | struct | [`tool`](tool.md) |
| [`LoadMemoryTool`](tool.md#LoadMemoryTool) | struct | [`tool`](tool.md) |
| [`LoopAgent`](agent.md#LoopAgent) | struct | [`agent`](agent.md) |
| [`LoopAgentBuilder`](agent.md#LoopAgentBuilder) | struct | [`agent`](agent.md) |
| [`ManualClock`](platform.md#ManualClock) | struct | [`platform`](platform.md) |
| [`MatchType`](evaluation.md#MatchType) | enum | [`evaluation`](evaluation.md) |
| [`McpToolset`](mcp.md#McpToolset) | struct | [`mcp`](mcp.md) |
| [`MemoryEntry`](memory.md#MemoryEntry) | struct | [`memory`](memory.md) |
| [`MemoryService`](memory.md#MemoryService) | trait | [`memory`](memory.md) |
| [`MetricResult`](evaluation.md#MetricResult) | struct | [`evaluation`](evaluation.md) |
| [`MockModel`](testing.md#MockModel) | struct | [`testing`](testing.md) |
| [`Model`](model.md#Model) | trait | [`model`](model.md) |
| [`Node`](graph.md#Node) | trait | [`graph`](graph.md) |
| [`NodeContext`](graph.md#NodeContext) | struct | [`graph`](graph.md) |
| [`NodeInfo`](session.md#NodeInfo) | struct | [`session`](session.md) |
| [`NodeOutput`](graph.md#NodeOutput) | struct | [`graph`](graph.md) |
| [`OpenAi`](model-openai.md#OpenAi) | struct | [`model::openai`](model-openai.md) |
| [`OpenAiBuilder`](model-openai.md#OpenAiBuilder) | struct | [`model::openai`](model-openai.md) |
| [`OpenAiResponses`](model-openai.md#OpenAiResponses) | struct | [`model::openai`](model-openai.md) |
| [`otlp_tracer_provider`](telemetry-otel.md#otlp_tracer_provider) | function | [`telemetry::otel`](telemetry-otel.md) |
| [`ParallelAgent`](agent.md#ParallelAgent) | struct | [`agent`](agent.md) |
| [`ParallelAgentBuilder`](agent.md#ParallelAgentBuilder) | struct | [`agent`](agent.md) |
| [`Part`](types.md#Part) | struct | [`types`](types.md) |
| [`PartData`](types.md#PartData) | enum | [`types`](types.md) |
| [`Platform`](platform.md#Platform) | struct | [`platform`](platform.md) |
| [`Plugin`](plugin.md#Plugin) | trait | [`plugin`](plugin.md) |
| [`PreloadMemoryTool`](tool.md#PreloadMemoryTool) | struct | [`tool`](tool.md) |
| [`RemoteA2aAgent`](a2a.md#RemoteA2aAgent) | struct | [`a2a`](a2a.md) |
| [`RemoteA2aAgentBuilder`](a2a.md#RemoteA2aAgentBuilder) | struct | [`a2a`](a2a.md) |
| [`REQUEST_CONFIRMATION_FUNCTION`](tool.md#REQUEST_CONFIRMATION_FUNCTION) | constant | [`tool`](tool.md) |
| [`REQUEST_INPUT_FUNCTION`](graph.md#REQUEST_INPUT_FUNCTION) | constant | [`graph`](graph.md) |
| [`RequestInput`](graph.md#RequestInput) | struct | [`graph`](graph.md) |
| [`RESPONSE_MATCH_SCORE`](evaluation.md#RESPONSE_MATCH_SCORE) | constant | [`evaluation`](evaluation.md) |
| [`Result`](error.md#Result) | type | [`error`](error.md) |
| [`RetryPolicy`](model.md#RetryPolicy) | struct | [`model`](model.md) |
| [`Role`](types.md#Role) | enum | [`types`](types.md) |
| [`rouge1`](evaluation.md#rouge1) | function | [`evaluation`](evaluation.md) |
| [`RougeScore`](evaluation.md#RougeScore) | struct | [`evaluation`](evaluation.md) |
| [`RunConfig`](agent.md#RunConfig) | struct | [`agent`](agent.md) |
| [`Runner`](runner.md#Runner) | struct | [`runner`](runner.md) |
| [`RunnerBuilder`](runner.md#RunnerBuilder) | struct | [`runner`](runner.md) |
| [`SequentialAgent`](agent.md#SequentialAgent) | struct | [`agent`](agent.md) |
| [`SequentialAgentBuilder`](agent.md#SequentialAgentBuilder) | struct | [`agent`](agent.md) |
| [`SequentialIds`](platform.md#SequentialIds) | struct | [`platform`](platform.md) |
| [`Session`](session.md#Session) | struct | [`session`](session.md) |
| [`SessionInput`](evaluation.md#SessionInput) | struct | [`evaluation`](evaluation.md) |
| [`SessionKey`](session.md#SessionKey) | struct | [`session`](session.md) |
| [`SessionService`](session.md#SessionService) | trait | [`session`](session.md) |
| [`SqlSessionService`](session.md#SqlSessionService) | struct | [`session`](session.md) |
| [`START`](graph.md#START) | constant | [`graph`](graph.md) |
| [`StateDelta`](session.md#StateDelta) | type | [`session`](session.md) |
| [`StateScope`](session.md#StateScope) | enum | [`session`](session.md) |
| [`StaticToken`](model-gemini.md#StaticToken) | struct | [`model::gemini`](model-gemini.md) |
| [`StdioServer`](mcp.md#StdioServer) | struct | [`mcp`](mcp.md) |
| [`StreamAggregator`](model.md#StreamAggregator) | struct | [`model`](model.md) |
| [`StreamingMode`](agent.md#StreamingMode) | enum | [`agent`](agent.md) |
| [`Summary`](compaction.md#Summary) | struct | [`compaction`](compaction.md) |
| [`SystemClock`](platform.md#SystemClock) | struct | [`platform`](platform.md) |
| [`TEMP_PREFIX`](session.md#TEMP_PREFIX) | constant | [`session`](session.md) |
| [`ThinkingConfig`](model.md#ThinkingConfig) | struct | [`model`](model.md) |
| [`Timestamp`](platform.md#Timestamp) | struct | [`platform`](platform.md) |
| [`Tool`](tool.md#Tool) | trait | [`tool`](tool.md) |
| [`tool_calls_match`](evaluation.md#tool_calls_match) | function | [`evaluation`](evaluation.md) |
| [`TOOL_TRAJECTORY_AVG_SCORE`](evaluation.md#TOOL_TRAJECTORY_AVG_SCORE) | constant | [`evaluation`](evaluation.md) |
| [`ToolCall`](agent.md#ToolCall) | struct | [`agent`](agent.md) |
| [`ToolConfirmation`](tool.md#ToolConfirmation) | struct | [`tool`](tool.md) |
| [`ToolContext`](agent.md#ToolContext) | type | [`agent`](agent.md) |
| [`Toolset`](tool.md#Toolset) | trait | [`tool`](tool.md) |
| [`TransferPolicy`](agent.md#TransferPolicy) | struct | [`agent`](agent.md) |
| [`UsageMetadata`](model.md#UsageMetadata) | struct | [`model`](model.md) |
| [`USER_PREFIX`](artifact.md#USER_PREFIX) | constant | [`artifact`](artifact.md) |
| [`USER_PREFIX`](session.md#USER_PREFIX) | constant | [`session`](session.md) |
| [`UuidV4`](platform.md#UuidV4) | struct | [`platform`](platform.md) |
| [`Workflow`](graph.md#Workflow) | struct | [`graph`](graph.md) |
| [`WorkflowBuilder`](graph.md#WorkflowBuilder) | struct | [`graph`](graph.md) |
