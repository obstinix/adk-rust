// adkit documentation site: the live turn, the feature picker, copy buttons and reveals.
// Everything on the page reads without this script; it only adds behavior.

// ---- Reveal each section's parts once, in order, as they enter. ----
(() => {
  const targets = [...document.querySelectorAll('[data-reveal]')];
  if (!targets.length) return;
  const show = (el) => el.classList.add('is-in');
  if (!('IntersectionObserver' in window)) { targets.forEach(show); return; }
  // Stagger the parts within each section.
  document.querySelectorAll('main section').forEach((section) => {
    section.querySelectorAll('[data-reveal]').forEach((el, i) => el.style.setProperty('--d', `${Math.min(i, 6) * 80}ms`));
  });
  const io = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      show(entry.target);
      io.unobserve(entry.target);
    }
  }, { rootMargin: '0px 0px -10% 0px', threshold: 0.05 });
  targets.forEach((el) => io.observe(el));
  // Never leave anything hidden: show whatever is on screen shortly after load.
  addEventListener('load', () => setTimeout(() => {
    targets.forEach((el) => { const r = el.getBoundingClientRect(); if (r.top < innerHeight && r.bottom > 0) show(el); });
  }, 2000));
})();

// ---- The live turn: the expense workflow of examples/graph_approval.rs. ----
(() => {
  const form = document.getElementById('turn-form');
  const input = document.getElementById('amount');
  const log = document.getElementById('turn-log');
  const answer = document.getElementById('turn-answer');
  const count = document.getElementById('turn-count');
  const state = document.getElementById('turn-state');
  if (!form || !log) return;

  let stored = log.children.length;
  let pending = null; // the amount waiting for approval
  let queue = Promise.resolve();
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const wait = (ms) => new Promise((r) => setTimeout(r, reduced ? 0 : ms));
  const dollars = (n) => `$${n.toFixed(2)}`;
  // serde_json writes an f64 with a decimal point: 250.0, 42.5.
  const json = (n) => (Number.isInteger(n) ? `${n}.0` : `${n}`);

  const row = (who, html, kind) => {
    const li = document.createElement('li');
    li.className = 'ev is-new';
    if (kind) li.dataset.kind = kind;
    li.innerHTML = `<span class="ev-who">${who}</span><span class="ev-what">${html}</span>`;
    log.append(li);
    stored += 1;
    count.textContent = `${stored} event${stored === 1 ? '' : 's'} stored`;
  };
  const escape = (s) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));

  const busy = (on) => {
    form.querySelector('button').disabled = on;
    answer.querySelectorAll('button').forEach((b) => { b.disabled = on; });
  };

  const send = async (text) => {
    busy(true);
    log.replaceChildren();
    stored = 0;
    row('user', escape(text), 'user');
    await wait(260);
    const amount = Number.parseFloat(text.trim().replace(/^\$+/, ''));
    // As the example: trim, drop leading '$', parse as a number.
    if (!/^\$*-?\d+(\.\d+)?$/.test(text.trim()) || Number.isNaN(amount)) {
      state.textContent = 'run failed';
      row('error', `node "check" failed: invalid argument: not an amount: "${escape(text.trim())}"`, 'state');
      count.textContent = `${stored - 1} event stored`;
      busy(false);
      return;
    }
    const route = amount > 100 ? 'large' : 'small';
    row('check', `output <b>${json(amount)}</b>, route <b>${route}</b>`);
    await wait(260);
    if (route === 'small') {
      row('pay', `Paid ${dollars(amount)}.`);
      state.textContent = 'finished';
      busy(false);
      return;
    }
    row('review', `asks: Approve an expense of ${dollars(amount)}? (yes/no)`, 'ask');
    await wait(220);
    row('expenses', 'paused; progress saved in session state', 'state');
    state.textContent = 'waiting for a reply';
    pending = amount;
    form.hidden = true;
    answer.hidden = false;
    busy(false);
    answer.querySelector('button').focus({ preventScroll: true });
  };

  const reply = async (text) => {
    if (pending === null) return;
    busy(true);
    const amount = pending;
    pending = null;
    row('user', escape(text), 'user');
    await wait(260);
    const approved = text.toLowerCase() === 'yes';
    row('review', `output <b>${json(amount)}</b>, route <b>${approved ? 'approved' : 'rejected'}</b>`);
    await wait(260);
    row(approved ? 'pay' : 'refuse', approved ? `Paid ${dollars(amount)}.` : `The ${dollars(amount)} expense was rejected.`);
    await wait(220);
    row('expenses', 'finished; saved progress cleared', 'state');
    state.textContent = 'finished';
    answer.hidden = true;
    form.hidden = false;
    busy(false);
  };

  form.hidden = false;
  form.addEventListener('submit', (e) => {
    e.preventDefault();
    const text = input.value.trim() || '$250';
    queue = queue.then(() => send(text));
  });
  answer.addEventListener('click', (e) => {
    const b = e.target.closest('button[data-answer]');
    if (b) queue = queue.then(() => reply(b.dataset.answer));
  });

  // The page opens on the paused $250 run already shown in the HTML.
  pending = 250;
  form.hidden = true;
  answer.hidden = false;
})();

// ---- Feature picker. ----
(() => {
  const controls = document.querySelector('.picker-controls');
  if (!controls) return;
  const toml = document.getElementById('picker-toml');
  const rust = document.getElementById('picker-rust');
  const adds = document.getElementById('picker-adds');
  const info = {
    gemini: ['1.85', 'model::Gemini'],
    openai: ['1.85', 'model::openai::OpenAi'],
    anthropic: ['1.94.1', 'model::anthropic::Claude'],
    mcp: ['1.88', 'mcp::McpToolset'],
    sqlite: ['1.94', 'session::SqlSessionService'],
    postgres: ['1.94', 'session::SqlSessionService'],
    a2a: ['1.85', 'a2a::A2aServer'],
    otel: ['1.85', 'telemetry::otel'],
    eval: ['1.85', 'evaluation::AgentEvaluator'],
  };
  const newer = (a, b) => {
    const pa = a.split('.').map(Number), pb = b.split('.').map(Number);
    for (let i = 0; i < 3; i++) { if ((pa[i] || 0) !== (pb[i] || 0)) return (pa[i] || 0) > (pb[i] || 0) ? a : b; }
    return a;
  };
  const update = () => {
    const on = [...controls.querySelectorAll('input:checked')].map((i) => i.value);
    const gemini = on.includes('gemini');
    const extra = on.filter((f) => f !== 'gemini');
    let line;
    if (gemini && !extra.length) line = 'adkit = "0.2"';
    else {
      const parts = ['version = "0.2"'];
      if (!gemini) parts.push('default-features = false');
      if (extra.length) parts.push(`features = [${extra.map((f) => `"${f}"`).join(', ')}]`);
      line = `adkit = { ${parts.join(', ')} }`;
    }
    toml.textContent = `[dependencies]\n${line}`;
    rust.textContent = on.reduce((v, f) => newer(v, info[f][0]), '1.85');
    const names = [...new Set(on.map((f) => info[f][1]))];
    adds.innerHTML = names.length
      ? names.map((n) => `<code>${n}</code>`).join(', ')
      : 'The core only: agents, graphs, tools, sessions';
  };
  controls.addEventListener('change', update);
  update();
})();

// ---- Copy buttons on code. ----
document.querySelectorAll('.copy').forEach((button) => {
  if (!navigator.clipboard) { button.hidden = true; return; }
  button.addEventListener('click', async () => {
    const text = button.dataset.copy ?? button.parentElement.querySelector('pre').innerText;
    try {
      await navigator.clipboard.writeText(text);
      button.textContent = 'Copied';
    } catch {
      button.textContent = 'Copy failed';
    }
    setTimeout(() => { button.textContent = 'Copy'; }, 1600);
  });
});
