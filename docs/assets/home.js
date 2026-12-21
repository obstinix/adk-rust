/* The home page: adkit's engine (playground/, compiled to WebAssembly) and a
 * chart of what it does, after E. J. Marey's train schedules. Everything drawn
 * while a turn runs comes from the events the engine yields and the session it
 * stores. Without scripts the page shows a drawn turn and all of its text.
 */
const build = new URL(import.meta.url).search;
const reduce = matchMedia("(prefers-reduced-motion: reduce)");
const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

/* ---- The chart: time runs right, one row per place a turn can be --------- */

const YOU = 0, SESSION = 1, MODEL = 2, TOOL = 3;
const SVG = "http://www.w3.org/2000/svg";
const MOVE = 420;      // px per second between places
const WAIT = 170;      // px per second while the turn waits somewhere
const MARK_GAP = 104;  // room for the label of a stored event
/** Beside the mark when the line passes above it, over it otherwise. */
const ANCHOR = { message: "start", approved: "start", rejected: "start", reply: "end", held: "end" };

const node = (name, attributes = {}, text) => {
  const el = document.createElementNS(SVG, name);
  for (const [key, value] of Object.entries(attributes)) el.setAttribute(key, value);
  if (text !== undefined) el.textContent = text;
  return el;
};

class Chart {
  constructor(root, onSelect) {
    this.scroller = $(".chart__scroll", root);
    this.svg = $("svg", root);
    this.onSelect = onSelect;
    this.start();
  }

  y(row) {
    // The rows' height is set in CSS, so labels and lines always agree.
    this.pitch = parseFloat(getComputedStyle(this.svg).getPropertyValue("--row")) || 58;
    return (row + 0.5) * this.pitch;
  }

  clear() {
    cancelAnimationFrame(this.frame);
    this.svg.replaceChildren();
    this.start();
  }

  start() {
    Object.assign(this, { x: 14, row: YOU, lastMark: -Infinity, queue: [], move: null, path: null, frame: 0, active: false });
    this.svg.style.width = "100%";
    this.scroller.scrollLeft = 0;
    this.scale = this.scroller.clientWidth < 700 ? 0.55 : 1;
  }

  /** Starts a new line where the last one ended; `linked` joins the two. */
  begin(linked) {
    this.flush();
    if (this.path) {
      const from = this.x;
      this.x += 64;
      if (linked) {
        this.svg.append(node("path", { class: "chart__pause", d: `M${from} ${this.y(YOU)}H${this.x}` }));
      }
    }
    this.lamp?.remove();
    this.row = YOU;
    this.path = node("path", { class: "chart__line" });
    this.d = `M${this.x} ${this.y(YOU)}`;
    this.svg.prepend(this.path);
    this.svg.append(node("circle", { class: "chart__end", cx: this.x, cy: this.y(YOU), r: 5 }));
    this.active = true;
    this.last = performance.now();
    if (!reduce.matches) this.frame = requestAnimationFrame((t) => this.tick(t));
  }

  go(row) { this.push({ row }); }
  mark(number, label) { this.push({ row: SESSION }, { mark: number, label }); }
  stop(note = "dropped") { this.push({ stop: note }); }
  finish(waiting) { this.push({ row: YOU }, { end: true, waiting }); }

  push(...steps) {
    if (reduce.matches) {
      const now = performance.now();
      this.x += Math.min(((now - this.last) / 1000) * WAIT * this.scale, 400);
      this.last = now;
    }
    this.queue.push(...steps);
    if (reduce.matches) this.flush();
  }

  /** Works through queued steps for `budget` px of travel; returns the rest. */
  advance(budget) {
    while (true) {
      if (!this.move) {
        const step = this.queue[0];
        if (!step) return budget;
        if (step.row !== undefined) {
          if (step.row === this.row) { this.queue.shift(); continue; }
          this.move = { from: this.x, to: this.x + this.scale * (10 + 20 * Math.abs(step.row - this.row)), row: step.row };
        } else if (step.mark !== undefined && this.x < this.lastMark + MARK_GAP) {
          this.move = { from: this.x, to: this.lastMark + MARK_GAP, row: this.row, keep: true };
        } else {
          this.queue.shift();
          this.place(step);
          continue;
        }
      }
      const { to, row, keep } = this.move;
      if (this.x + budget < to) { this.x += budget; return 0; }
      budget -= to - this.x;
      if (this.row !== row || keep) this.corner();
      this.x = to; this.row = row; this.move = null;
      this.d += `L${to.toFixed(1)} ${this.y(row)}`;
      if (!keep) this.queue.shift();
    }
  }

  corner() { this.d += `L${this.move.from.toFixed(1)} ${this.y(this.row)}`; }

  place(step) {
    const x = this.x, y = this.y(this.row);
    if (step.mark !== undefined) {
      const anchor = ANCHOR[step.label] ?? "middle";
      const group = node("g", { class: "chart__mark", "data-event": step.mark });
      group.append(
        node("circle", { cx: x, cy: y, r: 12 }),
        node("text", { class: "chart__number", x, y: y + 4.5, "text-anchor": "middle" }, step.mark),
        node("text", { class: "chart__label", x: x + { start: 2, middle: 0, end: -2 }[anchor], y: y - 21, "text-anchor": anchor }, step.label),
      );
      group.addEventListener("click", () => this.onSelect(step.mark));
      this.svg.append(group);
      this.lastMark = x;
      return;
    }
    this.active = false;
    this.d += `L${x.toFixed(1)} ${y}`;
    if (step.stop) {
      this.svg.append(
        node("path", { class: "chart__stop", d: `M${x} ${y - 13}V${y + 13}` }),
        node("text", { class: "chart__note", x: x + 10, y: y - 10 }, step.stop),
      );
      this.x += 60;
    } else if (step.waiting) {
      this.lamp = node("circle", { class: "chart__lamp", cx: x, cy: y, r: 8 });
      this.svg.append(this.lamp);
    } else {
      this.svg.append(node("circle", { class: "chart__end", cx: x, cy: y, r: 5 }));
    }
  }

  draw() {
    let d = this.d;
    if (this.move) {
      const { from, to, row } = this.move;
      const part = (this.x - from) / (to - from);
      const y = this.y(this.row) + (this.y(row) - this.y(this.row)) * part;
      d += `L${from.toFixed(1)} ${this.y(this.row)}L${this.x.toFixed(1)} ${y.toFixed(1)}`;
    } else {
      d += `L${this.x.toFixed(1)} ${this.y(this.row)}`;
    }
    this.path.setAttribute("d", d);
    const width = Math.max(this.scroller.clientWidth, this.x + 120);
    this.svg.style.width = `${width}px`;
    this.scroller.scrollLeft = Math.max(0, this.x - this.scroller.clientWidth * 0.72);
  }

  tick(now) {
    // A frame's time can lie just before the call that asked for it.
    const seconds = Math.min(Math.max((now - this.last) / 1000, 0), 1);
    this.last = now;
    const spare = this.advance(seconds * MOVE);
    if (this.active) this.x += (spare / MOVE) * WAIT * this.scale;
    this.draw();
    if (this.active || this.queue.length) this.frame = requestAnimationFrame((t) => this.tick(t));
    else this.frame = 0;
  }

  flush() {
    if (!this.path) return;
    cancelAnimationFrame(this.frame);
    this.frame = 0;
    this.advance(Infinity);
    this.draw();
  }

  /** Resolves when everything queued so far has been drawn. */
  async settled() {
    while (this.frame && this.queue.length) await sleep(30);
  }

  select(number) {
    for (const mark of $$(".chart__mark", this.svg)) {
      mark.classList.toggle("is-selected", mark.dataset.event === String(number));
    }
  }
}

/* ---- Reading events ------------------------------------------------------ */

const ASK = "adk_request_confirmation";
/** JSON on one line with spaces. Only the layout has line breaks; strings escape theirs. */
const compact = (value) => JSON.stringify(value, null, 1)
  .replace(/([{[])\n\s*/g, "$1")
  .replace(/\n\s*([}\]])/g, "$1")
  .replace(/\n\s*/g, " ");

/** What an event is, in the page's words. */
function describe(event) {
  const part = event.content?.parts?.[0] ?? {};
  const call = part.functionCall, response = part.functionResponse;
  if (call?.name === ASK) {
    const asked = call.args.originalFunctionCall;
    return { kind: "asks you", label: "asks you", text: `May I run ${asked.name}(${compact(asked.args)})?` };
  }
  if (call) return { kind: "call", label: "call", text: `${call.name}(${compact(call.args)})` };
  if (response?.name === ASK) {
    const yes = response.response.confirmed === true;
    return { kind: "answer", label: yes ? "approved" : "rejected", text: yes ? "Approved" : "Rejected" };
  }
  if (response) {
    const held = event.actions?.requestedToolConfirmations && Object.keys(event.actions.requestedToolConfirmations).length;
    return { kind: held ? "held" : "result", label: held ? "held" : "result", text: compact(response.response) };
  }
  const mine = event.author === "user";
  return { kind: mine ? "message" : "reply", label: mine ? "message" : "reply", text: part.text ?? "" };
}

/* ---- The console: one session with the engine ---------------------------- */

class Console {
  constructor(root) {
    this.root = root;
    this.form = $("form", root);
    this.input = $("input", this.form);
    this.send = $("[data-send]", root);
    this.drop = $("[data-drop]", root);
    this.ask = $("[data-ask]", root);
    this.now = $("[data-now]", root);
    this.rows = $("[data-rows]", root);
    this.count = $("[data-count]", root);
    this.state = $("[data-state]", root);
    this.detail = $("[data-detail]", root);
    this.request = $("[data-request]", root);
    this.chart = new Chart($(".chart", root), (n) => this.select(n));
    this.events = [];
    this.open = [];
    this.running = false;

    this.form.addEventListener("submit", (e) => {
      e.preventDefault();
      const text = this.input.value.trim();
      if (!text) return;
      this.input.value = "";
      this.takeOver(text);
    });
    this.drop.addEventListener("click", () => this.dropTurn());
    for (const button of $$("[data-say]", root)) {
      button.addEventListener("click", () => this.takeOver(button.dataset.say));
    }
    for (const button of $$("[data-answer]", root)) {
      button.addEventListener("click", () => this.answer(button.dataset.answer === "yes"));
    }
    $("[data-reset]", root).addEventListener("click", () => this.reset());
    this.rows.addEventListener("click", (e) => {
      const button = e.target.closest("button");
      if (button) this.select(Number(button.dataset.event));
    });
    this.tabs($$("[role=tab]", root));
  }

  tabs(all) {
    const show = (tab) => {
      for (const other of all) {
        const on = other === tab;
        other.setAttribute("aria-selected", on);
        other.tabIndex = on ? 0 : -1;
        document.getElementById(other.getAttribute("aria-controls")).hidden = !on;
      }
    };
    all.forEach((tab, i) => {
      tab.addEventListener("click", () => show(tab));
      tab.addEventListener("keydown", (e) => {
        const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
        if (!step) return;
        const next = all[(i + step + all.length) % all.length];
        show(next);
        next.focus();
      });
    });
    this.showTab = (name) => show(all.find((tab) => tab.dataset.tab === name));
  }

  async load() {
    const engine = await import(new URL(`engine/engine.js${build}`, import.meta.url));
    await engine.default({ module_or_path: new URL(`engine/engine_bg.wasm${build}`, import.meta.url) });
    this.Playground = engine.Playground;
    this.engine = new this.Playground();
    this.fresh = true;
    this.update();
  }

  /** A new session, once whatever is running has been cancelled. */
  async reset() {
    this.dropped = true;
    this.engine.drop_turn();
    while (this.running) await sleep(20);
    this.engine = new this.Playground();
    this.fresh = false;
    this.chart.clear();
    this.now.textContent = "A new session. Send a message.";
    this.now.removeAttribute("data-from");
    this.request.textContent = "Nothing yet.";
    await this.refresh();
    this.update();
  }

  /** The page's own opening turn gives way to the visitor. */
  async takeOver(text) {
    if (this.opening && this.running) await this.reset();
    this.opening = false;
    return this.say(text);
  }

  say(text) {
    return this.turn(() => this.engine.say(text), MODEL, false);
  }

  answer(yes) {
    const [request] = this.open;
    if (request) return this.turn(() => this.engine.answer(request.id, yes), yes ? TOOL : SESSION, true);
  }

  async dropTurn() {
    this.dropped = true;
    this.engine.drop_turn();
  }

  async turn(start, next, linked) {
    if (this.running || !this.engine) return;
    if (this.fresh) { this.fresh = false; this.chart.clear(); }
    this.running = true;
    this.dropped = false;
    this.update();
    try {
      await start();
      this.chart.begin(linked);
      const known = this.events.length;
      let pending = this.engine.next();
      await sleep(0);
      await this.refresh();
      // The runner stores the user's message before the agent runs.
      if (this.events.length > known) this.show(this.events.length);
      this.chart.go(next);
      this.report(next === TOOL ? "Running the tool" : "Waiting for the model");
      let words = "";
      for (let raw = await pending; raw !== undefined; raw = await this.engine.next()) {
        const event = JSON.parse(raw);
        if (event.partial) {
          words += describe(event).text;
          this.report(words, "shop");
          continue;
        }
        await this.refresh();
        this.show(this.events.findIndex((e) => e.id === event.id) + 1);
        const { kind, text } = describe(event);
        if (kind === "call") {
          // A call that needs approval is followed at once by the question.
          this.after = setTimeout(() => { this.chart.go(TOOL); this.report(`Running ${text}`); }, 40);
        } else if (kind === "result") {
          this.chart.go(MODEL);
          this.report("Waiting for the model");
        } else if (kind === "reply") {
          this.report(text, "shop");
        }
      }
      clearTimeout(this.after);
      await this.refresh();
      if (this.dropped) {
        this.chart.stop();
        this.report("Dropped. The turn is cancelled, and what was stored stays.");
      } else {
        this.chart.finish(this.open.length > 0);
        if (this.open.length) this.report(describe(this.events.find((e) => describe(e).kind === "asks you" && e.content.parts[0].functionCall.id === this.open[0].id)).text, "shop");
      }
      this.request.textContent = JSON.stringify(JSON.parse(this.engine.last_request()), null, 2);
      await this.chart.settled();
    } catch (error) {
      console.error(error);
      if (this.chart.active) this.chart.stop("stopped");
      this.report(`The engine stopped: ${error.message ?? error}`);
    } finally {
      clearTimeout(this.after);
      this.running = false;
      this.update();
    }
  }

  report(text, from) {
    this.now.textContent = text;
    this.now.toggleAttribute("data-from", Boolean(from));
  }

  show(number) {
    const event = this.events[number - 1];
    if (!event) return;
    clearTimeout(this.after);
    this.chart.mark(number, describe(event).label);
    this.select(number);
  }

  async refresh() {
    const { session, open } = JSON.parse(await this.engine.session());
    this.events = session?.events ?? [];
    this.open = open;
    this.count.textContent = this.events.length;
    this.rows.replaceChildren(...this.events.map((event, i) => {
      const { kind, text } = describe(event);
      const row = document.createElement("li");
      const button = document.createElement("button");
      button.type = "button";
      button.dataset.event = i + 1;
      for (const [name, value] of [["n", i + 1], ["who", event.author], ["kind", kind], ["text", text]]) {
        const cell = document.createElement("span");
        cell.className = `register__${name}`;
        cell.textContent = value;
        button.append(cell);
      }
      const changes = Object.entries(event.actions?.stateDelta ?? {});
      if (changes.length) {
        const cell = document.createElement("span");
        cell.className = "register__state";
        cell.textContent = changes.map(([key, value]) => `${key} = ${JSON.stringify(value)}`).join(", ");
        button.append(cell);
      }
      row.append(button);
      return row;
    }));
    this.state.textContent = JSON.stringify(session?.state ?? {}, null, 2);
    if (!this.events.length) this.detail.textContent = "Nothing stored yet.";
    this.highlight();
  }

  select(number) {
    const event = this.events[number - 1];
    if (!event) return;
    this.selected = number;
    this.detail.textContent = JSON.stringify(event, null, 2);
    this.highlight();
  }

  highlight() {
    for (const button of $$("button", this.rows)) {
      button.setAttribute("aria-pressed", button.dataset.event === String(this.selected));
    }
    const list = this.rows;
    if (this.running) list.scrollTop = list.scrollHeight;
    this.chart.select(this.selected);
  }

  update() {
    const waiting = !this.running && this.open.length > 0;
    this.root.classList.toggle("is-running", this.running);
    const busy = this.running && !this.opening;
    this.send.disabled = busy || !this.engine;
    this.drop.disabled = !this.running;
    this.ask.hidden = !waiting;
    for (const button of $$("[data-say], [data-reset]", this.root)) button.disabled = busy || !this.engine;
    for (const button of $$("[data-run]")) button.disabled = !this.engine;
  }

  /** The three cases further down the page, played on the chart. */
  async play(name) {
    const run = this.latest = Symbol(name);
    this.opening = false;
    this.root.scrollIntoView({ behavior: reduce.matches ? "auto" : "smooth", block: "start" });
    $(".chart__scroll", this.root).focus({ preventScroll: true });
    await this.reset();
    await sleep(reduce.matches ? 0 : 700);
    if (run !== this.latest) return;
    if (name === "ask") return this.say("Refund 120 euros for A-1042");
    const turn = this.say("Where is A-1042?");
    while (this.running && this.events.length < 2) await sleep(20);
    await sleep(800);
    if (this.running && run === this.latest) this.dropTurn();
    await turn;
    await sleep(1200);
    // The visitor may have taken over in the meantime.
    if (run === this.latest && !this.running && this.events.length === 2) {
      this.showTab("request");
      await this.say("Are you still there?");
    }
  }
}

/* ---- The headline: letters arrive from cipher on hover, focus or tap ----- */

const GLYPHS = "0101/%#&<>{}=::..__";

function initHeadline(title) {
  let running = false, armed = true;

  const run = () => {
    if (running || reduce.matches) return;
    running = true;
    // Each letter is measured where the browser put it, and a layer of cells
    // is laid over the text, so the heading itself never changes size.
    const text = title.firstChild, base = title.getBoundingClientRect();
    const range = document.createRange();
    const layer = document.createElement("span");
    layer.className = "decode-layer";
    layer.setAttribute("aria-hidden", "true");
    const cells = [];
    for (let i = 0; i < text.length; i++) {
      const letter = text.data[i];
      range.setStart(text, i);
      range.setEnd(text, i + 1);
      const box = range.getClientRects()[0];
      if (!box || !letter.trim()) continue;
      const el = document.createElement("span");
      el.className = "decode-cell";
      el.style.cssText = `left:${box.left - base.left}px;top:${box.top - base.top}px;width:${box.width}px;height:${box.height}px;line-height:${box.height}px`;
      el.textContent = letter;
      layer.append(el);
      cells.push({ el, letter, lands: 90 + cells.length * 22 + Math.random() * 24 });
    }
    title.append(layer);
    title.classList.add("is-decoding");
    const start = performance.now();
    let beat = -1;
    const frame = (now) => {
      const t = now - start, tick = Math.floor(t / 50);
      for (const cell of cells) {
        const coded = t < cell.lands;
        if (coded && tick !== beat) cell.el.textContent = GLYPHS[Math.floor(Math.random() * GLYPHS.length)];
        if (!coded) cell.el.textContent = cell.letter;
        cell.el.classList.toggle("is-coded", coded);
      }
      beat = tick;
      if (cells.some((cell) => t < cell.lands)) return requestAnimationFrame(frame);
      title.classList.remove("is-decoding");
      layer.remove();
      running = false;
    };
    requestAnimationFrame(frame);
  };

  title.addEventListener("pointerenter", (e) => {
    if (e.pointerType === "touch" || !armed) return;
    armed = false;
    run();
  });
  title.addEventListener("pointerleave", () => { armed = true; });
  title.addEventListener("pointerdown", (e) => { if (e.pointerType === "touch") run(); });
  const head = title.closest(".hero__head");
  head.addEventListener("focusin", (e) => { if (!head.contains(e.relatedTarget)) run(); });
}

/* ---- The agent's code: a note points at its lines ------------------------ */

function initNotes(root) {
  const lines = $$("pre code > span[id]", root);
  for (const note of $$("[data-lines]", root)) {
    const [from, to] = note.dataset.lines.split("-").map(Number);
    const mark = (on) => lines.slice(from - 1, to).forEach((line) => line.classList.toggle("is-noted", on));
    note.addEventListener("pointerenter", () => mark(true));
    note.addEventListener("pointerleave", () => mark(false));
    note.addEventListener("focusin", () => mark(true));
    note.addEventListener("focusout", () => mark(false));
  }
}

/* ---- The feature picker -------------------------------------------------- */

function initFeatures(form) {
  const out = $("#feature-command"), rust = $("[data-rust]", form);
  const newer = (a, b) => {
    const [x, y] = [a, b].map((v) => v.split(".").map(Number));
    for (let i = 0; i < 3; i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) > (y[i] ?? 0) ? a : b;
    return a;
  };
  const update = () => {
    const on = $$("input:checked", form);
    const names = on.map((box) => box.name).filter((name) => name !== "gemini");
    out.textContent = "cargo add adkit --git https://github.com/obstinix/adk-rust"
      + (form.elements.gemini.checked ? "" : " --no-default-features")
      + (names.length ? ` --features ${names.join(",")}` : "");
    rust.textContent = on.map((box) => box.dataset.needs).reduce(newer, "1.85");
  };
  form.addEventListener("change", update);
  form.addEventListener("submit", (e) => e.preventDefault());
  update();
}

function initCopy() {
  for (const button of $$(".home [data-copy]")) {
    button.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText($(`#${button.dataset.copy}`).textContent.trim());
        button.textContent = "Copied";
      } catch {
        button.textContent = "Select it to copy";
      }
      setTimeout(() => { button.textContent = "Copy"; }, 1800);
    });
  }
}

initHeadline($(".hero__title"));
initNotes($(".agent"));
initFeatures($(".features"));
initCopy();

const board = new Console($(".console"));
for (const button of $$("[data-run]")) button.addEventListener("click", () => board.play(button.dataset.run));

/* The text and its fonts come first; the engine can wait for a quiet moment. */
const quiet = () => new Promise((ready) => {
  const idle = () => (window.requestIdleCallback ?? setTimeout)(ready);
  if (document.readyState === "complete") idle();
  else addEventListener("load", idle, { once: true });
});

quiet().then(() => board.load()).then(async () => {
  // The first turn replaces the drawn one, unless the visitor was quicker.
  await sleep(400);
  if (board.running || !board.fresh) return;
  board.opening = true;
  await board.say("Where is A-1042?");
  board.opening = false;
}).catch((error) => {
  console.error(error);
  board.report("The engine did not load, so this is a drawn turn. The quickstart runs the same thing on your machine.");
});
