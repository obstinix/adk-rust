/* The home page. The machine (machine.js) is drawn on one canvas that stays in
 * place while the page scrolls over it; each section asks it for a pose. In
 * "Run it here" it is driven by adkit itself (playground/, compiled to
 * WebAssembly): a card is filed for each event the session stores. Without
 * scripts the page shows a finished turn and all of its text.
 */
const build = new URL(import.meta.url).search;
const reduce = matchMedia("(prefers-reduced-motion: reduce)");
const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
const smooth = (t) => { t = clamp(t); return t * t * (3 - 2 * t); };

const YOU = "you", SESSION = "session", MODEL = "model", TOOL = "tool";
let machine = null;

/** What the console tells the machine; the page works the same without one. */
class Run {
  get active() { return machine?.active ?? false; }
  clear() { machine?.clear(); }
  begin() { machine?.begin(); }
  go(place) { if (place !== SESSION) machine?.go(place); }
  mark(number) { machine?.mark(number); }
  stop() { machine?.drop(); }
  finish(waiting) { machine?.finish(waiting); }
  select(number) { machine?.select(number); }
  async settled() { while (machine?.busy) await sleep(30); }
}

/** Before anyone runs a turn, the machine goes through a lookup's four events. */
const idle = {
  on: false,
  async start() {
    if (this.on || this.over || reduce.matches || !machine) return;
    this.on = true;
    const own = () => this.on && !this.over;
    while (own()) {
      machine.clear();
      await sleep(900);
      const steps = [["mark", 1], ["go", MODEL], ["mark", 2], ["go", TOOL], ["mark", 3], ["go", MODEL], ["mark", 4]];
      if (own()) machine.begin();
      for (const [what, value] of steps) {
        if (!own()) break;
        machine[what](value);
        while (own() && machine.busy) await sleep(60);
        await sleep(what === "go" ? 650 : 60);
      }
      if (own()) machine.finish(false);
      for (let i = 0; i < 45 && own(); i++) await sleep(100);
    }
    this.on = false;
  },
  /** For good: from here on the machine shows only real turns. */
  stop() { if (!this.over) { this.over = true; machine?.clear(); } },
};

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
    this.chart = new Run();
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
      if (!button) return;
      this.select(Number(button.dataset.event));
      this.showTab("event");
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
    idle.stop();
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
    const list = this.rows.parentElement;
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
    this.root.classList.toggle("is-waiting", waiting);
    for (const button of $$("[data-say], [data-reset]", this.root)) button.disabled = busy || !this.engine;
    for (const button of $$("[data-run]")) button.disabled = !this.engine;
  }

  /** The three cases further down the page, played on the chart. */
  async play(name) {
    const run = this.latest = Symbol(name);
    this.opening = false;
    this.root.scrollIntoView({ behavior: reduce.matches ? "auto" : "smooth", block: "center" });
    this.showTab("events");
    await this.reset();
    await sleep(reduce.matches ? 0 : 900);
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


/* ---- Decrypting text ----------------------------------------------------- */

const GLYPHS = "0123456789/%#&<>{}[]=+:;*";
const glyph = (from = GLYPHS) => from[Math.floor(Math.random() * from.length)];

/**
 * Text that arrives as cipher and is read from left to right. Every letter
 * keeps its own width, and the cipher is drawn over it, so nothing moves.
 */
class Cipher {
  constructor(el) { this.el = el; this.at = 1; }

  /** The letters are made when they are first needed: until then it is plain text. */
  split() {
    if (this.letters) return;
    const { el } = this, text = el.textContent.trim().replace(/\s+/g, " ");
    const copy = document.createElement("span"), shown = document.createElement("span");
    copy.className = "visually-hidden"; copy.textContent = text;
    shown.setAttribute("aria-hidden", "true");
    this.letters = [];
    text.split(" ").forEach((word, i) => {
      if (i) shown.append(" ");
      const w = document.createElement("span");
      w.className = "cipher__word";
      for (const letter of word) {
        const s = document.createElement("span");
        s.className = "cipher__letter"; s.textContent = letter;
        w.append(s); this.letters.push(s);
      }
      shown.append(w);
    });
    el.replaceChildren(copy, shown);
    const n = this.letters.length;
    this.lands = this.letters.map((_, i) => ((i + Math.random() * 3.5) / (n + 3.5)) * 0.86 + 0.1);
    this.state = this.letters.map(() => 2);
  }

  /** 0 is all cipher, 1 is all text; before its turn a letter is not there. */
  show(at) {
    if (at === this.at && at >= 1) return;
    this.split();
    this.at = at;
    this.letters.forEach((s, i) => {
      const next = at >= this.lands[i] ? 2 : at >= this.lands[i] - 0.3 ? 1 : 0;
      if (next === 1) s.dataset.g = glyph();
      if (next === this.state[i]) return;
      this.state[i] = next;
      s.classList.toggle("is-coded", next === 1);
      s.classList.toggle("is-out", next === 0);
    });
  }

  /** Plays once, over about `ms`. */
  play(ms = 700) {
    if (this.playing || reduce.matches) return;
    this.playing = true;
    const start = performance.now();
    let beat = 0;
    const frame = (now) => {
      const t = (now - start) / ms;
      if (t < 1 && now - beat > 40) { beat = now; this.show(0.3 + t * 0.7); }
      if (t < 1) return requestAnimationFrame(frame);
      this.show(1); this.playing = false;
    };
    requestAnimationFrame(frame);
  }
}

/** Headings are read as they are scrolled in, and finish if the reader stops. */
class Reading {
  constructor(elements) {
    this.all = elements.map((el) => ({ el, cipher: new Cipher(el), at: 1 }));
    for (const one of this.all) {
      const again = (e) => { if (e.pointerType !== "touch" || e.type === "pointerdown") one.cipher.play(620); };
      one.el.addEventListener("pointerenter", again);
      one.el.addEventListener("pointerdown", again);
    }
  }
  step(now, dt) {
    if (reduce.matches) return false;
    const place = `${scrollY} ${innerWidth} ${innerHeight}`;
    if (place !== this.y) { this.y = place; this.moved = now; }
    const settled = now - (this.moved ?? 0) > 160;
    if (settled && !this.busy) return false;
    let busy = false;
    for (const one of this.all) {
      if (one.cipher.playing) continue;
      const top = one.el.getBoundingClientRect().top / innerHeight;
      if (top > 1.05) { if (one.at !== 0) { one.at = 0; one.cipher.show(0); } continue; }
      if (one.at >= 1) continue;
      const goal = top < 0 || settled || document.documentElement.scrollHeight - innerHeight - scrollY < 4 ? 1 : clamp((1 - top) / 0.34);
      if (goal > one.at) one.at = top < 0 ? 1 : Math.min(goal, one.at + dt * (settled ? 1.6 : 3));
      if (now - (one.beat ?? 0) > 38 || one.at >= 1) { one.beat = now; one.cipher.show(one.at); }
      busy = true;
    }
    return this.busy = busy;
  }
}

/* ---- The title ------------------------------------------------------------ */

/** The Rust logo, drawn as in rust-lang/rust-artwork, logo/rust-logo.svg.
 *  (c) Rust Foundation, CC BY 4.0. The gear and the R are separate groups. */
const rustLogo = () => {
  const turned = (n, draw) => Array.from({ length: n }, (_, i) => draw(`rotate(${(360 / n) * i})`)).join("");
  return `<svg class="rust__logo" viewBox="0 0 106 106" aria-hidden="true" focusable="false"><mask id="rust-holes" maskUnits="userSpaceOnUse" x="-60" y="-60" width="120" height="120"><rect x="-60" y="-60" width="120" height="120" fill="#fff"/>${turned(5, (t) => `<circle cy="-40" r="3" transform="${t}"/>`)}</mask><g transform="translate(53 53)" stroke-linejoin="round"><g class="rust__gear"><g mask="url(#rust-holes)"><circle r="43" fill="none" stroke-width="9"/>${turned(32, (t) => `<polygon stroke-width="3" points="46,3 51,0 46,-3" transform="${t}"/>`)}${turned(5, (t) => `<polygon stroke-width="6" points="-7,-42 0,-35 7,-42" transform="${t}"/>`)}</g></g><path class="rust__inner" transform="translate(.5 .5)" d="M-9-15H4C12-15 12-7 4-7H-9ZM-40 22H0V11H-9V3H1C12 3 6 22 15 22H40V3H34V5C34 13 25 12 24 7 23 2 19-2 18-2 33-10 24-26 12-26H-35V-15H-25V11H-40Z"/></g></svg>`;
};

const CODES = "0123456789ABCDEFHKNRTXZ#%&/<>[]{}=+*", THIN = "1/[]{}<:;!|"; // for i, l and t

/** The pointer turns the title to cipher from where it enters, and the R of
 *  Rust into the Rust logo. The logo goes first: only one plays at a time. */
class Title {
  constructor(el) {
    this.el = el;
    const cipher = new Cipher(el);
    cipher.split();
    this.letters = cipher.letters;
    this.word = this.letters.at(-1).parentElement;
    this.word.classList.add("rust");
    const r = this.word.firstElementChild;
    r.innerHTML = `<span class="rust__r">${r.textContent}</span>${rustLogo()}`;

    el.addEventListener("pointerover", (e) => { if (e.pointerType !== "touch") this.over(e.target); });
    el.addEventListener("pointerout", (e) => { if (e.pointerType !== "touch" && !el.contains(e.relatedTarget)) this.out(); });
    // A tap shows the logo for a moment, or plays the cipher.
    el.addEventListener("click", (e) => {
      if (e.pointerType !== "touch") return;
      this.over(e.target);
      clearTimeout(this.tapped);
      this.tapped = setTimeout(() => this.out(), 1700);
    });
  }

  over(target) {
    clearTimeout(this.left);
    if (target === this.el) return;
    if (this.word.contains(target)) {
      clearTimeout(this.next);
      this.inside = this.wanted = true;
      this.settle();
      if (!this.frame) this.gear(true);
    } else {
      const back = this.wanted;
      this.wanted = false;
      this.gear(false);
      if (this.inside && !back) return;
      this.inside = true;
      clearTimeout(this.next);
      this.next = setTimeout(() => this.scramble(target), back ? 460 : 0); // once the logo is an R again
    }
  }

  out() {
    clearTimeout(this.next);
    this.wanted = false;
    this.gear(false);
    // The gaps between words are not a way out.
    this.left = setTimeout(() => { this.inside = false; }, 260);
  }

  gear(on) { this.word.classList.toggle("is-gear", on); }

  /** Each letter codes and lands on its own time, later the farther it is. */
  scramble(target) {
    if (this.frame || reduce.matches) return;
    const boxes = this.letters.map((s) => s.getBoundingClientRect()), em = parseFloat(getComputedStyle(this.el).fontSize);
    const from = (target.closest?.(".cipher__letter") ?? target).getBoundingClientRect();
    const start = performance.now();
    this.settling = false;
    this.times = boxes.map((b) => {
      const codes = start + (Math.hypot(b.left - from.left, (b.top - from.top) * 1.6) / em) * 42;
      return { codes, lands: codes + 260 + Math.random() * 240, beat: 0, set: b.width < em * 0.34 ? THIN : CODES };
    });
    const step = (now) => {
      let busy = false;
      this.letters.forEach((s, i) => {
        const t = this.times[i], coded = now >= t.codes && now < t.lands;
        if (now < t.lands) busy = true;
        if (coded && now - t.beat > 66) { t.beat = now; s.dataset.g = glyph(t.set); }
        if (coded !== Boolean(t.on)) s.classList.toggle("is-coded", t.on = coded);
      });
      this.frame = busy ? requestAnimationFrame(step) : 0;
      if (!busy && this.wanted) this.gear(true);
    };
    this.frame = requestAnimationFrame(step);
  }

  /** What is still in cipher lands at once, a letter at a time. */
  settle() {
    if (!this.frame || this.settling) return;
    this.settling = true;
    const now = performance.now();
    for (const t of this.times) t.lands = t.on ? Math.min(t.lands, now + Math.random() * 110) : 0;
  }
}

/* ---- The stage: the machine, its labels and its poses -------------------- */

const TAGS = { message: "Message", model: "Model", approval: "Approval", tools: "Tools", runner: "Runner", event: "Event", session: "Session", base: "Base" };

/** What each section asks of the drawing. `x` and `y` place it in the window. */
const POSES = {
  hero: { x: 0.6, y: 0.56, size: 800, focus: [0, 0, 22], yaw: 45, tilt: 31, tags: true },
  open: { x: 0.64, y: 0.52, size: 980, focus: [-10, 10, 50], yaw: 45, tilt: 27, apart: 1, tags: true },
  message: { part: "message", yaw: 38, tilt: 26, size: 470, apart: 1 },
  runner: { part: "runner", yaw: 58, tilt: 24, size: 470, apart: 1 },
  model: { part: "model", yaw: 45, tilt: 18, size: 470, apart: 1 },
  tools: { part: "tools", yaw: 60, tilt: 20, size: 470, apart: 1 },
  approval: { part: "approval", yaw: 26, tilt: 22, size: 450, apart: 1 },
  event: { part: "event", yaw: 40, tilt: 26, size: 560, apart: 1 },
  session: { part: "session", yaw: 24, tilt: 34, size: 640, apart: 1 },
  run: { x: 0.735, y: 0.52, size: 800, focus: [0, 10, 26], yaw: 45, tilt: 33 },
  still: { x: 0.66, y: 0.52, size: 700, focus: [0, 0, 24], yaw: 40, tilt: 30 },
  drop: { x: 0.72, y: 0.52, size: 400, focus: [-52, -10, 36], yaw: 62, tilt: 22, part: "tools" },
  ask: { x: 0.72, y: 0.52, size: 380, focus: [15, 0, 40], yaw: 24, tilt: 24, part: "approval" },
  two: { x: 0.72, y: 0.52, size: 400, focus: [150, 0, 32], yaw: 30, tilt: 26, part: "message" },
  features: { x: 0.775, y: 0.52, size: 990, focus: [0, 60, 10], yaw: 66, tilt: 27 },
  closing: { x: 0.695, y: 0.54, size: 830, focus: [0, 0, 24], yaw: 45, tilt: 30, tags: true },
};

class Stage {
  constructor(Machine, parts, solids) {
    const root = this.root = document.createElement("div");
    root.className = "stage";
    root.innerHTML = '<canvas class="stage__canvas" aria-hidden="true"></canvas><svg class="stage__lines" aria-hidden="true"></svg><div class="stage__tags" role="group" aria-label="Parts of the machine. Arrow keys move a part, Escape puts it back."></div><button type="button" class="key stage__back" hidden>Put it back together</button>';
    $(".home__inner").prepend(root);
    this.parts = parts;
    this.machine = new Machine($("canvas", root), solids, {
      reduce,
      onHover: (name) => this.light(name),
      onModule: (name) => { const box = $(`.features [name="${name}"]`); box.checked = !box.checked; box.dispatchEvent(new Event("change", { bubbles: true })); },
      onFrame: () => this.label(),
    });
    this.back = $(".stage__back", root);
    this.back.addEventListener("click", () => { this.machine.seat(); this.back.hidden = true; });
    this.makeTags();
    this.theme();
    new MutationObserver(() => this.theme()).observe(document.body, { attributes: true, attributeFilter: ["data-md-color-scheme"] });
    this.poses = $$("[data-pose]").map((el) => ({ el, name: el.dataset.pose }));
    this.clear = $$(".home .clear");
    new ResizeObserver(() => this.measure()).observe($(".home__inner"));
    addEventListener("resize", () => this.measure());
    this.measure();
    this.scroll(true);
  }

  theme() {
    const css = getComputedStyle(document.body), get = (name) => css.getPropertyValue(name).trim();
    this.machine.colours({
      paper: get("--c-paper"), ink: get("--c-ink"),
      accents: {
        message: get("--p-sage"), model: get("--p-sulphur"), approval: get("--p-red"), tools: get("--p-sage"), runner: get("--p-sulphur"),
        event: get("--p-red"), session: get("--p-sulphur"), base: get("--p-mist"), module: get("--p-sage"), card: get("--p-sulphur"), lamp: get("--p-red"),
      },
    });
  }

  makeTags() {
    const box = $(".stage__tags", this.root), lines = $(".stage__lines", this.root);
    this.tags = this.parts.map((part) => {
      const tag = document.createElement("button"), name = document.createElement("span"), note = document.createElement("span");
      tag.type = "button"; tag.className = "tag"; tag.dataset.part = part.name;
      name.textContent = TAGS[part.name]; note.className = "tag__note";
      tag.append(name, note); box.append(tag);
      const line = document.createElementNS("http://www.w3.org/2000/svg", "path"), end = document.createElementNS("http://www.w3.org/2000/svg", "circle");
      end.setAttribute("r", 2.4); lines.append(line, end);
      const cipher = new Cipher(name), m = this.machine;
      tag.addEventListener("pointerenter", () => { m.hover(part.name); });
      tag.addEventListener("pointerleave", () => { if (!m.held) m.hover(null); });
      tag.addEventListener("focus", () => { m.focused = part.name; m.dirty = true; cipher.play(420); });
      tag.addEventListener("blur", () => { m.focused = null; m.dirty = true; });
      tag.addEventListener("pointerdown", (e) => { if (!e.button) m.grab(part.name, e, tag); });
      tag.addEventListener("pointermove", (e) => m.moveHeld(e));
      for (const type of ["pointerup", "pointercancel"]) tag.addEventListener(type, (e) => m.release(e));
      tag.addEventListener("keydown", (e) => {
        const step = { ArrowLeft: [-14, 0], ArrowRight: [14, 0], ArrowUp: [0, 14], ArrowDown: [0, -14] }[e.key];
        if (step) m.nudge(part.name, ...step);
        else if (e.key === "Escape" || e.key === "Home") m.seat(part.name);
        else return;
        e.preventDefault();
      });
      return { part, tag, note, line, end, cipher };
    });
  }

  light(name) {
    for (const t of this.tags) {
      const on = t.part.name === name;
      if (on && !t.lit) t.cipher.play(420);
      t.lit = on; t.tag.classList.toggle("is-lit", on);
    }
  }

  /** Places the labels after a frame is drawn. */
  label() {
    const m = this.machine, on = this.tagged && innerWidth > 760;
    this.root.classList.toggle("has-tags", Boolean(on));
    this.back.hidden = !(m.scattered && this.tagged);
    if (!on) return;
    const fit = clamp(m.scale / 1.45, 0.62, 1.15);
    for (const { part, tag, note, line, end } of this.tags) {
      const live = m.byName[part.name], at = m.place(live);
      const seat = part.side ? [at[0] + part.side[0], at[1] + part.side[1], at[2] - 8] : [at[0] + (part.name === "event" ? m.at : part.name === "session" ? -110 : 0), at[1] + (part.name === "session" ? 30 : 0), at[2] + part.top * 0.86];
      const [x, y] = m.screen(seat), tx = x + part.tag[0] * fit, left = part.tag[0] < 0;
      let ty = y + part.tag[1] * fit;
      const from = left ? tx - 210 : tx, to = left ? tx : tx + 90;
      for (const w of this.title) if (from < w.right && to > w.left && ty > w.top - scrollY && ty < w.bottom - scrollY + 28) ty = w.bottom - scrollY + 28; // clear of the title
      tag.style.transform = `translate(${tx.toFixed(1)}px, ${ty.toFixed(1)}px) translate(${left ? "-100%" : "0"}, -50%)`;
      line.setAttribute("d", `M${x.toFixed(1)} ${y.toFixed(1)}L${(tx - (left ? -14 : 14)).toFixed(1)} ${ty.toFixed(1)}H${(tx + (left ? 2 : -2)).toFixed(1)}`);
      end.setAttribute("cx", x.toFixed(1)); end.setAttribute("cy", y.toFixed(1));
      const away = Math.round(m.away?.[part.name] ?? 0);
      const words = away > 14 ? `${away} from its seat` : "";
      if (note.textContent !== words) note.textContent = words;
    }
  }

  measure() {
    this.machine.resize();
    this.small = innerWidth < 960;
    const lines = document.createRange();
    lines.selectNodeContents($(".hero__title"));
    this.title = [...lines.getClientRects()].filter((b) => b.width > 4).map((b) => ({ left: b.left, right: b.right, top: b.top + scrollY, bottom: b.bottom + scrollY }));
    for (const p of this.poses) { const b = p.el.getBoundingClientRect(); p.middle = b.top + scrollY + b.height / 2; p.half = b.height / 2; p.text = p.el.matches(".part, .inside__head") ? p.el.firstElementChild.offsetTop - p.el.offsetTop : 0; }
    this.spans = this.clear.map((el) => { const b = el.getBoundingClientRect(); return [b.top + scrollY, b.bottom + scrollY]; });
    this.scroll(true);
  }

  resolve(name) {
    const p = { x: 0.67, y: 0.52, apart: 0, veilX: 0, veilY: 0, part: null, ...POSES[name] };
    if (!p.focus) {
      const part = this.machine.byName[p.part];
      p.focus = part.seat.map((v, i) => v + part.apart[i] + (i === 2 ? part.top * 0.42 : 0));
      if (p.part === "event") p.focus[0] = this.machine.at;
    }
    if (this.small) {
      // The drawing keeps the top of a phone's screen, the text the bottom.
      const whole = p.tags;
      p.x = 0.5; p.size *= whole ? 0.68 : 0.82;
      p.y = name === "hero" ? 0.45 : name === "closing" ? 0.74 : 0.32;
      if (p.part) p.veilY = 0.44;
    } else if (p.part) p.veilX = 0.42;
    return p;
  }

  scroll(force) {
    if (!force && scrollY === this.y) return;
    const m = this.machine;
    this.y = scrollY;
    const line = scrollY + innerHeight * (this.small ? 0.66 : 0.52);
    // A tall section holds its pose while the line is inside it.
    const near = this.poses.map((p) => { const hold = Math.max(0, p.half - innerHeight * 0.3); return [p.middle - hold, p.middle + hold]; });
    let i = near.findIndex(([, end]) => line < end);
    if (i < 0) i = near.length - 1;
    let from = this.poses[i].name, to = from, t = 0;
    if (i > 0 && line < near[i][0]) {
      from = this.poses[i - 1].name; to = this.poses[i].name;
      t = smooth(((line - near[i - 1][1]) / Math.max(1, near[i][0] - near[i - 1][1]) - 0.2) / 0.6);
    }
    const a = this.resolve(from), b = this.resolve(to), mix = (u, v) => u + (v - u) * t;
    for (const key of ["x", "y", "size", "yaw", "tilt", "apart", "veilX", "veilY"]) m.pose[key] = mix(a[key], b[key]);
    m.pose.focus = a.focus.map((v, k) => mix(v, b.focus[k]));
    const close = t < 0.5 ? a : b, name = t < 0.5 ? from : to;
    m.pose.part = close.part;
    this.tagged = close.tags;
    if (name !== this.name) {
      // Parts that were moved go home when the drawing moves on.
      if (this.name) m.seat();
      this.name = name;
      this.onPose?.(name);
    }
    // On a phone a text that has been read fades before it reaches the drawing.
    for (const p of this.poses) {
      if (!p.text) continue;
      const top = p.middle - p.half - scrollY + p.text;
      const shown = this.small ? String(smooth((top / innerHeight - 0.4) / 0.12).toFixed(2)) : "";
      if (shown !== p.shown) p.el.style.opacity = p.shown = shown;
    }
    const seen = this.spans.some(([top, bottom]) => bottom > scrollY + 60 && top < scrollY + innerHeight);
    if (seen !== m.shown) { m.shown = seen; this.root.classList.toggle("is-away", !seen); }
    m.dirty = true;
  }
}

/* ---- Agents in shapes: small drawings whose boxes can be moved ----------- */

const FLOWS = {
  // names from the examples in docs/agents/workflow-agents.md and docs/graphs/
  sequence: { note: "one after the other", nodes: { you: [54, 150, "message"], a: [210, 150, "researcher"], b: [386, 150, "writer"], out: [520, 150, "reply"] }, wires: [["you", "a"], ["a", "b"], ["b", "out"]], steps: [[0], [1], [2]] },
  parallel: { note: "at the same time", nodes: { you: [54, 150, "message"], a: [290, 74, "flights"], b: [290, 226, "hotels"], out: [520, 150, "events"] }, wires: [["you", "a"], ["you", "b"], ["a", "out"], ["b", "out"]], steps: [[0, 1], [2, 3]] },
  loop: { note: "until exit_loop or max_iterations", nodes: { you: [54, 116, "message"], a: [210, 116, "writer"], b: [386, 116, "critic"], out: [520, 116, "reply"] }, wires: [["you", "a"], ["a", "b"], ["b", "a", "back"], ["b", "out"]], steps: [[0], [1], [2], [1], [3]] },
  graph: { note: "by route", nodes: { you: [54, 150, "START"], a: [198, 150, "classify"], b: [376, 74, "page_oncall"], c: [376, 226, "file_ticket"], out: [520, 150, "output"] }, wires: [["you", "a"], ["a", "b"], ["a", "c"], ["b", "out"], ["c", "out"]], steps: [[0], [1], [3], [0], [2], [4]] },
};
const SVG = "http://www.w3.org/2000/svg";
const node = (name, attributes = {}, text) => {
  const el = document.createElementNS(SVG, name);
  for (const [key, value] of Object.entries(attributes)) el.setAttribute(key, value);
  if (text !== undefined) el.textContent = text;
  return el;
};

class Flow {
  constructor(el) {
    const spec = this.spec = FLOWS[el.dataset.flow];
    const svg = this.svg = node("svg", { viewBox: "0 0 574 330", role: "img", "aria-label": `${$("h3", el).textContent}: ${spec.note}` });
    this.nodes = {};
    this.wires = spec.wires.map(([a, b, back]) => { const path = node("path", { class: "flow__wire" }); svg.append(path); return { a, b, back, path }; });
    this.tokens = [0, 1].map(() => { const c = node("rect", { class: "flow__token", x: -7, y: -5, width: 14, height: 10 }); svg.append(c); return c; });
    this.dim = node("path", { class: "flow__dim" });
    this.note = node("text", { class: "flow__note", "text-anchor": "middle" }, spec.note);
    svg.append(this.dim, this.note);
    for (const [id, [x, y, label]] of Object.entries(spec.nodes)) {
      const end = id === "you" || id === "out", w = end ? 78 : 112, h = end ? 34 : 58;
      const g = node("g", { class: `flow__node${end ? " flow__node--end" : ""}` });
      if (!end) g.append(node("path", { class: "flow__side", d: `M${-w / 2} ${-h / 2}l9 -9h${w}v${h}l-9 9M${w / 2} ${-h / 2}l9 -9` }));
      g.append(node("rect", { x: -w / 2, y: -h / 2, width: w, height: h }), node("text", { "text-anchor": "middle", y: 5 }, label));
      svg.append(g);
      const one = this.nodes[id] = { x, y, w, h, g, label, text: $("text", g) };
      this.move(one, g);
    }
    this.place();
    $(".flow__sheet", el).append(svg);
    this.t = 0;
    new IntersectionObserver(([e]) => { this.seen = e.isIntersecting; }).observe(svg);
  }

  move(one, g) {
    g.addEventListener("pointerenter", () => { if (!reduce.matches) this.scramble(one); });
    g.addEventListener("pointerdown", (e) => {
      g.setPointerCapture(e.pointerId); g.parentNode.append(g);
      const scale = 574 / this.svg.clientWidth, from = [e.clientX, e.clientY, one.x, one.y];
      const move = (m) => {
        one.x = clamp(from[2] + (m.clientX - from[0]) * scale, one.w / 2 + 2, 572 - one.w / 2);
        one.y = clamp(from[3] + (m.clientY - from[1]) * scale, one.h / 2 + 12, 272 - one.h / 2);
        this.place();
      };
      g.classList.add("is-held");
      g.addEventListener("pointermove", move);
      const end = () => { g.classList.remove("is-held"); g.removeEventListener("pointermove", move); };
      g.addEventListener("pointerup", end, { once: true });
      g.addEventListener("pointercancel", end, { once: true });
    });
  }

  scramble(one) {
    if (one.busy) return;
    one.busy = true;
    const start = performance.now(), n = one.label.length;
    const tick = () => {
      const done = Math.floor(((performance.now() - start) / 380) * n);
      one.text.textContent = [...one.label].map((c, i) => (i < done ? c : glyph())).join("");
      if (done < n) setTimeout(tick, 40); else { one.text.textContent = one.label; one.busy = false; }
    };
    tick();
  }

  place() {
    for (const one of Object.values(this.nodes)) one.g.setAttribute("transform", `translate(${one.x} ${one.y})`);
    for (const { a, b, back, path } of this.wires) {
      const p = this.nodes[a], q = this.nodes[b];
      if (back) {
        const low = Math.max(p.y + p.h / 2, q.y + q.h / 2) + 46;
        path.setAttribute("d", `M${p.x} ${p.y + p.h / 2}V${low - 10}Q${p.x} ${low} ${p.x - 10} ${low}H${q.x + 10}Q${q.x} ${low} ${q.x} ${low - 10}V${q.y + q.h / 2 + 3}`);
      } else {
        const x1 = p.x + p.w / 2, x2 = q.x - q.w / 2 - 2, bend = Math.max(18, Math.abs(x2 - x1) / 2);
        path.setAttribute("d", `M${x1} ${p.y}C${x1 + bend} ${p.y} ${x2 - bend} ${q.y} ${x2} ${q.y}`);
      }
    }
    const inner = Object.entries(this.nodes).filter(([id]) => id !== "you" && id !== "out").map(([, n]) => n);
    const x1 = Math.min(...inner.map((n) => n.x - n.w / 2)), x2 = Math.max(...inner.map((n) => n.x + n.w / 2)), y = 296;
    this.dim.setAttribute("d", `M${x1} ${y - 9}V${y + 9}M${x2} ${y - 9}V${y + 9}M${x1} ${y}H${x2}M${x1 + 8} ${y - 3.5}L${x1} ${y}L${x1 + 8} ${y + 3.5}M${x2 - 8} ${y - 3.5}L${x2} ${y}L${x2 - 8} ${y + 3.5}`);
    this.note.setAttribute("x", (x1 + x2) / 2); this.note.setAttribute("y", y + 24);
  }

  step(dt) {
    if (!this.seen) return;
    const { steps } = this.spec;
    this.t = (this.t + (reduce.matches ? 0 : dt / 1.15)) % (steps.length + 0.6);
    const at = Math.floor(this.t), part = smooth((this.t - at) / 0.72), wires = steps[at] ?? [];
    const lit = new Set();
    this.tokens.forEach((token, i) => {
      const wire = this.wires[wires[i]];
      token.style.display = wire ? "" : "none";
      if (!wire) return;
      const p = wire.path.getPointAtLength(wire.path.getTotalLength() * part);
      token.setAttribute("transform", `translate(${p.x} ${p.y})`);
      if (part > 0.96) lit.add(wire.b);
    });
    for (const [id, one] of Object.entries(this.nodes)) one.g.classList.toggle("is-lit", lit.has(id));
  }
}

/** The strip of drawings moves sideways while its section is scrolled through. */
class Strip {
  constructor(section) {
    this.section = section; this.strip = $(".flows__strip", section);
    this.flows = $$("[data-flow]", section).map((el) => new Flow(el));
    this.size();
    addEventListener("resize", () => this.size());
  }
  size() {
    this.y = null;
    this.wide = innerWidth >= 960 && innerHeight >= 620 && !reduce.matches;
    this.section.classList.toggle("is-pinned", this.wide);
    this.travel = this.wide ? Math.max(0, this.strip.scrollWidth - this.strip.clientWidth) : 0;
    this.section.style.height = this.wide ? `${innerHeight + this.travel}px` : "";
    if (!this.wide) this.strip.style.transform = "";
  }
  step(dt) {
    if (this.wide && scrollY !== this.y) {
      this.y = scrollY;
      const top = this.section.getBoundingClientRect().top, at = clamp(-top / Math.max(1, this.travel)) * this.travel;
      if (at !== this.at) { this.at = at; this.strip.style.transform = `translate3d(${-at}px,0,0)`; }
    }
    for (const flow of this.flows) flow.step(dt);
  }
}

/** The agent's code is typed in, line by line, by scrolling. */
class Listing {
  constructor(root) {
    this.lines = $$("pre code > span[id]", root); this.box = $("pre", root);
    if (!reduce.matches) this.box.classList.add("is-typed");
  }
  step() {
    const place = `${scrollY} ${innerWidth} ${innerHeight}`;
    if (reduce.matches || place === this.y) return;
    this.y = place;
    const b = this.box.getBoundingClientRect();
    if (b.top > innerHeight * 1.2) return this.to(0);
    this.to(Math.ceil(((innerHeight * 0.92 - b.top) / b.height) * this.lines.length));
  }
  to(n) {
    n = clamp(n, 0, this.lines.length);
    if (n === this.n) return;
    this.n = n;
    this.lines.forEach((line, i) => line.classList.toggle("is-in", i < n));
  }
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


/* ---- Start --------------------------------------------------------------- */

const reading = new Reading($$(".home [data-decrypt]"));
const strip = new Strip($(".flows"));
const listing = new Listing($(".agent"));
initNotes($(".agent"));
initFeatures($(".features"));
initCopy();
$(".features").addEventListener("change", (e) => machine?.plug(e.target.name, e.target.checked));

const board = new Console($(".console"));
for (const button of $$("[data-run]")) button.addEventListener("click", () => board.play(button.dataset.run));

/* The text and its fonts come first; the drawing waits for a quiet moment. */
const quiet = () => new Promise((ready) => {
  const rest = () => (window.requestIdleCallback ?? setTimeout)(ready);
  if (document.readyState === "complete") rest();
  else addEventListener("load", rest, { once: true });
});

/* The engine is half a megabyte, so it loads when the console comes near. */
const near = () => new Promise((ready) => {
  new IntersectionObserver((seen, watch) => {
    if (seen.some((one) => one.isIntersecting)) { watch.disconnect(); ready(); }
  }, { rootMargin: "300% 0px" }).observe($(".console"));
});

let stage = null, last = 0;
const frame = (now) => {
  const dt = Math.min((now - last) / 1000, 0.05);
  last = now;
  stage?.scroll();
  reading.step(now, dt); strip.step(dt); listing.step();
  requestAnimationFrame(frame);
};
requestAnimationFrame(frame);

quiet().then(() => { new Title($(".hero__title")); return import(`./machine.js${build}`); }).then(async ({ Machine, PARTS, solids }) => {
  stage = new Stage(Machine, PARTS, await solids());
  machine = stage.machine;
  for (const box of $$(".features input:checked")) machine.plug(box.name, true);
  machine.start();
  document.documentElement.classList.add("has-machine");
  let opened = false;
  stage.onPose = async (name) => {
    if (name === "hero" || name === "open") idle.start();
    // The first real turn starts when the visitor gets here.
    if (name !== "run" || opened) return;
    opened = true; idle.stop();
    await engine;
    if (board.running || !board.fresh) return;
    board.opening = true;
    await board.say("Where is A-1042?");
    board.opening = false;
  };
  setTimeout(() => stage.onPose(stage.name), 1800);
}).catch((error) => {
  // No WebGL2: the page stands without the drawing.
  console.warn(error);
  document.documentElement.classList.add("no-machine");
});

const engine = near().then(() => board.load()).catch((error) => {
  console.error(error);
  board.report("The engine did not load, so this is a finished turn. The quickstart runs the same thing on your machine.");
});
