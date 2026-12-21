---
title: adkit, the Agent Development Kit for Rust
description: adkit implements the architecture of Google's Agent Development Kit (ADK) in Rust. Agents, tools, graph workflows and sessions, with every event stored before the agent continues.
template: home.html
hide:
  - navigation
  - toc
  - footer
---

<section class="hero" aria-labelledby="hero-title">
<div class="wrap hero__grid">
<div class="hero__text">
<h1 id="hero-title" class="hero__title" tabindex="-1">ADK's architecture, in Rust.</h1>
<p class="hero__lead">Agents, tools and graph workflows that store every event before continuing.</p>
<div class="actions">
<a class="key key--primary" href="get-started/quickstart/">Read the quickstart</a>
<a class="key" href="https://github.com/obstinix/adk-rust">View on GitHub</a>
</div>
<div class="cmd">
<code class="cmd__text" id="install-command">cargo add adkit --git https://github.com/obstinix/adk-rust</code>
<button type="button" class="cmd__copy" data-copy="install-command" aria-label="Copy the install command">Copy</button>
</div>
<p class="hero__note">Version 0.2.0, installed from GitHub until it is published on crates.io.</p>
</div>

<figure class="ledger" aria-labelledby="ledger-title" data-ledger>
<div class="ledger__head">
<span class="ledger__title" id="ledger-title">One turn, as the session stores it</span>
<span class="ledger__count"><span data-ledger-count>4</span> <span data-ledger-noun>events</span> stored</span>
</div>
<div class="ledger__body">
<canvas class="ledger__field" aria-hidden="true"></canvas>
<div class="ledger__rule" aria-hidden="true"><span>Runner</span></div>
<ol class="ledger__rows">
<li class="ledger__row" data-row="0"><span class="ledger__id">e-2</span><span class="ledger__who">user <em>text</em></span><code class="ledger__payload">What's the weather in Paris?</code><span class="ledger__mark">stored</span></li>
<li class="ledger__row" data-row="1"><span class="ledger__id">e-3</span><span class="ledger__who">weather_assistant <em>function call</em></span><code class="ledger__payload">get_weather({"city":"Paris"})</code><span class="ledger__mark">stored</span></li>
<li class="ledger__row" data-row="2"><span class="ledger__id">e-5</span><span class="ledger__who">weather_assistant <em>function response</em></span><code class="ledger__payload">{"city":"Paris","sky":"clear","temp_c":21}</code><span class="ledger__mark">stored</span></li>
<li class="ledger__row" data-row="3"><span class="ledger__id">e-6</span><span class="ledger__who">weather_assistant <em>final response</em></span><code class="ledger__payload">It's 21 °C and clear in Paris right now.</code><span class="ledger__mark">stored</span></li>
</ol>
<p class="ledger__dropped" role="status" data-ledger-dropped hidden></p>
</div>
<div class="ledger__foot">
<div class="ledger__controls">
<button type="button" class="key key--small" data-ledger-replay>Replay the turn</button>
<button type="button" class="key key--small key--quiet" data-ledger-drop disabled>Drop the stream</button>
</div>
<figcaption class="ledger__source">The <a href="#the-code-behind-the-ledger">quickstart agent</a>, recorded in CI with a scripted model. <a href="https://github.com/obstinix/adk-rust/blob/main/tests/snippets/landing.rs">The test</a>, <a href="assets/landing/turn.json">the stored JSON</a>.</figcaption>
</div>
</figure>
</div>
</section>

<section class="band" aria-labelledby="how-a-turn-runs">
<div class="wrap split">
<div class="split__text">
<h2 id="how-a-turn-runs">How a turn runs</h2>
<ol class="steps">
<li>The runner loads the session, or creates it.</li>
<li>It stores your message as an event.</li>
<li>It runs the agent, which calls models and tools and yields events.</li>
<li>Each event is stored, with its state changes, before the agent is polled again.</li>
<li>Dropping the stream cancels the turn. What was stored stays.</li>
</ol>
<p class="more"><a href="get-started/concepts/">Key concepts</a></p>
</div>
<figure class="diagram" aria-labelledby="diagram-caption">
<svg class="diagram__wide" viewBox="0 0 640 340" role="img" aria-labelledby="diagram-caption">
<g class="d-edges">
<path class="d-edge" data-step="1" d="M166 74H241"/><path class="d-head" d="M235 69l7 5-7 5"/>
<path class="d-edge" data-step="6" d="M245 98H170"/><path class="d-head" d="M176 93l-7 5 7 5"/>
<path class="d-edge" data-step="2" d="M395 74H470"/><path class="d-head" d="M464 69l7 5-7 5"/>
<path class="d-edge" data-step="4" d="M474 98H399"/><path class="d-head" d="M405 93l-7 5 7 5"/>
<path class="d-edge" data-step="3" d="M510 122V176"/><path class="d-edge" data-step="3" d="M588 122V176"/>
<path class="d-edge d-edge--store" data-step="5" d="M320 122V244"/><path class="d-head d-head--store" d="M315 238l5 7 5-7"/>
</g>
<g class="d-nodes">
<rect class="d-node" x="16" y="50" width="150" height="72" rx="8"/>
<rect class="d-node d-node--runner" x="245" y="50" width="150" height="72" rx="8"/>
<rect class="d-node" x="474" y="50" width="150" height="72" rx="8"/>
<rect class="d-node" x="474" y="176" width="72" height="56" rx="8"/>
<rect class="d-node" x="552" y="176" width="72" height="56" rx="8"/>
<rect class="d-node d-node--session" x="245" y="248" width="150" height="72" rx="8"/>
</g>
<g class="d-labels">
<text class="d-title" x="91" y="82" text-anchor="middle">Your app</text>
<text class="d-sub" x="91" y="102" text-anchor="middle">CLI, server, A2A</text>
<text class="d-title" x="320" y="82" text-anchor="middle">Runner</text>
<text class="d-sub" x="320" y="102" text-anchor="middle">one turn per message</text>
<text class="d-title" x="549" y="82" text-anchor="middle">Agent</text>
<text class="d-sub" x="549" y="102" text-anchor="middle">LlmAgent, Workflow</text>
<text class="d-title d-title--s" x="510" y="209" text-anchor="middle">Model</text>
<text class="d-title d-title--s" x="588" y="209" text-anchor="middle">Tools</text>
<text class="d-title" x="320" y="280" text-anchor="middle">Session</text>
<text class="d-sub" x="320" y="300" text-anchor="middle">memory, SQLite, Postgres</text>
<text class="d-edge-label" x="205" y="62" text-anchor="middle">message</text>
<text class="d-edge-label" x="205" y="116" text-anchor="middle">events</text>
<text class="d-edge-label" x="434" y="62" text-anchor="middle">run</text>
<text class="d-edge-label" x="434" y="116" text-anchor="middle">event</text>
<text class="d-edge-label d-edge-label--store" x="310" y="178" text-anchor="end">store the event</text>
<text class="d-edge-label d-edge-label--store" x="310" y="196" text-anchor="end">and its state,</text>
<text class="d-edge-label d-edge-label--store" x="310" y="214" text-anchor="end">then poll again</text>
</g>
</svg>
<svg class="diagram__tall" viewBox="0 0 320 520" role="img" aria-labelledby="diagram-caption">
<g class="d-edges">
<path class="d-edge" data-step="1" d="M60 76V146"/><path class="d-head" d="M55 140l5 7 5-7"/>
<path class="d-edge" data-step="6" d="M100 150V80"/><path class="d-head" d="M95 86l5-7 5 7"/>
<path class="d-edge" data-step="2" d="M60 206V286"/><path class="d-head" d="M55 280l5 7 5-7"/>
<path class="d-edge" data-step="4" d="M100 290V210"/><path class="d-head" d="M95 216l5-7 5 7"/>
<path class="d-edge" data-step="3" d="M48 346V420"/><path class="d-edge" data-step="3" d="M112 346V420"/>
<path class="d-edge d-edge--store" data-step="5" d="M160 178H204"/><path class="d-head d-head--store" d="M198 173l7 5-7 5"/>
</g>
<g class="d-nodes">
<rect class="d-node" x="10" y="16" width="150" height="60" rx="8"/>
<rect class="d-node d-node--runner" x="10" y="150" width="150" height="56" rx="8"/>
<rect class="d-node" x="10" y="290" width="150" height="56" rx="8"/>
<rect class="d-node" x="10" y="420" width="72" height="48" rx="8"/>
<rect class="d-node" x="88" y="420" width="72" height="48" rx="8"/>
<rect class="d-node d-node--session" x="208" y="150" width="102" height="56" rx="8"/>
</g>
<g class="d-labels">
<text class="d-title" x="85" y="44" text-anchor="middle">Your app</text>
<text class="d-sub" x="85" y="63" text-anchor="middle">CLI, server, A2A</text>
<text class="d-title" x="85" y="184" text-anchor="middle">Runner</text>
<text class="d-title" x="85" y="324" text-anchor="middle">Agent</text>
<text class="d-title d-title--s" x="46" y="449" text-anchor="middle">Model</text>
<text class="d-title d-title--s" x="124" y="449" text-anchor="middle">Tools</text>
<text class="d-title" x="259" y="184" text-anchor="middle">Session</text>
<text class="d-edge-label" x="54" y="116" text-anchor="end">message</text>
<text class="d-edge-label" x="106" y="116">events</text>
<text class="d-edge-label" x="54" y="252" text-anchor="end">run</text>
<text class="d-edge-label" x="106" y="252">event</text>
<text class="d-edge-label d-edge-label--store" x="208" y="230">store, then</text>
<text class="d-edge-label d-edge-label--store" x="208" y="247">poll again</text>
</g>
</svg>
<figcaption id="diagram-caption">Your app sends a message; the runner runs the agent, which calls models and tools. Each event the agent yields is stored in the session, with its state changes, before the runner polls the agent again.</figcaption>
</figure>
</div>
</section>

<section class="plain" aria-labelledby="the-code-behind-the-ledger">
<div class="wrap code-split">
<div class="code-split__text">
<h2 id="the-code-behind-the-ledger">The code behind the ledger</h2>
<p>This is the agent whose turn is recorded above. The test runs it with a scripted model and checks every stored event against the page.</p>
<ul class="refs">
<li><span class="refs__id">e-2</span><span>the message you pass to <code>run</code>, stored before the agent starts</span></li>
<li><span class="refs__id">e-3</span><span>the model's call to <code>get_weather</code></span></li>
<li><span class="refs__id">e-5</span><span>the tool's result</span></li>
<li><span class="refs__id">e-6</span><span>the final reply</span></li>
</ul>
<p class="more"><a href="get-started/quickstart/">Run it with Gemini in the quickstart</a></p>
</div>
<div class="code-split__code" markdown>

```rust
--8<-- "tests/snippets/landing.rs:agent"
```

```rust
--8<-- "tests/snippets/landing.rs:run"
```

</div>
</div>
</section>

<section class="band" aria-labelledby="one-crate">
<div class="wrap">
<div class="section-head">
<h2 id="one-crate">One crate. Turn on what you use.</h2>
<p>Pick features to build the install command. The core needs no feature and no async runtime.</p>
</div>
<form class="features" data-features aria-labelledby="one-crate">
<table class="features__table">
<thead><tr><th scope="col">Feature</th><th scope="col">Adds</th><th scope="col" class="num">Rust</th></tr></thead>
<tbody>
<tr><td><label class="flag"><input type="checkbox" checked disabled data-feature=""> core</label></td><td>Agents, workflows, graph workflows, the runner, sessions, artifacts, memory, plugins</td><td class="num">1.85</td></tr>
<tr><td><label class="flag"><input type="checkbox" checked data-feature="gemini" data-default data-rust="1.85"> gemini</label></td><td>The Gemini API client (on by default)</td><td class="num">1.85</td></tr>
<tr><td><label class="flag"><input type="checkbox" data-feature="vertex" data-rust="1.93"> vertex</label></td><td>Gemini on Vertex AI with Google credentials</td><td class="num">1.93</td></tr>
<tr><td><label class="flag"><input type="checkbox" data-feature="openai" data-rust="1.85"> openai</label></td><td>OpenAI and compatible servers: Ollama, vLLM, OpenRouter</td><td class="num">1.85</td></tr>
<tr><td><label class="flag"><input type="checkbox" data-feature="anthropic" data-rust="1.94.1"> anthropic</label></td><td>Claude, through Anthropic's Rust SDK</td><td class="num">1.94.1</td></tr>
<tr><td><label class="flag"><input type="checkbox" data-feature="mcp" data-rust="1.88"> mcp</label></td><td>Tools from MCP servers, over stdio or HTTP</td><td class="num">1.88</td></tr>
<tr><td><label class="flag"><input type="checkbox" data-feature="sqlite" data-rust="1.94"> sqlite</label></td><td>Sessions in SQLite</td><td class="num">1.94</td></tr>
<tr><td><label class="flag"><input type="checkbox" data-feature="postgres" data-rust="1.94"> postgres</label></td><td>Sessions in PostgreSQL</td><td class="num">1.94</td></tr>
<tr><td><label class="flag"><input type="checkbox" data-feature="file-artifacts" data-rust="1.85"> file-artifacts</label></td><td>Versioned artifacts on disk</td><td class="num">1.85</td></tr>
<tr><td><label class="flag"><input type="checkbox" data-feature="a2a" data-rust="1.85"> a2a</label></td><td>Serve agents and call remote ones over A2A</td><td class="num">1.85</td></tr>
<tr><td><label class="flag"><input type="checkbox" data-feature="otel" data-rust="1.85"> otel</label></td><td>OpenTelemetry export of the tracing spans</td><td class="num">1.85</td></tr>
<tr><td><label class="flag"><input type="checkbox" data-feature="eval" data-rust="1.85"> eval</label></td><td>ADK eval sets and their two deterministic metrics</td><td class="num">1.85</td></tr>
<tr><td><label class="flag"><input type="checkbox" data-feature="testing" data-rust="1.85"> testing</label></td><td>A scripted mock model for tests</td><td class="num">1.85</td></tr>
</tbody>
</table>
<div class="features__out">
<div class="cmd cmd--wide">
<code class="cmd__text" id="feature-command" aria-live="polite">cargo add adkit --git https://github.com/obstinix/adk-rust</code>
<button type="button" class="cmd__copy" data-copy="feature-command" aria-label="Copy this install command">Copy</button>
</div>
<p class="features__rust" aria-live="polite">Needs Rust <span data-rust-out>1.85</span> or newer.</p>
<p class="more"><a href="reference/cargo-features/">Cargo features</a></p>
</div>
</form>
</div>
</section>

<section class="plain" aria-labelledby="workflows-that-wait">
<div class="wrap split split--flip">
<div class="split__text">
<h2 id="workflows-that-wait">Workflows that wait for a person</h2>
<p>A graph workflow routes on each node's output. A node can stop to ask for approval; the next message resumes it, even after a restart with a persistent session service.</p>
<figure class="graph" aria-label="The expense workflow: check routes small amounts to pay and large ones to review, which waits for a person and routes approved expenses to pay and rejected ones to refuse.">
<svg viewBox="0 0 484 196" aria-hidden="true">
<path class="d-edge" d="M62 98H104"/><path class="d-head" d="M98 93l7 5-7 5"/>
<path class="d-edge" d="M176 88L246 52"/><path class="d-head" d="M238 51l9 0-4 8"/>
<path class="d-edge" d="M176 108L246 144"/><path class="d-head" d="M243 136l4 8-9 0"/>
<path class="d-edge" d="M282 136V64"/><path class="d-head" d="M277 70l5-7 5 7"/>
<path class="d-edge" d="M318 156H398"/><path class="d-head" d="M392 151l7 5-7 5"/>
<rect class="d-node" x="10" y="78" width="52" height="40" rx="8"/>
<rect class="d-node" x="106" y="78" width="70" height="40" rx="8"/>
<rect class="d-node" x="246" y="22" width="72" height="40" rx="8"/>
<rect class="d-node d-node--wait" x="246" y="136" width="72" height="40" rx="8"/>
<rect class="d-node" x="400" y="136" width="74" height="40" rx="8"/>
<text class="d-sub" x="36" y="102" text-anchor="middle">START</text>
<text class="d-title d-title--s" x="141" y="103" text-anchor="middle">check</text>
<text class="d-title d-title--s" x="282" y="47" text-anchor="middle">pay</text>
<text class="d-title d-title--s" x="282" y="161" text-anchor="middle">review</text>
<text class="d-title d-title--s" x="437" y="161" text-anchor="middle">refuse</text>
<text class="d-edge-label" x="196" y="58">small</text>
<text class="d-edge-label" x="188" y="150">large</text>
<text class="d-edge-label" x="290" y="104">approved</text>
<text class="d-edge-label" x="358" y="146" text-anchor="middle">rejected</text>
</svg>
</figure>
<p class="more"><a href="graphs/human-input/">Human input in graph workflows</a></p>
</div>
<figure class="transcript" aria-labelledby="transcript-caption">
<pre><code><span class="t-in">&gt; $42</span>
  Paid $42.00.
<span class="t-in">&gt; $250</span>
  <span class="t-ask">[expenses asks] Approve an expense of $250.00? (yes/no)</span>
<span class="t-in">&gt; yes</span>
  Paid $250.00.
<span class="t-in">&gt; $900</span>
  <span class="t-ask">[expenses asks] Approve an expense of $900.00? (yes/no)</span>
<span class="t-in">&gt; no</span>
  The $900.00 expense was rejected.</code></pre>
<figcaption id="transcript-caption"><code>cargo run --example graph_approval</code>, no API key needed.</figcaption>
</figure>
</div>
</section>

<section class="band" aria-labelledby="relation-to-adk">
<div class="wrap">
<div class="section-head">
<h2 id="relation-to-adk">Same model as ADK. Not an official SDK.</h2>
<p>adkit is an independent community project, not developed or endorsed by Google. Its events, sessions and eval sets use ADK Python's JSON, checked in both directions in CI.</p>
</div>
<table class="compat">
<tbody>
<tr><th scope="row"><span class="status status--same">Same as ADK</span></th><td>The runner loop and events, state scopes, LLM agents and callbacks, workflow agents and transfer, graph routing, joins and retries</td></tr>
<tr><th scope="row"><span class="status status--adapted">Adapted for Rust</span></th><td>Builders, async streams and <code>Result</code>; the Gemini client; tracing spans named after the OpenTelemetry GenAI conventions</td></tr>
<tr><th scope="row"><span class="status status--extension">Added</span></th><td>OpenAI-compatible and Claude clients; dropping a turn's stream cancels it</td></tr>
<tr><th scope="row"><span class="status status--partial">Partial</span></th><td>Human input in graphs, compaction, MCP (tools only), A2A (no push notifications), evaluation (two metrics)</td></tr>
<tr><th scope="row"><span class="status status--missing">Not yet</span></th><td>Long-running tools, tool confirmation, live audio, code executors, nested workflows</td></tr>
</tbody>
</table>
<p class="more"><a href="reference/compatibility/">The compatibility report</a></p>
</div>
</section>

<section class="closing" aria-labelledby="start">
<div class="wrap closing__grid">
<h2 id="start">Start with the quickstart.</h2>
<div>
<p>Build an agent with a tool, run it against Gemini, and test it without an API key.</p>
<div class="actions">
<a class="key key--primary" href="get-started/quickstart/">Read the quickstart</a>
<a class="key" href="reference/examples/">Examples</a>
<a class="key" href="api/adkit/">API reference</a>
</div>
</div>
</div>
</section>
