---
title: adkit::prelude
description: "The most commonly used items."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::prelude`

The most commonly used items.

| Re-exports | |
|---|---|
| [`Agent`](agent.md#Agent) | Something that takes part in a conversation by producing events. |
| [`AgentTool`](tool.md#AgentTool) | Wraps an agent as a tool: the model calls it with a `request` string, the agent runs to completion, and its final reply comes back as the tool result. |
| [`BeforeModel`](agent.md#BeforeModel) | What a before-model callback decided. |
| [`BeforeTool`](agent.md#BeforeTool) | What a before-tool callback decided. |
| [`CallbackContext`](agent.md#CallbackContext) | The context passed to tools and callbacks. |
| [`Content`](types.md#Content) | A message: an ordered list of [`Part`](types.md#Part)s with an optional [`Role`](types.md#Role). |
| [`CreateSessionRequest`](session.md#CreateSessionRequest) | Arguments for [`SessionService::create_session`](session.md#SessionService.create_session). |
| [`Error`](error.md#Error) | Errors returned by `adkit`. |
| [`Event`](session.md#Event) | One entry in a session's history: a message from the user, a model response, a tool result, or a control signal. |
| [`EventActions`](session.md#EventActions) | Side effects and control signals carried by an [`Event`](session.md#Event). |
| [`EventStream`](agent.md#EventStream) | The stream of events an agent produces. Dropping it cancels the agent. |
| [`ExitLoopTool`](tool.md#ExitLoopTool) | A tool named `exit_loop` that ends the enclosing [`LoopAgent`](agent.md#LoopAgent). |
| [`FnAgent`](agent.md#FnAgent) | An agent whose behavior is a closure returning an event stream. |
| [`FunctionCall`](types.md#FunctionCall) | A function call requested by the model. |
| [`FunctionDeclaration`](model.md#FunctionDeclaration) | A function the model may call. |
| [`FunctionResponse`](types.md#FunctionResponse) | The result of a [`FunctionCall`](types.md#FunctionCall). |
| [`FunctionTool`](tool.md#FunctionTool) | A tool whose arguments are a Rust type and whose body is an async closure. |
| [`Gemini`](model-gemini.md#Gemini) | A Gemini model reached through the Gemini Developer API or Vertex AI. |
| [`GenerateConfig`](model.md#GenerateConfig) | Sampling and output settings. Unset fields use the provider's defaults. |
| [`GetSessionRequest`](session.md#GetSessionRequest) | Arguments for [`SessionService::get_session`](session.md#SessionService.get_session). |
| [`InMemorySessionService`](session.md#InMemorySessionService) | Keeps sessions in memory. Data is lost when the value is dropped. |
| [`InvocationContext`](agent.md#InvocationContext) | Everything an agent needs while it runs: the session, the current agent, the invocation id and settings. |
| [`ListSessionsRequest`](session.md#ListSessionsRequest) | Arguments for [`SessionService::list_sessions`](session.md#SessionService.list_sessions). |
| [`LlmAgent`](agent.md#LlmAgent) | An agent that answers with a language model and can call tools. |
| [`LlmRequest`](model.md#LlmRequest) | A request to a [`Model`](model.md#Model). |
| [`LlmResponse`](model.md#LlmResponse) | One response, or one streaming fragment, from a [`Model`](model.md#Model). |
| [`LoopAgent`](agent.md#LoopAgent) | Runs its sub-agents in order, repeatedly. |
| [`Model`](model.md#Model) | A large language model. |
| [`ParallelAgent`](agent.md#ParallelAgent) | Runs its sub-agents concurrently, each on its own branch. |
| [`Part`](types.md#Part) | One piece of a [`Content`](types.md#Content): its payload ([`PartData`](types.md#PartData)) plus metadata. |
| [`PartData`](types.md#PartData) | The payload of a [`Part`](types.md#Part). Serialized as a single camelCase key, e.g. `{"text": "hi"}` or `{"functionCall": {...}}`. |
| [`Platform`](platform.md#Platform) | A [`Clock`](platform.md#Clock) and an [`IdGenerator`](platform.md#IdGenerator), cheap to clone and share. |
| [`Result`](error.md#Result) | A specialized [`Result`](https://doc.rust-lang.org/stable/core/result/enum.Result.html) for `adkit` operations. |
| [`Role`](types.md#Role) | Who produced a [`Content`](types.md#Content). |
| [`RunConfig`](agent.md#RunConfig) | Settings for one [`Runner`](runner.md#Runner) invocation. |
| [`Runner`](runner.md#Runner) | Runs an agent for one user turn at a time and keeps the session up to date. |
| [`SequentialAgent`](agent.md#SequentialAgent) | Runs its sub-agents one after another, in order, within the same invocation. |
| [`Session`](session.md#Session) | One conversation: its events and its state. |
| [`SessionKey`](session.md#SessionKey) | The address of a session. |
| [`SessionService`](session.md#SessionService) | Storage for sessions. |
| [`StreamingMode`](agent.md#StreamingMode) | How model responses are delivered during a run. |
| [`Timestamp`](platform.md#Timestamp) | A point in time, stored as seconds since the Unix epoch. |
| [`Tool`](tool.md#Tool) | A function the model can call. |
| [`ToolCall`](agent.md#ToolCall) | A function call about to be executed, as seen by tool callbacks. |
| [`ToolContext`](agent.md#ToolContext) | The context passed to tools. Same type as [`CallbackContext`](agent.md#CallbackContext). |
| [`Toolset`](tool.md#Toolset) | A group of tools resolved before each model call. |
