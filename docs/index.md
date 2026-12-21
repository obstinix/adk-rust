---
title: adkit, agents in Rust that keep their place
description: adkit is an independent Rust implementation of the architecture of Google's Agent Development Kit (ADK). Every step of a turn is stored before the next one runs, so an agent can wait for a person, be dropped halfway, and carry on.
template: home.html
hide:
  - navigation
  - toc
  - footer
---

<section class="hero" aria-labelledby="hero-title">
<div class="wrap hero__head">
<h1 id="hero-title" class="hero__title" tabindex="-1">Agents that keep their place.</h1>
<p class="hero__lead">adkit is an independent Rust implementation of the architecture of Google’s Agent Development Kit. Every step is stored before the next one runs.</p>
<div class="hero__actions">
<a class="key key--primary" href="get-started/quickstart/">Read the quickstart</a>
<a class="key" href="https://github.com/obstinix/adk-rust">View on GitHub</a>
</div>
</div>

<div class="wrap console" id="console">
<div class="console__board">
<p class="console__now" data-now data-from role="status">Order A-1042 has shipped and is travelling by rail.</p>
<div class="chart">
<div class="chart__places" aria-hidden="true"><span>You</span><span>Session</span><span>Model</span><span>Tool</span></div>
<div class="chart__scroll" tabindex="0" role="region" aria-label="Chart of the turn. The stored events are listed below it.">
<svg aria-hidden="true"><path class="chart__line" d="M14 29L24 29L54 87L84 145L194 145L224 87L274 203L509 203L559 87L589 145L804 145L834 87L864 29"/><circle class="chart__end" cx="14" cy="29" r="5"/><g class="chart__mark"><circle cx="54" cy="87" r="12"/><text class="chart__number" x="54" y="91.5" text-anchor="middle">1</text><text class="chart__label" x="56" y="66" text-anchor="start">message</text></g><g class="chart__mark"><circle cx="224" cy="87" r="12"/><text class="chart__number" x="224" y="91.5" text-anchor="middle">2</text><text class="chart__label" x="224" y="66" text-anchor="middle">call</text></g><g class="chart__mark"><circle cx="559" cy="87" r="12"/><text class="chart__number" x="559" y="91.5" text-anchor="middle">3</text><text class="chart__label" x="559" y="66" text-anchor="middle">result</text></g><g class="chart__mark"><circle cx="834" cy="87" r="12"/><text class="chart__number" x="834" y="91.5" text-anchor="middle">4</text><text class="chart__label" x="832" y="66" text-anchor="end">reply</text></g><circle class="chart__end" cx="864" cy="29" r="5"/></svg>
</div>
</div>
<div class="console__controls">
<form class="console__form">
<label class="visually-hidden" for="say">Message to the shop agent</label>
<input id="say" type="text" maxlength="200" autocomplete="off" placeholder="Write to the shop agent">
<button class="key key--primary" type="submit" data-send disabled>Send</button>
</form>
<button class="key" type="button" data-drop disabled>Drop the turn</button>
<div class="console__ask" data-ask hidden>
<button class="key key--primary" type="button" data-answer="yes">Approve</button>
<button class="key" type="button" data-answer="no">Reject</button>
</div>
<div class="console__say">
<button type="button" data-say="Where is A-1042?" disabled>Where is A-1042?</button>
<button type="button" data-say="Refund 120 euros for A-1042" disabled>Refund 120 euros for A-1042</button>
</div>
</div>
</div>

<div class="console__session">
<div class="register">
<div class="register__head">
<h2 id="session">The session holds <span data-count>4</span> events</h2>
<button type="button" class="plain-key" data-reset disabled>Start again</button>
</div>
<ol class="register__rows" data-rows>
<li><button type="button" data-event="1"><span class="register__n">1</span><span class="register__who">user</span><span class="register__kind">message</span><span class="register__text">Where is A-1042?</span></button></li>
<li><button type="button" data-event="2"><span class="register__n">2</span><span class="register__who">shop</span><span class="register__kind">call</span><span class="register__text">lookup_order({"order": "A-1042"})</span></button></li>
<li><button type="button" data-event="3"><span class="register__n">3</span><span class="register__who">shop</span><span class="register__kind">result</span><span class="register__text">{"carrier": "rail", "order": "A-1042", "status": "shipped"}</span><span class="register__state">order = "A-1042"</span></button></li>
<li><button type="button" data-event="4"><span class="register__n">4</span><span class="register__who">shop</span><span class="register__kind">reply</span><span class="register__text">Order A-1042 has shipped and is travelling by rail.</span></button></li>
</ol>
<p class="register__about">This is adkit itself, compiled to WebAssembly and running on this page. Only the model is a stand-in: it follows <a href="https://github.com/obstinix/adk-rust/blob/main/playground/src/script.rs">a short script</a>, so nothing leaves your browser.</p>
</div>
<div class="inspect">
<div class="inspect__tabs" role="tablist" aria-label="What to look at">
<button type="button" role="tab" id="tab-event" aria-controls="pane-event" aria-selected="true" data-tab="event">Stored event</button>
<button type="button" role="tab" id="tab-state" aria-controls="pane-state" aria-selected="false" tabindex="-1" data-tab="state">State</button>
<button type="button" role="tab" id="tab-request" aria-controls="pane-request" aria-selected="false" tabindex="-1" data-tab="request">Sent to the model</button>
</div>
<div class="inspect__pane" id="pane-event" role="tabpanel" aria-labelledby="tab-event" tabindex="0"><pre data-detail>Select an event to see it as it is stored.</pre></div>
<div class="inspect__pane" id="pane-state" role="tabpanel" aria-labelledby="tab-state" tabindex="0" hidden><pre data-state>{
  "order": "A-1042"
}</pre></div>
<div class="inspect__pane" id="pane-request" role="tabpanel" aria-labelledby="tab-request" tabindex="0" hidden><pre data-request>Nothing yet.</pre></div>
</div>
</div>
</div>
</section>

<section class="cases" aria-labelledby="interruptions">
<div class="wrap">
<h2 id="interruptions">Agents get interrupted. The session does not lose track.</h2>

<div class="case">
<div class="case__chart" tabindex="0" role="region" aria-label="Chart: a turn is dropped while its tool runs; the next message gets a normal reply."><svg class="chart__small" viewBox="0 -8 820 192" aria-hidden="true"><path class="chart__row" d="M96 23H820"/><text class="chart__place" x="0" y="28">You</text><path class="chart__row chart__row--session" d="M96 69H820"/><text class="chart__place" x="0" y="74">Session</text><path class="chart__row" d="M96 115H820"/><text class="chart__place" x="0" y="120">Model</text><path class="chart__row" d="M96 161H820"/><text class="chart__place" x="0" y="166">Tool</text><path class="chart__line" d="M112 23L118 23L136 69L154 115L194 115L212 69L220 69L247 161L317 161"/><path class="chart__line" d="M417 23L423 23L441 69L459 115L529 115L547 69L565 23"/><circle class="chart__end" cx="112" cy="23" r="5"/><g class="chart__mark"><circle cx="136" cy="69" r="12"/><text class="chart__number" x="136" y="73.5" text-anchor="middle">1</text><text class="chart__label" x="138" y="51" text-anchor="start">message</text></g><g class="chart__mark"><circle cx="220" cy="69" r="12"/><text class="chart__number" x="220" y="73.5" text-anchor="middle">2</text><text class="chart__label" x="220" y="51" text-anchor="middle">call</text></g><path class="chart__stop" d="M317 148V174"/><text class="chart__note" x="327" y="151">dropped</text><circle class="chart__end" cx="417" cy="23" r="5"/><g class="chart__mark"><circle cx="441" cy="69" r="12"/><text class="chart__number" x="441" y="73.5" text-anchor="middle">3</text><text class="chart__label" x="443" y="51" text-anchor="start">message</text></g><g class="chart__mark"><circle cx="547" cy="69" r="12"/><text class="chart__number" x="547" y="73.5" text-anchor="middle">4</text><text class="chart__label" x="545" y="51" text-anchor="end">reply</text></g><circle class="chart__end" cx="565" cy="23" r="5"/></svg></div>
<div class="case__text">
<h3>Someone closes the tab</h3>
<p>Drop the stream and the turn is cancelled, down to the tool that is running. The next turn starts clean: the half-finished call stays in the session but is not sent to the model.</p>
<div class="case__links"><button type="button" class="key" data-run="drop" disabled>Run this case</button><a href="runtime/streaming/">Streaming and cancellation</a></div>
</div>
</div>

<div class="case">
<div class="case__chart" tabindex="0" role="region" aria-label="Chart: a tool call asks for approval and the turn ends; an hour later the approval starts a turn that runs the tool and replies."><svg class="chart__small" viewBox="0 -8 820 192" aria-hidden="true"><path class="chart__row" d="M96 23H820"/><text class="chart__place" x="0" y="28">You</text><path class="chart__row chart__row--session" d="M96 69H820"/><text class="chart__place" x="0" y="74">Session</text><path class="chart__row" d="M96 115H820"/><text class="chart__place" x="0" y="120">Model</text><path class="chart__row" d="M96 161H820"/><text class="chart__place" x="0" y="166">Tool</text><path class="chart__line" d="M112 23L118 23L136 69L154 115L194 115L212 69L220 69L304 69L388 69L406 23L414 23"/><path class="chart__line" d="M564 23L582 69L609 161L659 161L686 69L704 115L744 115L762 69L770 69L788 23"/><circle class="chart__end" cx="112" cy="23" r="5"/><g class="chart__mark"><circle cx="136" cy="69" r="12"/><text class="chart__number" x="136" y="73.5" text-anchor="middle">1</text><text class="chart__label" x="138" y="51" text-anchor="start">message</text></g><g class="chart__mark"><circle cx="220" cy="69" r="12"/><text class="chart__number" x="220" y="73.5" text-anchor="middle">2</text><text class="chart__label" x="220" y="51" text-anchor="middle">call</text></g><g class="chart__mark"><circle cx="304" cy="69" r="12"/><text class="chart__number" x="304" y="73.5" text-anchor="middle">3</text><text class="chart__label" x="304" y="51" text-anchor="middle">asks you</text></g><g class="chart__mark"><circle cx="388" cy="69" r="12"/><text class="chart__number" x="388" y="73.5" text-anchor="middle">4</text><text class="chart__label" x="386" y="51" text-anchor="end">held</text></g><circle class="chart__lamp" cx="414" cy="23" r="8"/><path class="chart__pause" d="M422 23H564"/><text class="chart__note" x="432" y="12">an hour, or a restart</text><g class="chart__mark"><circle cx="582" cy="69" r="12"/><text class="chart__number" x="582" y="73.5" text-anchor="middle">5</text><text class="chart__label" x="584" y="51" text-anchor="start">approved</text></g><g class="chart__mark"><circle cx="686" cy="69" r="12"/><text class="chart__number" x="686" y="73.5" text-anchor="middle">6</text><text class="chart__label" x="686" y="51" text-anchor="middle">result</text></g><g class="chart__mark"><circle cx="770" cy="69" r="12"/><text class="chart__number" x="770" y="73.5" text-anchor="middle">7</text><text class="chart__label" x="768" y="51" text-anchor="end">reply</text></g><circle class="chart__end" cx="788" cy="23" r="5"/></svg></div>
<div class="case__text">
<h3>A person has to decide</h3>
<p>A tool can ask before it runs. The question is an event like any other, so the answer can come an hour later, or after a restart if the session is in a database. The tool then runs with the arguments the person saw.</p>
<div class="case__links"><button type="button" class="key" data-run="ask" disabled>Run this case</button><a href="tools/confirmation/">Approval and long-running tools</a></div>
</div>
</div>

<div class="case">
<div class="case__chart" tabindex="0" role="region" aria-label="Chart: a second message is held until the first turn has replied, then runs."><svg class="chart__small" viewBox="0 -8 820 192" aria-hidden="true"><path class="chart__row" d="M96 23H820"/><text class="chart__place" x="0" y="28">You</text><path class="chart__row chart__row--session" d="M96 69H820"/><text class="chart__place" x="0" y="74">Session</text><path class="chart__row" d="M96 115H820"/><text class="chart__place" x="0" y="120">Model</text><path class="chart__row" d="M96 161H820"/><text class="chart__place" x="0" y="166">Tool</text><path class="chart__line" d="M112 23L118 23L136 69L154 115L304 115L322 69L340 23"/><circle class="chart__end" cx="112" cy="23" r="5"/><g class="chart__mark"><circle cx="136" cy="69" r="12"/><text class="chart__number" x="136" y="73.5" text-anchor="middle">1</text><text class="chart__label" x="138" y="51" text-anchor="start">message</text></g><g class="chart__mark"><circle cx="322" cy="69" r="12"/><text class="chart__number" x="322" y="73.5" text-anchor="middle">2</text><text class="chart__label" x="320" y="51" text-anchor="end">reply</text></g><circle class="chart__end" cx="340" cy="23" r="5"/><circle class="chart__lamp" cx="212" cy="23" r="8"/><path class="chart__pause" d="M220 23H368"/><text class="chart__note" x="230" y="12">second message, held</text><path class="chart__line" d="M368.0 23L372 23L390 69L408 115L498 115L516 69L534 23"/><circle class="chart__end" cx="368.0" cy="23" r="5"/><g class="chart__mark"><circle cx="390" cy="69" r="12"/><text class="chart__number" x="390" y="73.5" text-anchor="middle">3</text><text class="chart__label" x="392" y="51" text-anchor="start">message</text></g><g class="chart__mark"><circle cx="516" cy="69" r="12"/><text class="chart__number" x="516" y="73.5" text-anchor="middle">4</text><text class="chart__label" x="514" y="51" text-anchor="end">reply</text></g><circle class="chart__end" cx="534" cy="23" r="5"/></svg></div>
<div class="case__text">
<h3>Two messages arrive at once</h3>
<p>A runner lets one turn at a time into a session. The second message is refused with an error you can handle, or held until the first turn is done. You choose which.</p>
<div class="case__links"><a href="runtime/">The runner</a></div>
</div>
</div>
</div>
</section>

<section class="agent" aria-labelledby="the-agent">
<div class="wrap agent__grid">
<div class="agent__text">
<h2 id="the-agent">This is the agent you just ran</h2>
<ul class="agent__notes">
<li data-lines="6-15"><a href="tools/function-tools/">Tools are functions.</a> Their argument types become the schema the model sees, and bad arguments never reach your code.</li>
<li data-lines="23-23"><a href="sessions/state/">State travels with the event.</a> It is stored together with the tool’s result, or not at all.</li>
<li data-lines="37-37"><a href="tools/confirmation/">Ask first, when it matters.</a> Refunds over 50 euros wait for you.</li>
<li data-lines="40-40"><a href="models/">Any model.</a> Gemini, OpenAI-compatible servers, Claude, or your own <code>Model</code>, like the script behind this page.</li>
</ul>
</div>
<div class="agent__code" markdown>

```rust
--8<-- "playground/src/shop.rs:agent"
```

</div>
</div>
</section>

<section class="parts" aria-labelledby="parts">
<div class="wrap">
<div class="parts__head">
<h2 id="parts">One crate. Take the parts you need.</h2>
<p>The core has agents, workflow agents, graph workflows, sessions, memory and plugins. It needs no feature and no particular async runtime.</p>
</div>
<form class="features" aria-labelledby="parts">
<fieldset><legend>Models</legend><label class="feature"><input type="checkbox" name="gemini" data-needs="1.85" checked><span class="feature__name">gemini</span><span class="feature__text">The Gemini API. On by default.</span></label><label class="feature"><input type="checkbox" name="vertex" data-needs="1.93"><span class="feature__name">vertex</span><span class="feature__text">Gemini on Vertex AI, with Google credentials.</span></label><label class="feature"><input type="checkbox" name="openai" data-needs="1.85"><span class="feature__name">openai</span><span class="feature__text">OpenAI and compatible servers: Ollama, vLLM, OpenRouter.</span></label><label class="feature"><input type="checkbox" name="anthropic" data-needs="1.94.1"><span class="feature__name">anthropic</span><span class="feature__text">Claude, through Anthropic’s Rust SDK.</span></label></fieldset><fieldset><legend>Storage</legend><label class="feature"><input type="checkbox" name="sqlite" data-needs="1.94"><span class="feature__name">sqlite</span><span class="feature__text">Sessions in SQLite.</span></label><label class="feature"><input type="checkbox" name="postgres" data-needs="1.94"><span class="feature__name">postgres</span><span class="feature__text">Sessions in PostgreSQL.</span></label><label class="feature"><input type="checkbox" name="file-artifacts" data-needs="1.85"><span class="feature__name">file-artifacts</span><span class="feature__text">Versioned files on disk.</span></label></fieldset><fieldset><legend>Protocols</legend><label class="feature"><input type="checkbox" name="mcp" data-needs="1.88"><span class="feature__name">mcp</span><span class="feature__text">Tools from MCP servers, over stdio or HTTP.</span></label><label class="feature"><input type="checkbox" name="a2a" data-needs="1.85"><span class="feature__name">a2a</span><span class="feature__text">Serve agents and call remote ones.</span></label></fieldset><fieldset><legend>Quality</legend><label class="feature"><input type="checkbox" name="testing" data-needs="1.85"><span class="feature__name">testing</span><span class="feature__text">A scripted model for your tests.</span></label><label class="feature"><input type="checkbox" name="eval" data-needs="1.85"><span class="feature__name">eval</span><span class="feature__text">ADK eval sets and two deterministic metrics.</span></label><label class="feature"><input type="checkbox" name="otel" data-needs="1.85"><span class="feature__name">otel</span><span class="feature__text">OpenTelemetry export of the spans.</span></label></fieldset>
<div class="features__out">
<code id="feature-command" aria-live="polite">cargo add adkit --git https://github.com/obstinix/adk-rust</code>
<button type="button" class="key key--primary" data-copy="feature-command" aria-label="Copy the install command">Copy</button>
<p>Needs Rust <span data-rust>1.85</span> or newer. Version 0.2.0 installs from GitHub until it is on crates.io.</p>
</div>
</form>
</div>
</section>

<section class="relation" aria-labelledby="relation-to-adk">
<div class="wrap relation__grid">
<div>
<h2 id="relation-to-adk">ADK’s model, checked against ADK</h2>
<p>adkit is a community project. Google does not develop, maintain or endorse it. In CI, ADK for Python loads the sessions adkit writes, and the two talk to each other over A2A.</p>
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

<section class="closing" aria-labelledby="start">
<div class="wrap closing__grid">
<h2 id="start">Write one with a real model.</h2>
<div>
<p>The quickstart builds an agent with a tool, runs it on Gemini, and tests it without an API key.</p>
<div class="hero__actions">
<a class="key key--primary" href="get-started/quickstart/">Read the quickstart</a>
<a class="key" href="reference/examples/">Examples</a>
<a class="key" href="api/adkit/">API reference</a>
</div>
</div>
</div>
</section>
