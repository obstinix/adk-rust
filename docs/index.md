---
title: The Agent Development Kit, Built for Rust
description: adkit is an Agent Development Kit for Rust. It follows the architecture of Google's ADK, with agents, tools, workflows, graphs, sessions, MCP and A2A in one crate.
template: home.html
hide:
  - navigation
  - toc
  - footer
---

<section class="hero clear" aria-labelledby="hero-title" data-pose="hero">
<div class="wrap hero__head">
<h1 id="hero-title" class="hero__title" tabindex="-1">The Agent Development Kit, Built for Rust</h1>
</div>
<img class="hero__still" src="assets/machine.webp" width="1600" height="861" alt="A drawing of a machine on a base plate: a message tray, a model, an approval lever, a tool turret, a runner and a drawer of filed event cards." loading="lazy">
<div class="wrap hero__foot">
<div class="plate">
<dl>
<div><dt>Crate</dt><dd>adkit</dd></div>
<div><dt>Version</dt><dd>0.2.0</dd></div>
<div><dt>Rust</dt><dd>1.85 or newer</dd></div>
<div><dt>Licence</dt><dd>Apache-2.0</dd></div>
<div class="plate__wide"><dt>Built to</dt><dd>The architecture of Google’s ADK, independently</dd></div>
</dl>
<div class="plate__keys"><a class="key key--primary" href="get-started/quickstart/">Get started</a><a class="key" href="https://github.com/obstinix/adk-rust">GitHub</a></div>
</div>
</div>
</section>

<section class="inside clear" aria-labelledby="inside">
<div class="wrap">
<div class="inside__head" data-pose="open">
<h2 id="inside" data-decrypt>Seven parts and a base</h2>
<p>Everything adkit does in a turn, taken apart. Pick a part up, or keep scrolling.</p>
</div>
<article class="part" data-pose="message"><h3 data-decrypt>Message</h3><p>A turn starts with a message and comes back as a Rust stream of events. Drop the stream and the turn is cancelled.</p><a href="runtime/streaming/">Streaming and cancellation</a></article>
<article class="part" data-pose="runner"><h3 data-decrypt>Runner</h3><p>Takes each event from the agent and stores it. Only then does the agent go on. One turn at a time runs in a session.</p><a href="runtime/">The runner</a></article>
<article class="part" data-pose="model"><h3 data-decrypt>Model</h3><p>Gemini, Vertex AI, OpenAI, compatible servers or Claude. Or your own type: anything that implements <code>Model</code> fits the socket.</p><a href="models/">Models</a></article>
<article class="part" data-pose="tools"><h3 data-decrypt>Tools</h3><p>Async Rust functions. Their argument types become the schema the model sees, and bad arguments never reach your code.</p><a href="tools/">Tools</a></article>
<article class="part" data-pose="approval"><h3 data-decrypt>Approval</h3><p>A tool can ask a person before it runs. The question is stored like any other event, so the answer can come an hour later.</p><a href="tools/confirmation/">Approval and long-running tools</a></article>
<article class="part" data-pose="event"><h3 data-decrypt>Event</h3><p>A message, a call, a result, a reply. Each carries the state it changes, and both are stored together or not at all.</p><a href="get-started/concepts/">Key concepts</a></article>
<article class="part" data-pose="session"><h3 data-decrypt>Session</h3><p>The events in order, and the state they add up to. Keep it in memory, in SQLite or in PostgreSQL.</p><a href="sessions/">Sessions</a></article>
</div>
</section>

<section class="run clear" aria-labelledby="session" data-pose="run">
<div class="wrap">
<div class="console" id="console">
<h2 id="session" data-decrypt>Run it here</h2>
<p class="console__about">This is adkit, compiled to WebAssembly. Each card filed in the drawer is an event it stored. Only the model is a stand-in: it follows <a href="https://github.com/obstinix/adk-rust/blob/main/playground/src/script.rs">a short script</a>, so nothing leaves your browser.</p>
<p class="console__now" data-now data-from role="status">Order A-1042 has shipped and is travelling by rail.</p>
<div class="console__controls">
<div class="console__ask" data-ask hidden>
<button class="key key--stop" type="button" data-answer="yes">Approve</button>
<button class="key" type="button" data-answer="no">Reject</button>
</div>
<div class="console__say">
<button class="key" type="button" data-say="Where is A-1042?" disabled>Where is A-1042?</button>
<button class="key" type="button" data-say="Refund 120 euros for A-1042" disabled>Refund 120 euros for A-1042</button>
</div>
<form class="console__form">
<label class="visually-hidden" for="say">Message to the shop agent</label>
<input id="say" type="text" maxlength="200" autocomplete="off" placeholder="Write to the shop agent">
<button class="key key--primary" type="submit" data-send disabled>Send</button>
</form>
</div>
<div class="inspect">
<div class="inspect__tabs" role="tablist" aria-label="What to look at">
<button type="button" role="tab" id="tab-events" aria-controls="pane-events" aria-selected="true" data-tab="events">Events <span data-count>4</span></button>
<button type="button" role="tab" id="tab-event" aria-controls="pane-event" aria-selected="false" tabindex="-1" data-tab="event">Stored as</button>
<button type="button" role="tab" id="tab-state" aria-controls="pane-state" aria-selected="false" tabindex="-1" data-tab="state">State</button>
<button type="button" role="tab" id="tab-request" aria-controls="pane-request" aria-selected="false" tabindex="-1" data-tab="request">Sent to the model</button>
</div>
<div class="inspect__pane" id="pane-events" role="tabpanel" aria-labelledby="tab-events">
<ol class="register__rows" data-rows>
<li><button type="button" data-event="1"><span class="register__n">1</span><span class="register__who">user</span><span class="register__kind">message</span><span class="register__text">Where is A-1042?</span></button></li>
<li><button type="button" data-event="2"><span class="register__n">2</span><span class="register__who">shop</span><span class="register__kind">call</span><span class="register__text">lookup_order({"order": "A-1042"})</span></button></li>
<li><button type="button" data-event="3"><span class="register__n">3</span><span class="register__who">shop</span><span class="register__kind">result</span><span class="register__text">{"carrier": "rail", "order": "A-1042", "status": "shipped"}</span><span class="register__state">order = "A-1042"</span></button></li>
<li><button type="button" data-event="4"><span class="register__n">4</span><span class="register__who">shop</span><span class="register__kind">reply</span><span class="register__text">Order A-1042 has shipped and is travelling by rail.</span></button></li>
</ol>
</div>
<div class="inspect__pane" id="pane-event" role="tabpanel" aria-labelledby="tab-event" tabindex="0" hidden><pre data-detail>Select an event to see it as it is stored.</pre></div>
<div class="inspect__pane" id="pane-state" role="tabpanel" aria-labelledby="tab-state" tabindex="0" hidden><pre data-state>{
  "order": "A-1042"
}</pre></div>
<div class="inspect__pane" id="pane-request" role="tabpanel" aria-labelledby="tab-request" tabindex="0" hidden><pre data-request>Nothing yet.</pre></div>
<div class="inspect__foot"><button type="button" class="plain-key" data-drop disabled>Drop the turn</button><button type="button" class="plain-key" data-reset disabled>Start again</button></div>
</div>
</div>
</div>
</section>

<section class="cases clear" aria-labelledby="interruptions">
<div class="wrap">
<div class="inside__head" data-pose="still">
<h2 id="interruptions" data-decrypt>When a turn is interrupted</h2>
</div>
<article class="part" data-pose="drop"><h3 data-decrypt>Someone closes the tab</h3><p>The turn is cancelled, down to the tool that is running. The half-finished call stays in the session but is not sent to the model, so the next turn starts clean.</p><div class="part__links"><button type="button" class="key" data-run="drop" disabled>Run this case</button><a href="runtime/streaming/">How cancelling works</a></div></article>
<article class="part" data-pose="ask"><h3 data-decrypt>A person has to decide</h3><p>The turn ends with an open question. The answer can come after a restart, if the session is in a database. The tool then runs with the arguments the person saw.</p><div class="part__links"><button type="button" class="key" data-run="ask" disabled>Run this case</button><a href="tools/confirmation/">How approval works</a></div></article>
<article class="part" data-pose="two"><h3 data-decrypt>Two messages arrive at once</h3><p>The second is refused with an error you can handle, or held until the first turn is done. You choose which.</p><div class="part__links"><a href="runtime/">How turns are ordered</a></div></article>
</div>
</section>

<section class="flows" aria-labelledby="flows">
<div class="flows__pin">
<div class="wrap flows__head"><h2 id="flows" data-decrypt>Many agents, four shapes</h2></div>
<div class="flows__strip">
<article class="flow" data-flow="sequence"><div class="flow__sheet"></div><h3>In order</h3><p><code>SequentialAgent</code> runs its agents one after the other. Each sees what the ones before it left in the session.</p><a href="agents/workflow-agents/#sequential">Sequential</a></article>
<article class="flow" data-flow="parallel"><div class="flow__sheet"></div><h3>At the same time</h3><p><code>ParallelAgent</code> gives each agent its own branch, so they do not see each other’s messages. Their events arrive as they are produced.</p><a href="agents/workflow-agents/#parallel">Parallel</a></article>
<article class="flow" data-flow="loop"><div class="flow__sheet"></div><h3>Again, until it is done</h3><p><code>LoopAgent</code> repeats until an agent calls <code>exit_loop</code> or <code>max_iterations</code> passes.</p><a href="agents/workflow-agents/#loop">Loop</a></article>
<article class="flow" data-flow="graph"><div class="flow__sheet"></div><h3>Any other way</h3><p>A graph workflow routes between functions, tools and agents, fans out, joins, retries, and waits for people.</p><a href="graphs/">Graph workflows</a></article>
</div>
</div>
</section>

<section class="agent" aria-labelledby="the-agent">
<div class="wrap agent__grid">
<div class="agent__text">
<h2 id="the-agent" data-decrypt>The agent you just ran</h2>
<ul class="agent__notes">
<li data-lines="6-15"><a href="tools/function-tools/">Tools are functions.</a> Their argument types become the schema the model sees, and bad arguments never reach your code.</li>
<li data-lines="23-23"><a href="sessions/state/">State travels with the event.</a> It is stored together with the tool’s result, or not at all.</li>
<li data-lines="37-37"><a href="tools/confirmation/">Ask first, when it matters.</a> Refunds over 50 euros wait for you.</li>
<li data-lines="40-40"><a href="models/">Any model.</a> Gemini, OpenAI, compatible servers, Claude, or your own <code>Model</code>, like the script behind this page.</li>
</ul>
</div>
<div class="agent__code" markdown>

```rust
--8<-- "playground/src/shop.rs:agent"
```

</div>
</div>
</section>

<section class="parts clear" aria-labelledby="parts" data-pose="features">
<div class="wrap">
<div class="parts__panel">
<h2 id="parts" data-decrypt>Plug in what you need</h2>
<p>The core has agents, workflows, graphs, sessions, memory and plugins. It needs no feature and no particular async runtime.</p>
<form class="features" aria-labelledby="parts">
<fieldset><legend>Models</legend><label class="feature"><input type="checkbox" name="gemini" data-needs="1.85" checked><span class="feature__name">gemini</span><span class="feature__text">The Gemini API. On by default.</span></label><label class="feature"><input type="checkbox" name="vertex" data-needs="1.93"><span class="feature__name">vertex</span><span class="feature__text">Gemini on Vertex AI, with Google credentials.</span></label><label class="feature"><input type="checkbox" name="openai" data-needs="1.85"><span class="feature__name">openai</span><span class="feature__text">OpenAI and compatible servers: Ollama, vLLM, OpenRouter.</span></label><label class="feature"><input type="checkbox" name="anthropic" data-needs="1.94.1"><span class="feature__name">anthropic</span><span class="feature__text">Claude, through Anthropic’s Rust SDK.</span></label></fieldset><fieldset><legend>Storage</legend><label class="feature"><input type="checkbox" name="sqlite" data-needs="1.94"><span class="feature__name">sqlite</span><span class="feature__text">Sessions in SQLite.</span></label><label class="feature"><input type="checkbox" name="postgres" data-needs="1.94"><span class="feature__name">postgres</span><span class="feature__text">Sessions in PostgreSQL.</span></label><label class="feature"><input type="checkbox" name="file-artifacts" data-needs="1.85"><span class="feature__name">file-artifacts</span><span class="feature__text">Versioned files on disk.</span></label></fieldset><fieldset><legend>Protocols</legend><label class="feature"><input type="checkbox" name="mcp" data-needs="1.88"><span class="feature__name">mcp</span><span class="feature__text">Tools from MCP servers, over stdio or HTTP.</span></label><label class="feature"><input type="checkbox" name="a2a" data-needs="1.85"><span class="feature__name">a2a</span><span class="feature__text">Serve agents and call remote ones.</span></label></fieldset><fieldset><legend>Quality</legend><label class="feature"><input type="checkbox" name="testing" data-needs="1.85"><span class="feature__name">testing</span><span class="feature__text">A scripted model for your tests.</span></label><label class="feature"><input type="checkbox" name="eval" data-needs="1.85"><span class="feature__name">eval</span><span class="feature__text">ADK eval sets and two deterministic metrics.</span></label><label class="feature"><input type="checkbox" name="otel" data-needs="1.85"><span class="feature__name">otel</span><span class="feature__text">OpenTelemetry export of the spans.</span></label></fieldset>
<div class="features__out">
<code id="feature-command" aria-live="polite">cargo add adkit --git https://github.com/obstinix/adk-rust</code>
<button type="button" class="key key--primary" data-copy="feature-command" aria-label="Copy the install command">Copy</button>
<p>Needs Rust <span data-rust>1.85</span> or newer. Version 0.2.0 installs from GitHub until it is on crates.io.</p>
</div>
</form>
</div>
</div>
</section>

<section class="relation" aria-labelledby="relation-to-adk">
<div class="wrap relation__grid">
<div>
<h2 id="relation-to-adk" data-decrypt>Checked against Google’s ADK</h2>
<p>In CI, ADK for Python loads the sessions adkit writes, and the two talk to each other over A2A. adkit is independent of Google.</p>
<p><a href="reference/compatibility/">The full compatibility report</a></p>
</div>
<dl>
<div><dt>Same as ADK</dt><dd>The runner loop and events, state scopes, LLM agents and callbacks, tool approval, workflow agents and transfer, graph routing, joins and retries</dd></div>
<div><dt>Made for Rust</dt><dd>Builders, streams and <code>Result</code>, the Gemini client, and spans named after OpenTelemetry’s GenAI conventions</dd></div>
<div><dt>Added</dt><dd>OpenAI-compatible and Claude clients, cancelling a turn by dropping it, one turn at a time per session</dd></div>
<div><dt>Partial</dt><dd>Human input in graphs, compaction, MCP (tools only), A2A (no push notifications), evaluation (two metrics)</dd></div>
<div><dt>Not yet</dt><dd>Live audio, code executors, nested workflows</dd></div>
</dl>
</div>
</section>

<section class="closing clear" aria-labelledby="start" data-pose="closing">
<div class="wrap closing__grid">
<h2 id="start" data-decrypt>Build one with a real model</h2>
<p>The quickstart builds an agent with a tool, runs it on Gemini with your API key, and tests it with a scripted model that needs none.</p>
<div class="closing__keys">
<a class="key key--primary" href="get-started/quickstart/">Get started</a>
<a class="key" href="reference/examples/">Examples</a>
<a class="key" href="reference/api/">API reference</a>
</div>
</div>
</section>
