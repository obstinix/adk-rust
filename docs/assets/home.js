/* adkit · landing page behaviour. Loaded only by docs/overrides/home.html.
 *
 * - The headline decodes on hover, keyboard focus in the hero, or a tap.
 * - The ledger replays one recorded turn: each event streams in as its real
 *   stored JSON and is written to the session before the next one starts.
 *   "Drop the stream" cancels the turn; what was stored stays.
 * - The turn diagram draws its edges once, in the order a turn uses them.
 * - The feature table builds the install command.
 *
 * Everything is visible without this script. Under prefers-reduced-motion the
 * decode is cut, the ledger shows the stored turn and the diagram is static.
 */
(function () {
  "use strict";

  var reduce = window.matchMedia("(prefers-reduced-motion: reduce)");
  var hasGsap = typeof window.gsap !== "undefined";

  /* A small integer hash: the same inputs always give the same glyph, so two
     runs look alike and nothing depends on the frame rate. */
  function hash(a, b, c) {
    var h = Math.imul(a | 0, 0x27d4eb2d) ^ Math.imul(b | 0, 0x165667b1) ^ Math.imul(c | 0, 0x2545f491);
    h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
    h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
    return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
  }

  /* ------------------------------------------------------------------ */
  /* The headline decode                                                 */
  /* ------------------------------------------------------------------ */

  var GLYPHS = "0101/%#&<>{}=::..__";
  var RATE = 20;      // glyph changes per second, whatever the frame rate
  var HOLD = 90;      // ms of cipher before the first letter lands
  var STAGGER = 24;   // ms between one letter landing and the next
  var JITTER = 14;    // ms either way, so the wave is not mechanical

  function initDecode(title) {
    if (!title) return;
    var text = title.textContent.replace(/\s+/g, " ").trim();
    var running = false, armed = true, seed = 1;

    // Measure every character where the browser put it, kerning included.
    function measure() {
      var node = title.firstChild, rects = [];
      var base = title.getBoundingClientRect();
      if (!node || node.nodeType !== 3) return null;
      var range = document.createRange();
      for (var i = 0; i < node.length; i++) {
        range.setStart(node, i); range.setEnd(node, i + 1);
        var r = range.getClientRects()[0];
        if (!r) { rects.push(null); continue; }
        rects.push({ ch: node.data[i], x: r.left - base.left, y: r.top - base.top, w: r.width, h: r.height });
      }
      return rects;
    }

    function run() {
      if (running || reduce.matches) return;
      var rects = measure();
      if (!rects) return;
      running = true; seed += 1;
      var layer = document.createElement("span");
      layer.className = "decode-layer";
      layer.setAttribute("aria-hidden", "true");
      var cells = [], letter = 0;
      rects.forEach(function (r) {
        if (!r || r.ch === " ") return;
        var s = document.createElement("span");
        s.className = "decode-cell";
        s.style.left = r.x + "px"; s.style.top = r.y + "px";
        s.style.width = r.w + "px"; s.style.height = r.h + "px"; s.style.lineHeight = r.h + "px";
        s.textContent = r.ch;
        var coded = /[A-Za-z0-9]/.test(r.ch);
        var k = coded ? letter++ : -1;
        cells.push({ el: s, ch: r.ch, coded: coded, k: k, glyph: "" });
        layer.appendChild(s);
      });
      var lands = cells.map(function (c) {
        if (!c.coded) return 0;
        return HOLD + c.k * STAGGER + (hash(c.k, seed, 7) * 2 - 1) * JITTER;
      });
      title.appendChild(layer);
      title.classList.add("is-decoding");
      var start = performance.now();
      var end = Math.max.apply(null, lands) + 40;

      function frame(now) {
        var t = now - start, tick = Math.floor((t * RATE) / 1000);
        for (var i = 0; i < cells.length; i++) {
          var c = cells[i];
          if (!c.coded) continue;
          if (t >= lands[i]) {
            if (c.glyph !== null) { c.el.textContent = c.ch; c.el.classList.remove("is-coded"); c.glyph = null; }
          } else {
            var g = GLYPHS[Math.floor(hash(c.k, tick, seed) * GLYPHS.length)];
            if (g !== c.glyph) { c.el.textContent = g; c.el.classList.add("is-coded"); c.glyph = g; }
          }
        }
        if (t < end) { requestAnimationFrame(frame); return; }
        title.classList.remove("is-decoding");
        layer.remove();
        running = false;
      }
      requestAnimationFrame(frame);
    }

    // Hover with a pointer, once per visit; keyboard focus entering the hero; a tap.
    title.addEventListener("pointerenter", function (e) {
      if (e.pointerType === "touch" || !armed) return;
      armed = false; run();
    });
    title.addEventListener("pointerleave", function () { armed = true; });
    title.addEventListener("pointerdown", function (e) { if (e.pointerType === "touch") run(); });
    var hero = title.closest(".hero__text");
    if (hero) {
      hero.addEventListener("focusin", function (e) {
        if (!hero.contains(e.relatedTarget)) run();
      });
    }
  }

  /* ------------------------------------------------------------------ */
  /* The ledger                                                          */
  /* ------------------------------------------------------------------ */

  var CELL_W = 8, CELL_H = 16, LINES = 3;

  function initLedger(fig) {
    if (!fig) return;
    var body = fig.querySelector(".ledger__body");
    var canvas = fig.querySelector(".ledger__field");
    var rows = Array.prototype.slice.call(fig.querySelectorAll(".ledger__row"));
    var countEl = fig.querySelector("[data-ledger-count]");
    var dropped = fig.querySelector("[data-ledger-dropped]");
    var replayBtn = fig.querySelector("[data-ledger-replay]");
    var dropBtn = fig.querySelector("[data-ledger-drop]");
    var ctx = canvas.getContext("2d");
    var dpr = 1, W = 0, H = 0, narrow = false, colors = {};
    var lanes = rows.map(function (row) {
      return { row: row, text: row.querySelector(".ledger__payload").textContent, p: 1, stored: true };
    });
    var current = -1, tl = null, played = false;

    // The field is made of each event's real stored JSON.
    var src = fig.querySelector('a[href$="turn.json"]');
    if (src && window.fetch) {
      fetch(src.getAttribute("href")).then(function (r) { return r.ok ? r.json() : null; }).then(function (events) {
        if (!Array.isArray(events)) return;
        events.forEach(function (e, i) {
          if (!lanes[i]) return;
          lanes[i].text = JSON.stringify({ id: e.id, author: e.author, content: e.content, actions: e.actions });
        });
        draw();
      }).catch(function () {});
    }

    var font = "12.5px monospace";
    function readColors() {
      var cs = getComputedStyle(fig);
      font = "12.5px " + (cs.getPropertyValue("--font-mono").trim() || "monospace");
      ["--c-glyph-1", "--c-glyph-2", "--c-glyph-3", "--c-glyph-4"].forEach(function (v, i) {
        colors["g" + (i + 1)] = cs.getPropertyValue(v).trim() || "gray";
      });
    }

    function resize() {
      var r = canvas.getBoundingClientRect();
      dpr = Math.min(window.devicePixelRatio || 1, 2);
      W = Math.max(1, Math.round(r.width)); H = Math.max(1, Math.round(r.height));
      canvas.width = W * dpr; canvas.height = H * dpr;
      narrow = window.matchMedia("(max-width: 640px)").matches;
      measureLanes();
      draw();
    }

    // Lane positions are read from layout once per resize, never per frame.
    var tops = [];
    function measureLanes() {
      var b = body.getBoundingClientRect();
      tops = rows.map(function (row) {
        var r = row.getBoundingClientRect();
        return Math.round(r.top - b.top + r.height / 2 - (LINES * CELL_H) / 2);
      });
    }
    function laneTop(i) {
      if (narrow) return Math.round((H - LINES * CELL_H) / 2);
      return tops[i] || 0;
    }

    function drawLane(i) {
      var lane = lanes[i], cols = Math.floor((W - CELL_W) / CELL_W);
      if (cols < 4) return;
      var cap = cols * LINES, text = lane.text, n = Math.min(text.length, cap);
      var shown = lane.stored ? n : Math.floor(lane.p * n);
      var top = laneTop(i);
      for (var j = 0; j < shown; j++) {
        var line = Math.floor(j / cols), col = j % cols, behind = shown - j;
        var ch = (j === cap - 1 && text.length > cap) ? "\u2026" : text[j];
        if (ch === " ") continue;
        ctx.fillStyle = lane.stored ? colors.g1 : behind <= 2 ? colors.g4 : behind <= 10 ? colors.g3 : colors.g2;
        ctx.fillText(ch, CELL_W / 2 + col * CELL_W, top + line * CELL_H + CELL_H - 4);
      }
    }

    function draw() {
      if (!W) return;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, W, H);
      ctx.font = font;
      ctx.textBaseline = "alphabetic";
      if (narrow) {
        // One band: the event in flight, or the last one stored.
        var i = current >= 0 ? current : lanes.length - 1;
        for (var k = lanes.length - 1; k >= 0; k--) { if (k === current || (current < 0 && lanes[k].stored)) { i = k; break; } }
        drawLane(i);
        return;
      }
      for (var l = 0; l < lanes.length; l++) {
        if (lanes[l].stored || l === current) drawLane(l);
      }
    }

    // Repaint one lane: its band is cleared and redrawn, the others stay.
    function drawOne(i) {
      if (!W || i < 0) return;
      if (narrow) { draw(); return; }
      var top = laneTop(i);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, top - 2, W, LINES * CELL_H + 4);
      ctx.font = font;
      ctx.textBaseline = "alphabetic";
      drawLane(i);
    }

    function storedCount() { return lanes.filter(function (l) { return l.stored; }).length; }

    var nounEl = fig.querySelector("[data-ledger-noun]");
    function setCount() {
      var n = storedCount();
      countEl.textContent = String(n);
      if (nounEl) nounEl.textContent = n === 1 ? "event" : "events";
    }

    function reset() {
      lanes.forEach(function (l) { l.stored = false; l.p = 0; });
      rows.forEach(function (r) { r.hidden = false; r.classList.remove("is-stored"); window.gsap.set(r, { clearProps: "opacity,clipPath" }); });
      dropped.hidden = true;
      current = -1; setCount(); measureLanes(); draw();
    }

    function build() {
      tl = window.gsap.timeline({ paused: true, onComplete: function () { current = -1; dropBtn.disabled = true; draw(); } });
      lanes.forEach(function (lane, i) {
        tl.call(function () { current = i; }, null, i === 0 ? 0 : ">+0.12");
        tl.to(lane, { p: 1, duration: i === 0 ? 0.5 : 0.72, ease: "power1.inOut", onUpdate: function () { drawOne(i); } });
        tl.call(function () {
          lane.stored = true; lane.row.classList.add("is-stored"); setCount(); drawOne(i);
        });
        tl.fromTo(lane.row, { opacity: 0, clipPath: "inset(0 100% 0 0)" }, { opacity: 1, clipPath: "inset(0 0% 0 0)", duration: 0.3, ease: "power3.out" }, "<");
      });
    }

    function play() {
      if (!tl) build();
      reset();
      fig.classList.add("is-live");
      dropBtn.disabled = false;
      tl.restart();
      played = true;
    }

    function drop() {
      if (!tl || !tl.isActive()) return;
      tl.pause();
      // Stored rows finish appearing; events that were never produced leave no row.
      rows.forEach(function (r, i) {
        if (lanes[i].stored) window.gsap.set(r, { opacity: 1, clipPath: "none" });
        else r.hidden = true;
      });
      var k = storedCount();
      var inFlight = lanes[current];
      if (inFlight && !inFlight.stored) { inFlight.p = 0; }
      current = -1;
      dropBtn.disabled = true;
      var last = k ? rows[k - 1].querySelector(".ledger__id").textContent : "";
      dropped.textContent = k === 0
        ? "Stream dropped before the first poll: nothing ran and nothing was stored."
        : "Stream dropped after " + last + ". The turn is cancelled; " + (k === 1 ? "the stored event stays" : "the " + k + " stored events stay") + " in the session.";
      dropped.hidden = false;
      draw();
    }

    readColors();
    resize();
    if ("ResizeObserver" in window) new ResizeObserver(resize).observe(body);
    else window.addEventListener("resize", resize);
    new MutationObserver(function () { readColors(); draw(); }).observe(document.body, { attributes: true, attributeFilter: ["data-md-color-scheme"] });
    if (document.fonts && document.fonts.ready) document.fonts.ready.then(draw);

    function setStatic() {
      fig.classList.add("is-static");
      fig.classList.remove("is-live");
      if (tl) tl.pause(0);
      lanes.forEach(function (l) { l.stored = true; l.p = 1; });
      rows.forEach(function (r) { r.hidden = false; r.classList.add("is-stored"); if (hasGsap) window.gsap.set(r, { clearProps: "opacity,clipPath" }); });
      dropped.hidden = true; current = -1; setCount(); draw();
    }

    if (!hasGsap || reduce.matches) { setStatic(); }
    else {
      replayBtn.addEventListener("click", play);
      dropBtn.addEventListener("click", drop);
      // Play once, the first time most of the ledger is on screen.
      if ("IntersectionObserver" in window) {
        fig.classList.add("is-live");
        var io = new IntersectionObserver(function (entries) {
          if (entries.some(function (e) { return e.isIntersecting; }) && !played) {
            io.disconnect();
            // Start when the browser is idle, so page start-up work goes first.
            if ("requestIdleCallback" in window) window.requestIdleCallback(function () { if (!played) play(); }, { timeout: 900 });
            else setTimeout(function () { if (!played) play(); }, 200);
          }
        }, { threshold: 0.4 });
        io.observe(fig);
      } else { play(); }
    }
    reduce.addEventListener && reduce.addEventListener("change", function () { if (reduce.matches) setStatic(); });
  }

  /* ------------------------------------------------------------------ */
  /* The turn diagram: edges draw once, in the order a turn uses them    */
  /* ------------------------------------------------------------------ */

  function initDiagram(fig) {
    if (!fig || !hasGsap || reduce.matches || !("IntersectionObserver" in window)) return;
    var svg = Array.prototype.slice.call(fig.querySelectorAll("svg")).filter(function (s) { return s.getBoundingClientRect().width > 0; })[0];
    if (!svg) return;
    var gsap = window.gsap;
    var edges = Array.prototype.slice.call(svg.querySelectorAll("[data-step]"));
    var heads = svg.querySelectorAll(".d-head");
    edges.forEach(function (p) { var len = p.getTotalLength(); gsap.set(p, { strokeDasharray: len, strokeDashoffset: len }); });
    gsap.set(heads, { opacity: 0 });
    // Once, when a quarter of the diagram is on screen: no scroll listener.
    var io = new IntersectionObserver(function (entries) {
      if (!entries.some(function (e) { return e.isIntersecting; })) return;
      io.disconnect();
      var t = gsap.timeline({ onComplete: function () { gsap.set(edges, { clearProps: "strokeDasharray,strokeDashoffset" }); } });
      edges.forEach(function (p) {
        t.to(p, { strokeDashoffset: 0, duration: 0.42, ease: "power2.out" }, (+p.dataset.step - 1) * 0.16);
      });
      t.to(heads, { opacity: 1, duration: 0.2, ease: "power1.out" }, ">-0.1");
    }, { threshold: 0.25 });
    io.observe(fig);
  }

  /* ------------------------------------------------------------------ */
  /* The install command builder and the copy keys                       */
  /* ------------------------------------------------------------------ */

  var BASE = "cargo add adkit --git https://github.com/obstinix/adk-rust";

  function rustMax(a, b) {
    var x = a.split(".").map(Number), y = b.split(".").map(Number);
    for (var i = 0; i < 3; i++) { if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) > (y[i] || 0) ? a : b; }
    return a;
  }

  function initFeatures(form) {
    if (!form) return;
    var out = form.querySelector("#feature-command"), rust = form.querySelector("[data-rust-out]");
    var boxes = Array.prototype.slice.call(form.querySelectorAll("input[data-feature]:not(:disabled)"));
    function update() {
      var features = [], noDefault = false, need = "1.85";
      boxes.forEach(function (b) {
        if (b.hasAttribute("data-default")) { if (!b.checked) noDefault = true; }
        else if (b.checked) features.push(b.dataset.feature);
        if (b.checked) need = rustMax(need, b.dataset.rust);
      });
      out.textContent = BASE + (noDefault ? " --no-default-features" : "") + (features.length ? " --features " + features.join(",") : "");
      rust.textContent = need;
    }
    form.addEventListener("change", update);
    form.addEventListener("submit", function (e) { e.preventDefault(); });
    update();
  }

  function initCopy() {
    Array.prototype.forEach.call(document.querySelectorAll(".home [data-copy]"), function (btn) {
      var timer = null;
      btn.addEventListener("click", function () {
        var target = document.getElementById(btn.getAttribute("data-copy"));
        if (!target || !navigator.clipboard) return;
        navigator.clipboard.writeText(target.textContent.trim()).then(function () {
          btn.textContent = "Copied";
          clearTimeout(timer);
          timer = setTimeout(function () { btn.textContent = "Copy"; }, 1600);
        }).catch(function () {});
      });
    });
  }

  function init() {
    initDecode(document.querySelector(".home .hero__title"));
    initLedger(document.querySelector(".home [data-ledger]"));
    initDiagram(document.querySelector(".home .diagram"));
    initFeatures(document.querySelector(".home [data-features]"));
    initCopy();
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
})();
