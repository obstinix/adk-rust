/* The drawing on the home page: adkit as a machine, in ink on paper.
 *
 * Solids are built once from a few primitives. Each frame the graphics card
 * draws their faces in the paper colour, hatched where they turn from the
 * light, and then their edges: creases always, and the outline of a round
 * part wherever its surface turns away from the viewer. Real depth decides
 * what covers what, so any part can be picked up and moved.
 *
 * World units: x runs to the left and down on the screen, y to the right and
 * down, z up.
 */
const TAU = Math.PI * 2;
const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
const mix = (a, b, t) => a + (b - a) * t;
const smooth = (t) => { t = clamp(t); return t * t * (3 - 2 * t); };
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const unit = (a) => { const l = Math.hypot(...a) || 1; return [a[0] / l, a[1] / l, a[2] / l]; };

/* ---- Solids -------------------------------------------------------------- */

const CREASE = 0, ROUND = 1, FINE = 2;
/** Turns a shape built along z to lie along another axis. */
const AXES = {
  x: ([u, v, w]) => [w, u, v],
  y: ([u, v, w]) => [v, w, u],
  z: (p) => p,
};

class Solid {
  constructor() { this.faces = []; this.edges = []; }

  /** A flat convex face. `normals` gives one per corner on round surfaces. */
  face(points, normal, normals) {
    for (let i = 1; i < points.length - 1; i++) {
      for (const k of [0, i, i + 1]) this.faces.push(...points[k], ...(normals ? normals[k] : normal));
    }
    return this;
  }

  edge(a, b, na = [0, 0, 1], nb = na, kind = CREASE) {
    this.edges.push(...a, ...b, ...na, ...nb, kind);
    return this;
  }

  /** A fine line drawn on a surface. */
  line(...points) {
    for (let i = 1; i < points.length; i++) this.edge(points[i - 1], points[i], undefined, undefined, FINE);
    return this;
  }

  /** An outline (counterclockwise) pushed along an axis from `from` to `to`. */
  prism(outline, from, to, { axis = "z", at = [0, 0, 0] } = {}) {
    const turn = AXES[axis], n = outline.length;
    const place = (u, v, w) => { const p = turn([u, v, w]); return [p[0] + at[0], p[1] + at[1], p[2] + at[2]]; };
    const normals = outline.map(([x, y], i) => {
      const [x2, y2] = outline[(i + 1) % n];
      return turn(unit([y2 - y, x - x2, 0]));
    });
    const up = turn([0, 0, 1]), down = turn([0, 0, -1]);
    const middle = outline.reduce((m, p) => [m[0] + p[0] / n, m[1] + p[1] / n], [0, 0]);
    outline.forEach(([x, y], i) => {
      const [x2, y2] = outline[(i + 1) % n];
      const a = place(x, y, from), b = place(x2, y2, from), c = place(x2, y2, to), d = place(x, y, to);
      this.face([a, b, c, d], normals[i]);
      this.face([place(...middle, to), d, c], up);
      this.face([place(...middle, from), b, a], down);
      this.edge(d, c, normals[i], up);
      this.edge(a, b, normals[i], down);
      const before = normals[(i + n - 1) % n];
      this.edge(a, d, before, normals[i], dot(before, normals[i]) > 0.8 ? ROUND : CREASE);
    });
    return this;
  }

  box(x, y, z, w, d, h, r = 0) {
    return this.prism(rounded(w, d, r), z, z + h, { at: [x, y, 0] });
  }

  /** A turned part: `profile` is [radius, height, smooth?] from one end to the other. */
  lathe(profile, { axis = "z", at = [0, 0, 0], sides = 40 } = {}) {
    const turn = AXES[axis];
    const place = (r, h, i) => {
      const t = (i / sides) * TAU, p = turn([r * Math.cos(t), r * Math.sin(t), h]);
      return [p[0] + at[0], p[1] + at[1], p[2] + at[2]];
    };
    const aim = ([nr, nh], i) => { const t = (i / sides) * TAU; return turn([nr * Math.cos(t), nr * Math.sin(t), nh]); };
    const flat = [];
    for (let k = 1; k < profile.length; k++) {
      const dr = profile[k][0] - profile[k - 1][0], dh = profile[k][1] - profile[k - 1][1], l = Math.hypot(dr, dh) || 1;
      flat.push([dh / l, -dr / l]);
    }
    const at2 = (k, side) => {
      const [, , soft] = profile[k], a = flat[k - 1], b = flat[k];
      if (!soft || !a || !b) return side < 0 ? a ?? b : b ?? a;
      const x = a[0] + b[0], y = a[1] + b[1], l = Math.hypot(x, y) || 1;
      return [x / l, y / l];
    };
    for (let k = 1; k < profile.length; k++) {
      const [r1, h1] = profile[k - 1], [r2, h2] = profile[k], n1 = at2(k - 1, 1), n2 = at2(k, -1);
      for (let i = 0; i < sides; i++) {
        const corners = [place(r1, h1, i), place(r1, h1, i + 1), place(r2, h2, i + 1), place(r2, h2, i)];
        this.face(corners, null, [aim(n1, i), aim(n1, i + 1), aim(n2, i + 1), aim(n2, i)]);
        this.edge(corners[0], corners[3], aim(flat[k - 1], i - 0.5), aim(flat[k - 1], i + 0.5), ROUND);
      }
    }
    for (let k = 0; k < profile.length; k++) {
      const [r, h, soft] = profile[k];
      if (r < 0.01) continue;
      for (let i = 0; i < sides; i++) {
        const a = flat[k - 1] ?? flat[k], b = flat[k] ?? a;
        this.edge(place(r, h, i), place(r, h, i + 1), aim(a, i + 0.5), aim(b, i + 0.5), soft ? ROUND : CREASE);
      }
    }
    return this;
  }

  screws(points, z, r = 1.6) {
    for (const [x, y] of points) this.lathe([[0, z + 0.9], [r, z + 0.9], [r, z]].reverse(), { at: [x, y, 0], sides: 10 });
    return this;
  }
}

function rounded(w, d, r = 0, steps = 5) {
  if (!r) return [[-w / 2, -d / 2], [w / 2, -d / 2], [w / 2, d / 2], [-w / 2, d / 2]];
  const out = [];
  for (const [cx, cy, from] of [[w / 2 - r, -d / 2 + r, -0.25], [w / 2 - r, d / 2 - r, 0], [-w / 2 + r, d / 2 - r, 0.25], [-w / 2 + r, -d / 2 + r, 0.5]]) {
    for (let i = 0; i <= steps; i++) {
      const t = (from + (i / steps) * 0.25) * TAU;
      out.push([cx + r * Math.cos(t), cy + r * Math.sin(t)]);
    }
  }
  return out;
}

function gear(teeth, inner, outer) {
  const out = [];
  for (let i = 0; i < teeth; i++) {
    for (const [at, r] of [[0, inner], [0.28, inner], [0.4, outer], [0.72, outer], [0.84, inner]]) {
      const t = ((i + at) / teeth) * TAU;
      out.push([r * Math.cos(t), r * Math.sin(t)]);
    }
  }
  return out;
}

/** Numerals as an engraver would cut them, on the card's face toward the viewer. */
const DIGITS = { 0: "abcdef", 1: "bc", 2: "abged", 3: "abgcd", 4: "fgbc", 5: "afgcd", 6: "afgedc", 7: "abc", 8: "abcdefg", 9: "abcdfg" };
const STROKES = { a: [0, 2, 1, 2], b: [1, 2, 1, 1], c: [1, 1, 1, 0], d: [0, 0, 1, 0], e: [0, 1, 0, 0], f: [0, 2, 0, 1], g: [0, 1, 1, 1] };
function numeral(solid, number, x, y, z, w = 5, h = 4.6) {
  [...String(number)].forEach((c, i) => {
    for (const s of DIGITS[c]) {
      const [y1, z1, y2, z2] = STROKES[s], left = y + i * (w + 3);
      solid.edge([x, left + y1 * w, z + z1 * h], [x, left + y2 * w, z + z2 * h]);
    }
  });
}

/* ---- The machine --------------------------------------------------------- */

export const CARDS = 24;
export const FEATURES = ["gemini", "vertex", "openai", "anthropic", "sqlite", "postgres", "file-artifacts", "mcp", "a2a", "testing", "eval", "otel"];
const RAIL = 24;       // the y of the rail
const TRAY = [0, 88];  // the middle of the session drawer
const STATION = { you: 172, model: 82, tool: -52 };
const HOME = STATION.you;

/** What can be picked up. `apart` is where it goes when the machine is opened. */
export const PARTS = [
  { name: "message", seat: [172, -58, 0], apart: [70, -30, 50], tag: [-70, -58], top: 66 },
  { name: "model", seat: [82, -62, 0], apart: [28, -62, 104], tag: [-56, -72], top: 100 },
  { name: "approval", seat: [15, -40, 0], apart: [0, -40, 176], tag: [-20, -84], top: 74 },
  { name: "tools", seat: [-52, -62, 0], apart: [-44, -56, 96], tag: [30, -84], top: 92 },
  { name: "runner", seat: [-164, -58, 0], apart: [-104, -20, 52], tag: [56, -66], top: 74 },
  { name: "event", seat: [0, RAIL, 0], apart: [0, 48, 76], tag: [96, 34], top: 40 },
  { name: "session", seat: [TRAY[0], TRAY[1], 0], apart: [0, 118, 22], tag: [84, 74], top: 14 },
  { name: "base", seat: [0, 0, 0], apart: [0, 0, -76], tag: [-46, 40], top: -8, side: [221, -40] },
];

/** Every solid, one part at a time: it yields between parts, so no step is long. */
function* build() {
  const groups = [];
  const add = (part, solid, rest = {}) => { groups.push({ part, solid, open: [0, 0, 0], pivot: [0, 0, 0], ...rest }); return groups.at(-1); };

  /* the base: a plate on feet, with a ruler, screws and twelve sockets */
  const base = new Solid().prism(rounded(440, 270, 16, 7), -16, 0);
  for (const [x, y] of [[-190, -108], [190, -108], [190, 108], [-190, 108]]) base.lathe([[0, -24], [13, -24], [15, -16]], { at: [x, y, 0], sides: 24 });
  const inset = rounded(424, 254, 10, 5);
  inset.forEach((p, i) => base.line([...p, 0.1], [...inset[(i + 1) % inset.length], 0.1]));
  base.screws([[-204, -119], [204, -119], [204, 119], [-204, 119]], 0, 2.6);
  for (let i = 0; i <= 80; i++) {
    const y = -100 + i * 2.5;
    base.line([220.1, y, 0], [220.1, y, i % 10 ? (i % 5 ? -2.6 : -4) : -6.5]);
  }
  FEATURES.forEach((_, i) => {
    const x = 176 - i * 32;
    for (const [a, b] of [[[-9, -13], [9, -13]], [[9, -13], [9, -4]], [[9, -4], [-9, -4]], [[-9, -4], [-9, -13]]]) {
      base.edge([x + a[0], 135.2, a[1]], [x + b[0], 135.2, b[1]]);
    }
    for (const dx of [-4, 0, 4]) base.line([x + dx, 135.2, -11], [x + dx, 135.2, -6]);
  });
  /* the rail and its lead screw */
  for (const x of [-120, 206]) base.box(x, RAIL, 0, 12, 44, 20, 3);
  for (const y of [RAIL - 14, RAIL + 14]) base.lathe([[0, -120], [2.6, -120], [2.6, 206], [0, 206]], { axis: "x", at: [0, y, 12], sides: 12 });
  const thread = [[0, -150], [3.2, -150]];
  for (let x = -112; x < 198; x += 6) thread.push([3.2, x], [2.2, x + 1.5], [2.2, x + 4.5], [3.2, x + 6]);
  base.lathe([...thread, [3.2, 206], [0, 206]], { axis: "x", at: [0, RAIL, 12], sides: 10 });
  add("base", base);

  yield;
  /* messages in, replies out: a letter tray */
  const tray = new Solid().box(0, 0, 0, 62, 74, 4, 5);
  for (const [x, y] of [[-26, -32], [26, -32], [-26, 26], [26, 26]]) tray.lathe([[0, 4], [2.2, 4], [2.2, 58], [3.2, 58], [3.2, 61], [0, 62.5]], { at: [x, y, 0], sides: 12 });
  tray.box(0, -2, 12, 56, 66, 2.4, 4).box(0, -34, 14.4, 50, 2, 8).box(26.6, -4, 14.4, 2, 54, 6).box(-26.6, -4, 14.4, 2, 54, 6);
  tray.screws([[-27, 33], [27, 33]], 4);
  add("message", tray);
  const shelf = new Solid().box(0, -2, 38, 56, 66, 2.4, 4).box(0, -34, 40.4, 50, 2, 8).box(26.6, -4, 40.4, 2, 54, 6).box(-26.6, -4, 40.4, 2, 54, 6);
  for (let i = 0; i < 5; i++) shelf.box((i % 2) * 2 - 1, 4 + (i % 3) * 1.6, 40.6 + i * 1.7, 42, 56, 1.2);
  for (let i = 0; i < 5; i++) shelf.line([14 - i * 6.5, -16, 48.8], [14 - i * 6.5, i === 4 ? 8 : 24, 48.8]);
  add("message", shelf, { open: [0, 0, 30], name: "shelf" });

  yield;
  /* the model: a finned valve in a socket, made to be swapped */
  const socket = new Solid().lathe([[0, 0], [37, 0], [37, 5], [34, 7], [26, 7], [26, 12], [0, 12]], { sides: 48 });
  socket.screws(Array.from({ length: 8 }, (_, i) => [30.5 * Math.cos((i + 0.5) / 8 * TAU), 30.5 * Math.sin((i + 0.5) / 8 * TAU)]), 7, 1.8);
  add("model", socket);
  const fins = [[0, 12], [21, 12]];
  for (let i = 0; i < 8; i++) { const z = 15 + i * 6; fins.push([21, z], [i === 7 ? 25 : 29, z], [i === 7 ? 25 : 29, z + 2.4], [21, z + 2.4]); }
  add("model", new Solid().lathe([...fins, [21, 63], [0, 63]], { sides: 48 }), { open: [0, 0, 30], name: "fins" });
  const dome = [[0, 63], [17, 63], [17, 67], [15, 67], [15, 72]];
  for (let i = 1; i < 9; i++) dome.push([15 * Math.cos(i / 9 * TAU / 4), 72 + 13 * Math.sin(i / 9 * TAU / 4), 1]);
  add("model", new Solid().lathe([...dome, [3.4, 84.6], [3.4, 91], [5, 91], [5, 95], [0, 95]], { sides: 40 }), { open: [0, 0, 62], name: "dome" });

  yield;
  /* the approval gate: a barrier across the rail, with a lamp */
  const gate = new Solid().box(0, 0, 0, 34, 34, 4, 5).box(0, 0, 4, 22, 24, 48, 3).box(0, 0, 52, 26, 28, 3, 4);
  gate.screws([[-13, -13], [13, -13], [13, 13], [-13, 13]], 4, 1.5);
  for (let i = 0; i < 4; i++) gate.line([11.1, -7, 12 + i * 4], [11.1, 7, 12 + i * 4]);
  gate.lathe([[0, 11], [6.5, 11], [6.5, 15], [0, 15]], { axis: "x", at: [0, 0, 40], sides: 20 });
  add("approval", gate);
  const lamp = [[7, 55], [7, 59]];
  for (let i = 1; i <= 6; i++) lamp.push([7 * Math.cos(i / 6 * TAU / 4), 59 + 9 * Math.sin(i / 6 * TAU / 4), i < 6]);
  add("approval", new Solid().lathe([[0, 55], ...lamp], { sides: 24 }), { open: [0, 0, 26], name: "lamp" });
  const arm = new Solid().box(18, 38, -3.5, 4, 112, 7).box(18, -22, -7, 9, 16, 14, 2);
  for (let y = 0; y < 84; y += 14) for (const z of [-3.5]) arm.line([20.1, y + 2, z], [20.1, y + 9, z + 7]);
  arm.lathe([[0, 14], [4, 14], [4, 24], [0, 24]], { axis: "x", sides: 16 });
  add("approval", arm, { pivot: [0, 0, 40], open: [40, 0, 6], name: "arm" });

  yield;
  /* the tools: a carousel with six of them */
  const column = new Solid().lathe([[0, 0], [27, 0], [27, 4], [24, 6], [12, 6], [9, 10], [9, 62], [0, 62]], { sides: 36 });
  column.screws(Array.from({ length: 6 }, (_, i) => [19 * Math.cos(i / 6 * TAU), 19 * Math.sin(i / 6 * TAU)]), 6, 1.6);
  add("tools", column);
  const wheel = new Solid().lathe([[0, 60], [43, 60], [43, 67], [40, 69], [16, 69], [16, 73], [12, 78], [5, 78], [5, 86], [0, 86]], { sides: 54 });
  for (let i = 0; i < 6; i++) {
    const at = [32 * Math.cos(i / 6 * TAU), 32 * Math.sin(i / 6 * TAU), 0], tip = 26 + (i % 3) * 5;
    const shapes = [
      [[0, tip], [1.6, tip + 5], [1.6, 46]],                                        // a point
      [[0, tip], [5, tip], [5, tip + 7], [2.4, tip + 9], [2.4, 46]],                 // a driver
      [[0, tip], [2.4, tip + 1], [2.4, tip + 16], [4, tip + 18], [4, 46]],           // a drill
      [[0, tip], [6.5, tip], [6.5, tip + 3], [2, tip + 8], [2, 46]],                 // a cup
      [[0, tip], [3.4, tip + 3.4], [0.9, tip + 7], [0.9, 46]],                       // a probe
      [[0, tip], [4.4, tip], [4.4, tip + 12], [2, tip + 14], [2, 46]],               // a mill
    ];
    wheel.lathe([...shapes[i], [6.4, 46], [6.4, 50], [5, 52], [5, 60]], { at, sides: 16 });
    wheel.lathe([[3.6, 69], [3.6, 71.4], [0, 71.4]], { at, sides: 12 });
  }
  add("tools", wheel, { open: [0, 0, 44], name: "wheel" });

  yield;
  /* the runner: a motor that turns the lead screw */
  const motor = new Solid().box(0, 0, 0, 76, 64, 5, 6).box(4, -4, 5, 58, 46, 50, 5);
  for (let i = 0; i < 9; i++) motor.box(4, -23 + i * 4.8, 55, 50, 1.8, 8);
  motor.screws([[-32, -26], [32, -26], [32, 26], [-32, 26]], 5, 2);
  for (let i = 0; i < 5; i++) motor.line([33.1, -20, 14 + i * 5], [33.1, 10, 14 + i * 5]);
  motor.lathe([[0, 19], [15, 19], [15, 23], [6, 23], [6, 27], [0, 27]], { axis: "y", at: [4, 0, 32], sides: 32 });
  add("runner", motor);
  const cog = new Solid().prism(gear(22, 25, 29.5), 27, 34, { axis: "y" });
  cog.lathe([[0, 34], [9, 34], [9, 38], [4, 38], [4, 43], [0, 43]], { axis: "y", sides: 28 });
  for (let i = 0; i < 6; i++) cog.lathe([[0, 34], [3.6, 34], [3.6, 34.5], [0, 34.5]], { axis: "y", at: [16.5 * Math.cos(i / 6 * TAU), 0, 16.5 * Math.sin(i / 6 * TAU)], sides: 16 });
  add("runner", cog, { pivot: [4, 0, 32], open: [0, 58, 0], name: "cog" });

  yield;
  /* the carriage that carries one event at a time */
  const carriage = new Solid().box(0, 0, 8, 30, 42, 11, 4).box(0, -13, 19, 12, 5, 13, 1).box(0, 13, 19, 12, 5, 13, 1);
  carriage.screws([[-10, -16], [10, -16], [10, 16], [-10, 16]], 19, 1.4);
  carriage.line([15.1, -14, 13.5], [15.1, 14, 13.5]);
  add("event", carriage, { name: "carriage" });

  yield;
  /* the session: a drawer of filed cards */
  const drawer = new Solid().box(0, 0, 0, 268, 60, 4, 3).box(0, -28, 4, 268, 3, 15).box(0, 28, 4, 268, 3, 15).box(132, 0, 4, 4, 53, 21).box(-132, 0, 4, 4, 53, 15);
  drawer.lathe([[0, 134], [2.6, 134], [2.6, 139], [6, 141], [6, 145], [0, 146]], { axis: "x", at: [0, 0, 13], sides: 20 });
  for (const [a, b] of [[[-13, 18], [13, 18]], [[13, 18], [13, 23]], [[13, 23], [-13, 23]], [[-13, 23], [-13, 18]]]) drawer.line([134.1, ...a], [134.1, ...b]);
  drawer.line([134.1, -9, 20.5], [134.1, 5, 20.5]);
  for (let i = 0; i <= 50; i++) { const x = -125 + i * 5; drawer.line([x, 29.6, 19], [x, 29.6, i % 5 ? 16.4 : 13.6]); }
  add("session", drawer, { name: "drawer" });

  yield;
  /* the cards, numbered in the order the events were stored */
  for (let n = 1; n <= CARDS; n++) {
    const card = new Solid(), tab = -17 + ((n - 1) % 4) * 9;
    card.prism([[-22, 0], [22, 0], [22, 27], [-22, 27]], -0.7, 0.7, { axis: "x" });
    card.prism([[tab - 1, 27], [tab + 11, 27], [tab + 10, 33], [tab, 33]], -0.7, 0.7, { axis: "x" });
    numeral(card, n, 0.9, -17, 10);
    for (let i = 0; i < 3; i++) card.line([0.9, n > 9 ? 4 : 0, 19 - i * 4.4], [0.9, i === 2 ? 9 : 16, 19 - i * 4.4]);
    add("card", card, { name: "card", number: n });
  }

  yield;
  /* the feature modules */
  FEATURES.forEach((name, i) => {
    const m = new Solid().box(0, 11, -14, 24, 20, 12, 2.5).box(0, 22, -12.5, 18, 3, 9, 1.5);
    for (const dx of [-5, 0, 5]) m.box(dx, -3, -9.6, 2, 9, 2.4);
    for (const dx of [-7, -3.5, 0, 3.5, 7]) m.line([dx, 4, -1.9], [dx, 17, -1.9]);
    add("module", m, { name, index: i, seat: [176 - i * 32, 135, 0] });
  });
  return groups;
}

/** Makes the solids between other work, then hands them to `new Machine`. */
export async function solids() {
  const work = build();
  for (;;) {
    const { done, value } = work.next();
    if (done) return value;
    await new Promise((next) => setTimeout(next));
  }
}

/* ---- Drawing ------------------------------------------------------------- */

const VIEW = `
uniform mat3 uTurn; uniform vec3 uMove; uniform mat3 uEye; uniform vec3 uFocus;
uniform vec2 uCentre; uniform vec2 uHalf; uniform float uScale;
vec4 project(vec3 world) {
  vec3 e = uEye * (world - uFocus);
  return vec4((uCentre + e.xy * uScale) / uHalf, -e.z / 2400.0, 1.0);
}`;
const FACE_VERT = `#version 300 es
layout(location=0) in vec3 aAt; layout(location=1) in vec3 aNormal;
${VIEW}
out vec3 vAt; out vec3 vNormal;
void main() { vAt = aAt; vNormal = uTurn * aNormal; gl_Position = project(uTurn * aAt + uMove); }`;
const BAYER = `
float bayer(vec2 p) {
  ivec2 q = ivec2(mod(floor(p), 8.0)); int v = 0;
  for (int i = 0; i < 3; i++) { int x = (q.x >> i) & 1, y = (q.y >> i) & 1; v = v * 4 + ((x ^ y) * 2 + y); }
  return (float(v) + 0.5) / 64.0;
}`;
const VEIL = `
uniform vec4 uVeil; // the drawing dissolves toward the text: left from, to; bottom from, to
float veil() {
  return smoothstep(uVeil.x, uVeil.y, gl_FragCoord.x) * smoothstep(uVeil.z, uVeil.w, gl_FragCoord.y);
}`;
const FACE_FRAG = `#version 300 es
precision highp float; precision highp int;
in vec3 vAt; in vec3 vNormal; out vec4 colour;
uniform vec3 uPaper, uInk, uAccent; uniform float uHot, uFill, uPitch, uFaint, uDot;
${BAYER}${VEIL}
void main() {
  float grain = bayer(gl_FragCoord.xy / uDot);
  if (grain > uFill * veil() * 1.02) discard;
  vec3 n = normalize(vNormal);
  float dark = clamp(0.62 - dot(n, normalize(vec3(-0.12, 0.62, 0.78))), 0.0, 1.0);
  float s = (vAt.x - vAt.y + vAt.z * 1.15) / uPitch, w = fwidth(s);
  float stripe = abs(fract(s) - 0.5);
  float width = 0.07 + dark * 0.22;
  float hatch = dark > 0.02 ? 1.0 - smoothstep(width - w, width + w, stripe) : 0.0;
  hatch = mix(hatch, width * 2.0, smoothstep(0.35, 0.8, w)) * step(0.02, dark);
  vec3 ground = mix(uPaper, uAccent, step(grain, uHot));
  colour = vec4(mix(ground, uInk, hatch * mix(0.72, 0.22, uFaint)), 1.0);
}`;
const EDGE_VERT = `#version 300 es
layout(location=0) in vec3 aFrom; layout(location=1) in vec3 aTo;
layout(location=2) in vec3 aN1; layout(location=3) in vec3 aN2; layout(location=4) in float aKind;
${VIEW}
uniform float uWidth, uPen; uniform vec3 uView;
out float vAcross; out float vHalf; flat out float vFine;
void main() {
  vec3 a = uTurn * aFrom + uMove, b = uTurn * aTo + uMove;
  if (aKind == 1.0 && (dot(uTurn * aN1, uView) > 0.0) == (dot(uTurn * aN2, uView) > 0.0)) { gl_Position = vec4(2.0); return; }
  float turn = fract(sin(dot(floor(aFrom * 0.13), vec3(12.99, 78.23, 37.72))) * 43758.5);
  float drawn = clamp(uPen * 1.8 - turn * 0.8, 0.0, 1.0);
  if (drawn <= 0.0) { gl_Position = vec4(2.0); return; }
  b = mix(a, b, drawn);
  vec4 p = project(a), q = project(b);
  vec2 along = (q.xy - p.xy) * uHalf; float l = length(along);
  if (l < 1e-4) { gl_Position = vec4(2.0); return; }
  along /= l;
  float half_ = (aKind == 2.0 ? 0.5 : 1.0) * uWidth * 0.5 + 0.7;
  float side = (gl_VertexID & 1) == 0 ? -1.0 : 1.0, end = gl_VertexID < 2 ? 0.0 : 1.0;
  vec4 at = mix(p, q, end);
  at.xy += (vec2(-along.y, along.x) * side * half_ + along * (end * 2.0 - 1.0) * 0.4) / uHalf;
  at.z -= aKind == 2.0 ? 0.0002 : 0.0005;
  vAcross = side * half_; vHalf = half_ - 0.7; vFine = aKind == 2.0 ? 1.0 : 0.0;
  gl_Position = at;
}`;
const EDGE_FRAG = `#version 300 es
precision highp float;
in float vAcross; in float vHalf; flat in float vFine; out vec4 colour;
uniform vec3 uInk; uniform float uFaint, uAlpha;${VEIL}
void main() {
  float a = clamp(vHalf + 0.5 - abs(vAcross), 0.0, 1.0) * min(1.0, vHalf * 2.0 + 0.35);
  a *= mix(1.0, 0.34, uFaint) * mix(1.0, 0.7, vFine) * uAlpha * veil();
  colour = vec4(uInk * a, a);
}`;
const FLOOR_FRAG = `#version 300 es
precision highp float; precision highp int;
in vec3 vAt; out vec4 colour;
uniform vec3 uInk; uniform float uDot, uAlpha;
${BAYER}${VEIL}
void main() {
  vec2 d = abs(vAt.xy) - vec2(214.0, 129.0);
  float away = length(max(d, 0.0)) + min(max(d.x, d.y), 0.0);
  float shade = 0.46 * pow(clamp(1.0 - away / 74.0, 0.0, 1.0), 2.0) * uAlpha * veil();
  if (shade < bayer(gl_FragCoord.xy / uDot)) discard;
  colour = vec4(uInk, 1.0) * 0.8;
}`;

const colourOf = (value) => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(value.slice(i, i + 2), 16) / 255);
  return [r, g, b];
};
const EYE3 = [1, 0, 0, 0, 1, 0, 0, 0, 1];

/** A damped spring that lands softly. */
class Spring {
  constructor(value = 0, k = 150, c = 19) { Object.assign(this, { value, goal: value, speed: 0, k, c }); }
  step(dt) {
    for (let left = dt; left > 0; left -= 0.008) {
      const h = Math.min(left, 0.008);
      this.speed += ((this.goal - this.value) * this.k - this.speed * this.c) * h;
      this.value += this.speed * h;
    }
    if (Math.abs(this.goal - this.value) < 0.001 && Math.abs(this.speed) < 0.01) { this.value = this.goal; this.speed = 0; return false; }
    return true;
  }
  jump(value = this.goal) { this.value = this.goal = value; this.speed = 0; }
}

export class Machine {
  /**
   * @param canvas  drawn on, and what the pointer works on
   * @param options.reduce   the reduced-motion media query
   * @param options.onHover  told the part under the pointer, or null
   * @param options.onModule told when a module is pressed
   * @param options.onFrame  told after each drawn frame, to place labels
   */
  constructor(canvas, groups, { reduce, onHover = () => {}, onModule = () => {}, onFrame = () => {} }) {
    const gl = canvas.getContext("webgl2", { antialias: true, alpha: true, premultipliedAlpha: true, powerPreference: "low-power" });
    if (!gl) throw new Error("no WebGL2");
    Object.assign(this, { canvas, gl, reduce, onHover, onModule, onFrame });
    this.groups = groups;
    this.parts = PARTS.map((part) => ({
      ...part,
      drag: [new Spring(), new Spring(), new Spring()], hot: new Spring(0, 220, 28), open: new Spring(0, 130, 18), faint: new Spring(0, 120, 22),
    }));
    this.byName = Object.fromEntries(this.parts.map((p) => [p.name, p]));
    this.modules = FEATURES.map((name) => ({ name, in: new Spring(0, 110, 17), hot: new Spring(0, 220, 28) }));
    this.cards = Array.from({ length: CARDS }, () => ({ show: new Spring(0, 160, 22), lift: new Spring(0, 200, 20), hot: new Spring(0, 200, 26), x: new Spring(0, 160, 22) }));
    this.pose = { x: 0.5, y: 0.5, size: 640, focus: [0, 0, 30], yaw: 45, tilt: 31, apart: 0, veilX: 0, veilY: 0, part: null };
    this.now = structuredClone(this.pose);
    this.pen = 0; this.fill = 0; this.turn = 0; this.turnSpeed = 0; this.quality = 1; this.pitch = 1;
    this.running = false; this.time = 0; this.dirty = true; this.shown = true;
    /* the run: what the carriage is doing */
    this.at = HOME; this.queue = []; this.step = null; this.stored = 0; this.active = false; this.carrying = 0;
    this.gate = new Spring(0, 60, 9); this.lampOn = 0; this.wheel = new Spring(0, 60, 12);
    this.setup();
    this.listen();
    this.resize();
    this.frame = this.frame.bind(this);
  }

  setup() {
    const gl = this.gl;
    const program = (vert, frag) => {
      const p = gl.createProgram();
      for (const [type, source] of [[gl.VERTEX_SHADER, vert], [gl.FRAGMENT_SHADER, frag]]) {
        const shader = gl.createShader(type);
        gl.shaderSource(shader, source); gl.compileShader(shader); gl.attachShader(p, shader);
      }
      gl.linkProgram(p);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS)) {
        throw new Error(gl.getAttachedShaders(p).map((s) => gl.getShaderInfoLog(s)).join("\n") + gl.getProgramInfoLog(p));
      }
      const at = {};
      for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) {
        const { name } = gl.getActiveUniform(p, i);
        at[name] = gl.getUniformLocation(p, name);
      }
      return { p, at };
    };
    this.faces = program(FACE_VERT, FACE_FRAG);
    this.edges = program(EDGE_VERT, EDGE_FRAG);
    this.floor = program(FACE_VERT, FLOOR_FRAG);
    const buffer = (data) => { const b = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, b); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(data), gl.STATIC_DRAW); };
    const faceArray = (data) => {
      const vao = gl.createVertexArray(); gl.bindVertexArray(vao); buffer(data);
      for (const i of [0, 1]) { gl.enableVertexAttribArray(i); gl.vertexAttribPointer(i, 3, gl.FLOAT, false, 24, i * 12); }
      return vao;
    };
    for (const g of this.groups) {
      const { faces, edges } = g.solid;
      g.faceArray = faceArray(faces); g.faceCount = faces.length / 6;
      g.edgeArray = gl.createVertexArray(); gl.bindVertexArray(g.edgeArray); buffer(edges);
      for (const [i, size, at] of [[0, 3, 0], [1, 3, 12], [2, 3, 24], [3, 3, 36], [4, 1, 48]]) {
        gl.enableVertexAttribArray(i); gl.vertexAttribPointer(i, size, gl.FLOAT, false, 52, at); gl.vertexAttribDivisor(i, 1);
      }
      g.edgeCount = edges.length / 13;
      const low = [Infinity, Infinity, Infinity], high = low.map((v) => -v);
      for (let i = 0; i < faces.length; i += 6) for (let k = 0; k < 3; k++) { low[k] = Math.min(low[k], faces[i + k]); high[k] = Math.max(high[k], faces[i + k]); }
      g.low = low; g.high = high;
    }
    const f = [[-320, -230], [320, -230], [320, 230], [-320, 230]].map(([x, y]) => [x, y, -24, 0, 0, 1]);
    this.floorArray = faceArray([f[0], f[1], f[2], f[0], f[2], f[3]].flat());
    /* loose lines: centre lines, dimensions */
    this.looseArray = gl.createVertexArray(); gl.bindVertexArray(this.looseArray);
    this.looseBuffer = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, this.looseBuffer);
    for (const [i, size, at] of [[0, 3, 0], [1, 3, 12], [2, 3, 24], [3, 3, 36], [4, 1, 48]]) {
      gl.enableVertexAttribArray(i); gl.vertexAttribPointer(i, size, gl.FLOAT, false, 52, at); gl.vertexAttribDivisor(i, 1);
    }
    gl.bindVertexArray(null);
  }

  /** The palette: ink and paper from the page, one colour per part for its lit state. */
  colours({ paper, ink, accents }) {
    this.paper = colourOf(paper); this.ink = colourOf(ink);
    this.dark = colourOf("#0a0a0a"); // lines on a lit part, in both themes
    this.accents = Object.fromEntries(Object.entries(accents).map(([k, v]) => [k, colourOf(v)]));
    this.dirty = true;
  }

  resize() {
    const ratio = Math.min(devicePixelRatio || 1, 2) * this.quality;
    this.width = this.canvas.clientWidth; this.height = this.canvas.clientHeight;
    this.canvas.width = Math.max(1, Math.round(this.width * ratio)); this.canvas.height = Math.max(1, Math.round(this.height * ratio));
    this.ratio = ratio; this.dirty = true;
  }

  start() { if (!this.running) { this.running = true; this.last = 0; requestAnimationFrame(this.frame); } }
  stop() { this.running = false; }

  /* ---- The run, in the words of adkit's events ---- */

  /** Files the first `n` cards at once. */
  file(n) { this.stored = n; this.cards.forEach((c, i) => { c.show.jump(i < n ? 1 : 0); }); this.dirty = true; }
  clear() {
    this.queue = []; this.step = null; this.active = false; this.carrying = 0; this.lampOn = 0; this.gate.goal = 0;
    this.stored = 0; for (const c of this.cards) { c.show.goal = 0; c.hot.goal = 0; c.lift.goal = 0; }
    this.at = HOME; this.settle();
  }
  begin() { this.active = true; this.lampOn = 0; this.settle(); }
  go(place) { this.push({ to: STATION[place], place }); }
  mark(number) { this.push({ to: this.slot(number), slot: number }, { store: number }); }
  drop() { this.queue = []; this.step = null; this.active = false; this.carrying = 0; this.fell = 1; this.settle(); }
  finish(waiting) { this.push(waiting ? { wait: true } : { to: HOME, done: true }); }
  push(...steps) { this.queue.push(...steps); this.settle(); }
  settle() { this.dirty = true; if (this.reduce.matches) this.work(60); }
  get busy() { return this.queue.length > 0 || this.step !== null; }
  slot(n) { const room = Math.max(9, this.stored + 1, n); return 118 - (n - 1) * Math.min(19, 236 / (room - 0.5)); }

  /** Works through queued steps for `dt` seconds. */
  work(dt) {
    while (dt > 0) {
      if (!this.step) {
        const next = this.queue.shift();
        if (!next) return;
        this.step = { ...next, from: this.at, t: 0 };
        if (next.to !== undefined) this.step.takes = 0.22 + Math.abs(next.to - this.at) / 520;
        else if (next.store) this.step.takes = 0.42;
        else { if (next.wait) { this.lampOn = 1; this.gate.goal = 1; this.active = false; } this.step = null; continue; }
        if (next.place === "tool") this.gate.goal = 0;
        if (next.place === "tool") this.wheel.goal += TAU / 6;
        if (next.slot) this.carrying = next.slot;
      }
      const s = this.step, use = Math.min(dt, s.takes - s.t);
      s.t += use; dt -= use;
      const t = smooth(s.t / s.takes);
      if (s.to !== undefined) this.at = mix(s.from, s.to, t);
      if (s.store) this.filing = t;
      if (s.t >= s.takes - 1e-6) {
        if (s.store) {
          this.stored = Math.max(this.stored, s.store); this.carrying = 0; this.filing = 0;
          const card = this.cards[s.store - 1];
          if (card) card.show.jump(1);
        }
        if (s.done) { this.active = false; this.gate.goal = 0; this.lampOn = 0; }
        this.step = null;
      }
    }
  }

  select(number) {
    this.cards.forEach((c, i) => { c.lift.goal = i + 1 === number ? 15 : 0; c.hot.goal = i + 1 === number ? 1 : 0; });
    this.dirty = true;
  }

  plug(name, on) { this.modules.find((m) => m.name === name).in.goal = on ? 1 : 0; this.dirty = true; }

  /* ---- Where things are ---- */

  eye() {
    const a = (this.now.yaw + this.turn) * Math.PI / 180, e = this.now.tilt * Math.PI / 180;
    this.right = [-Math.sin(a), Math.cos(a), 0];
    this.up = [-Math.sin(e) * Math.cos(a), -Math.sin(e) * Math.sin(a), Math.cos(e)];
    this.view = [Math.cos(e) * Math.cos(a), Math.cos(e) * Math.sin(a), Math.sin(e)];
    this.scale = Math.min(this.width, this.height * 1.5) / this.now.size;
    this.centre = [this.now.x * this.width, this.now.y * this.height];
  }

  /** A world point on the canvas, in CSS pixels. */
  screen(p) {
    const q = sub(p, this.now.focus);
    return [this.centre[0] + dot(q, this.right) * this.scale, this.centre[1] - dot(q, this.up) * this.scale];
  }

  /** Where a part sits now, before its groups' own motion. */
  place(part) {
    const s = part.seat, k = smooth(this.now.apart);
    return [0, 1, 2].map((i) => s[i] + part.apart[i] * k + part.drag[i].value + (i === 2 ? part.open.value * (part.name === "base" ? 0 : 9) : 0));
  }

  /** The turn and position of each group for this frame. */
  arrange() {
    const k = smooth(this.now.apart);
    for (const g of this.groups) {
      g.hide = false; g.turnBy = EYE3; g.hot = 0; g.faint = 0; g.solidness = 1;
      if (g.part === "card") { this.arrangeCard(g); continue; }
      if (g.part === "module") {
        const m = this.modules[g.index], base = this.place(this.byName.base), out = 1 - m.in.value;
        g.move = [base[0] + g.seat[0], base[1] + g.seat[1] + out * 74, base[2]];
        g.solidness = clamp(m.in.value * 1.6); g.hide = m.in.value < 0.01;
        g.hot = m.hot.value; g.accent = this.accents.module; g.faint = this.byName.base.faint.value;
        continue;
      }
      const part = this.byName[g.part], at = this.place(part), wide = Math.max(k, part.open.value * 0.42);
      let turn = 0, axis = "z", shift = [0, 0, 0];
      if (g.name === "cog") { turn = this.spin; axis = "y"; }
      if (g.name === "wheel") { turn = this.wheel.value + part.open.value * 0.5; }
      if (g.name === "arm") { turn = mix(1.18, 0, clamp(this.gate.value, -0.06, 1.06)) - part.open.value * 0.3 * (1 - this.gate.value); axis = "x"; }
      if (g.name === "carriage") shift = [this.at, 0, 0];
      if (g.name === "drawer") shift = [part.open.value * 46, 0, 0];
      g.move = at.map((v, i) => v + g.pivot[i] + shift[i] + g.open[i] * wide);
      if (turn) {
        const c = Math.cos(turn), s = Math.sin(turn);
        g.turnBy = axis === "z" ? [c, s, 0, -s, c, 0, 0, 0, 1] : axis === "y" ? [c, 0, -s, 0, 1, 0, s, 0, c] : [1, 0, 0, 0, c, s, 0, -s, c];
      }
      g.hot = part.hot.value; g.accent = this.accents[g.part]; g.faint = part.faint.value;
      if (g.name === "lamp" && this.lampOn) { g.hot = 1; g.accent = this.accents.lamp; g.faint = 0; }
    }
  }

  arrangeCard(g) {
    const c = this.cards[g.number - 1], drawer = this.byName.session, carriage = this.byName.event;
    const home = this.place(drawer), slide = drawer.open.value * 46;
    const x = c.x.value;
    const filed = [home[0] + x + slide, home[1], home[2] + 4 + c.lift.value];
    g.accent = this.accents.card; g.hot = c.hot.value; g.faint = drawer.faint.value;
    if (this.carrying === g.number) {
      const from = this.place(carriage), t = this.filing || 0, held = [from[0] + this.at, from[1], from[2] + 20];
      const to = [home[0] + this.slot(g.number) + slide, home[1], home[2] + 4];
      g.move = [mix(held[0], to[0], t), mix(held[1], to[1], t), mix(held[2], to[2], t) + Math.sin(t * Math.PI) * 26];
      g.hot = 1; g.faint = 0; return;
    }
    g.move = filed; g.solidness = clamp(c.show.value); g.hide = c.show.value < 0.01;
  }

  /* ---- The frame ---- */

  frame(now) {
    if (!this.running) return;
    requestAnimationFrame(this.frame);
    const dt = this.last ? Math.min((now - this.last) / 1000, 0.05) : 0.016;
    if (this.last) this.pace(now - this.last);
    this.last = now;
    if (!this.paper) return;
    // Out of sight the run goes on, but nothing is drawn.
    if ((this.advance(dt) || this.dirty) && this.shown) { this.dirty = false; this.draw(); this.onFrame(this); }
  }

  /** Slow frames lower the resolution, so the page stays smooth. */
  pace(ms) {
    if (document.hidden || ms > 400) return;
    this.average = mix(this.average ?? 16, ms, 0.05);
    this.count = (this.count ?? 0) + 1;
    if (this.count > 60 && this.average > 26 && this.quality > 0.5) {
      this.quality = this.quality > 0.75 ? 0.75 : 0.5; this.count = 0; this.average = 16; this.resize();
    }
  }

  advance(dt) {
    const still = this.reduce.matches;
    let moving = false;
    const spring = (s) => { if (s.value === s.goal && !s.speed) return; if (still) s.jump(); else s.step(dt); moving = true; };
    /* the camera follows the page */
    const k = still ? 1 : 1 - Math.exp(-dt * 7);
    for (const key of ["x", "y", "size", "yaw", "tilt", "apart", "veilX", "veilY"]) {
      const gap = this.pose[key] - this.now[key];
      if (Math.abs(gap) > (key === "size" ? 0.05 : 0.0004)) { this.now[key] += gap * k; moving = true; } else this.now[key] = this.pose[key];
    }
    for (let i = 0; i < 3; i++) {
      const gap = this.pose.focus[i] - this.now.focus[i];
      if (Math.abs(gap) > 0.02) { this.now.focus[i] += gap * k; moving = true; } else this.now.focus[i] = this.pose.focus[i];
    }
    if (!this.turning && this.turn) { this.turn = Math.abs(this.turn) < 0.05 ? 0 : this.turn * Math.exp(-dt * (still ? 99 : 2.2)); moving = true; }
    if (this.pen < 1) { this.pen = still ? 1 : Math.min(1, this.pen + dt / 1.5); moving = true; }
    if (this.pen > 0.45 && this.fill < 1) { this.fill = still ? 1 : Math.min(1, this.fill + dt / 0.7); moving = true; }

    if (this.step || this.queue.length) { this.work(dt); moving = true; }
    for (const part of this.parts) {
      const lit = this.hovered === part.name || this.held?.part === part || this.focused === part.name;
      part.hot.goal = lit ? 1 : 0;
      part.open.goal = lit && this.held?.part !== part ? 1 : 0;
      part.faint.goal = this.pose.part && this.pose.part !== part.name && !lit ? 1 : 0;
      if (this.pose.part === part.name) part.hot.goal = 1;
      part.drag.forEach(spring); spring(part.hot); spring(part.open); spring(part.faint);
    }
    this.modules.forEach((m, i) => { m.hot.goal = this.hovered === "module" && this.module === i ? 1 : 0; spring(m.in); spring(m.hot); });
    this.cards.forEach((c, i) => {
      c.x.goal = this.slot(i + 1);
      if (c.show.value < 0.01 || (this.carrying === i + 1)) c.x.jump();
      spring(c.x); spring(c.show); spring(c.lift); spring(c.hot);
    });
    spring(this.gate); spring(this.wheel);
    const speed = still ? 0 : this.active || this.busy ? 3.2 : this.byName.runner.open.goal ? 2.2 : 0;
    this.turnSpeed += (speed - this.turnSpeed) * Math.min(1, dt * 4);
    if (this.turnSpeed > 0.01) { this.spin = (this.spin ?? 0) + this.turnSpeed * dt; moving = true; }
    return moving;
  }

  draw() {
    const { gl } = this, r = this.ratio;
    this.eye(); this.arrange();
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.DEPTH_TEST); gl.depthFunc(gl.LEQUAL);
    const eye = [0, 1, 2].flatMap((i) => [this.right[i], this.up[i], this.view[i]]);
    const half = [this.canvas.width / 2, this.canvas.height / 2];
    const common = ({ p, at }) => {
      gl.useProgram(p);
      gl.uniformMatrix3fv(at.uEye, false, eye); gl.uniform3fv(at.uFocus, this.now.focus);
      gl.uniform2f(at.uCentre, this.centre[0] * r - half[0], half[1] - this.centre[1] * r);
      gl.uniform2fv(at.uHalf, half); gl.uniform1f(at.uScale, this.scale * r); gl.uniform3fv(at.uInk, this.ink);
      const w = this.canvas.width, h = this.canvas.height, { veilX, veilY } = this.now;
      gl.uniform4f(at.uVeil, (veilX - 0.07) * w - 2, veilX * w - 1, (veilY - 0.1) * h - 2, veilY * h - 1);
      if (at.uDot) gl.uniform1f(at.uDot, Math.max(1, Math.round(1.5 * r)));
    };
    const pose = (at, g) => { gl.uniformMatrix3fv(at.uTurn, false, g.turnBy); gl.uniform3fv(at.uMove, g.move); };

    common(this.floor);
    pose(this.floor.at, { turnBy: EYE3, move: [this.byName.base.drag[0].value, this.byName.base.drag[1].value, -86 * smooth(this.now.apart)] });
    gl.uniform1f(this.floor.at.uAlpha, this.fill);
    gl.depthMask(false); gl.bindVertexArray(this.floorArray); gl.drawArrays(gl.TRIANGLES, 0, 6); gl.depthMask(true);

    common(this.faces);
    gl.enable(gl.POLYGON_OFFSET_FILL); gl.polygonOffset(1, 1);
    const { at } = this.faces;
    gl.uniform3fv(at.uPaper, this.paper); gl.uniform1f(at.uPitch, 4.4 / this.scale);
    for (const g of this.groups) {
      if (g.hide || this.fill <= 0) continue;
      pose(at, g);
      gl.uniform3fv(at.uInk, g.hot > 0.5 ? this.dark : this.ink); gl.uniform3fv(at.uAccent, g.accent); gl.uniform1f(at.uHot, g.hot); gl.uniform1f(at.uFaint, g.faint);
      gl.uniform1f(at.uFill, this.fill * g.solidness * 1.01);
      gl.bindVertexArray(g.faceArray); gl.drawArrays(gl.TRIANGLES, 0, g.faceCount);
    }
    gl.disable(gl.POLYGON_OFFSET_FILL);

    common(this.edges);
    const e = this.edges.at;
    gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false);
    gl.uniform3fv(e.uView, this.view); gl.uniform1f(e.uWidth, clamp(this.scale * 0.95, 0.8, 1.7) * r);
    gl.uniform1f(e.uPen, this.pen);
    for (const g of this.groups) {
      if (g.hide) continue;
      pose(e, g); gl.uniform3fv(e.uInk, g.hot > 0.5 ? this.dark : this.ink); gl.uniform1f(e.uFaint, g.faint); gl.uniform1f(e.uAlpha, g.solidness);
      gl.bindVertexArray(g.edgeArray); gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, g.edgeCount);
    }
    gl.uniform3fv(e.uInk, this.ink);
    this.loose(e, pose);
    gl.depthMask(true); gl.disable(gl.BLEND); gl.bindVertexArray(null);
  }

  /** Centre lines from a part to its seat, and the outline it left behind. */
  loose(at, pose) {
    const { gl } = this, lines = [];
    const dashed = (a, b, dash = 7, gap = 4) => {
      const d = sub(b, a), l = Math.hypot(...d);
      if (l < 6) return;
      const n = unit(d);
      for (let s = 0; s < l; s += dash + gap) {
        const t = Math.min(s + dash, l);
        lines.push(...a.map((v, i) => v + n[i] * s), ...a.map((v, i) => v + n[i] * t), 0, 0, 1, 0, 0, 1, 0);
      }
    };
    const baseZ = this.place(this.byName.base)[2];
    this.away = {};
    for (const part of this.parts) {
      const moved = Math.hypot(...part.drag.map((s) => s.value));
      this.away[part.name] = moved;
      if (part.name === "base") continue;
      const at3 = this.place(part);
      if (part.name === "event") at3[0] += this.at;
      if (this.now.apart > 0.02 || moved > 6) {
        const seat = [part.seat[0] + (part.name === "event" ? this.at : 0), part.seat[1], baseZ];
        dashed(at3, seat);
      }
      if (moved > 14) {
        for (const g of this.groups) {
          if (g.part !== part.name) continue;
          pose(at, { turnBy: g.turnBy, move: g.move.map((v, i) => v - part.drag[i].value) });
          gl.uniform1f(at.uFaint, 1); gl.uniform1f(at.uAlpha, 0.62);
          gl.bindVertexArray(g.edgeArray); gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, g.edgeCount);
        }
      }
    }
    if (!lines.length) return;
    pose(at, { turnBy: EYE3, move: [0, 0, 0] });
    gl.uniform1f(at.uFaint, 0.25); gl.uniform1f(at.uAlpha, 1);
    gl.bindVertexArray(this.looseArray); gl.bindBuffer(gl.ARRAY_BUFFER, this.looseBuffer);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(lines), gl.DYNAMIC_DRAW);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, lines.length / 13);
  }

  /* ---- Picking and dragging ---- */

  /** The part under a point of the canvas: a ray against every solid. */
  pick(x, y) {
    if (!this.right) return null;
    const u = (x - this.centre[0]) / this.scale, v = -(y - this.centre[1]) / this.scale;
    const from = [0, 1, 2].map((i) => this.now.focus[i] + this.right[i] * u + this.up[i] * v + this.view[i] * 1500);
    const ray = this.view.map((c) => -c);
    let best = Infinity, found = null;
    for (const g of this.groups) {
      if (g.hide || g.solidness < 0.5) continue;
      const m = g.turnBy, p = sub(from, g.move);
      const o = [m[0] * p[0] + m[1] * p[1] + m[2] * p[2], m[3] * p[0] + m[4] * p[1] + m[5] * p[2], m[6] * p[0] + m[7] * p[1] + m[8] * p[2]];
      const d = [m[0] * ray[0] + m[1] * ray[1] + m[2] * ray[2], m[3] * ray[0] + m[4] * ray[1] + m[5] * ray[2], m[6] * ray[0] + m[7] * ray[1] + m[8] * ray[2]];
      let near = -Infinity, far = Infinity;
      for (let i = 0; i < 3; i++) {
        const a = (g.low[i] - 2 - o[i]) / (d[i] || 1e-9), b = (g.high[i] + 2 - o[i]) / (d[i] || 1e-9);
        near = Math.max(near, Math.min(a, b)); far = Math.min(far, Math.max(a, b));
      }
      if (near > far || near > best) continue;
      const f = g.solid.faces;
      for (let i = 0; i < f.length; i += 18) {
        const e1x = f[i + 6] - f[i], e1y = f[i + 7] - f[i + 1], e1z = f[i + 8] - f[i + 2];
        const e2x = f[i + 12] - f[i], e2y = f[i + 13] - f[i + 1], e2z = f[i + 14] - f[i + 2];
        const px = d[1] * e2z - d[2] * e2y, py = d[2] * e2x - d[0] * e2z, pz = d[0] * e2y - d[1] * e2x;
        const det = e1x * px + e1y * py + e1z * pz;
        if (Math.abs(det) < 1e-9) continue;
        const tx = o[0] - f[i], ty = o[1] - f[i + 1], tz = o[2] - f[i + 2];
        const a = (tx * px + ty * py + tz * pz) / det;
        if (a < 0 || a > 1) continue;
        const qx = ty * e1z - tz * e1y, qy = tz * e1x - tx * e1z, qz = tx * e1y - ty * e1x;
        const b = (d[0] * qx + d[1] * qy + d[2] * qz) / det;
        if (b < 0 || a + b > 1) continue;
        const t = (e2x * qx + e2y * qy + e2z * qz) / det;
        if (t < best) { best = t; found = g; }
      }
    }
    if (!found) return null;
    return { name: found.part === "card" ? "session" : found.part, group: found };
  }

  hover(name, module) {
    if (this.hovered === name && this.module === module) return;
    this.hovered = name; this.module = module; this.dirty = true;
    this.canvas.style.cursor = name === "module" ? "pointer" : name ? "grab" : "";
    this.onHover(name);
  }

  /** Picks a part up from a point on the screen; the pointer events go to `target`. */
  grab(name, event, target) {
    const part = this.byName[name];
    target.setPointerCapture(event.pointerId);
    this.held = { part, id: event.pointerId, x: event.clientX, y: event.clientY, from: part.drag.map((s) => s.value), moved: 0 };
    this.canvas.style.cursor = "grabbing";
  }

  moveHeld(event) {
    const h = this.held;
    if (!h || h.id !== event.pointerId) return;
    const u = (event.clientX - h.x) / this.scale, v = -(event.clientY - h.y) / this.scale;
    h.moved = Math.max(h.moved, Math.hypot(event.clientX - h.x, event.clientY - h.y));
    h.part.drag.forEach((s, i) => s.jump(h.from[i] + this.right[i] * u + this.up[i] * v));
    this.dirty = true;
  }

  /** Lets go. Near its seat a part goes back in; elsewhere it stays. */
  release(event) {
    const h = this.held;
    if (!h || (event && h.id !== event.pointerId)) return;
    this.held = null; this.canvas.style.cursor = "";
    if (Math.hypot(...h.part.drag.map((s) => s.value)) * this.scale < 34) this.seat(h.part.name);
    this.dirty = true;
  }

  nudge(name, dx, dy) {
    const part = this.byName[name];
    part.drag.forEach((s, i) => { s.goal += this.right[i] * dx + this.up[i] * dy; });
    this.dirty = true;
  }

  /** Puts a part, or every part, back in its seat. */
  seat(name) {
    for (const part of this.parts) if (!name || part.name === name) part.drag.forEach((s) => { s.goal = 0; });
    this.dirty = true;
  }
  get scattered() { return this.parts.some((p) => p.drag.some((s) => Math.abs(s.goal) > 1)); }

  listen() {
    const c = this.canvas;
    const at = (e) => { const b = c.getBoundingClientRect(); return this.pick(e.clientX - b.left, e.clientY - b.top); };
    c.addEventListener("pointermove", (e) => {
      if (this.held) return this.moveHeld(e);
      if (this.turning) {
        this.turn = clamp(this.turning.from + (this.turning.x - e.clientX) * 0.28, -70, 70);
        this.dirty = true; return;
      }
      if (e.pointerType === "touch") return;
      this.pointer = e;
      if (this.asked) return;
      this.asked = true;
      requestAnimationFrame(() => {
        this.asked = false;
        if (this.held || this.turning) return;
        const hit = at(this.pointer);
        this.hover(hit?.name ?? null, hit?.group.index);
      });
    });
    c.addEventListener("pointerleave", () => { if (!this.held) this.hover(null); });
    c.addEventListener("pointerdown", (e) => {
      if (e.button) return;
      const hit = at(e);
      if (e.pointerType === "touch") this.hover(hit?.name ?? null, hit?.group.index);
      if (hit?.name === "module") return this.onModule(FEATURES[hit.group.index]);
      if (hit && hit.name !== "base") return this.grab(hit.name, e, c);
      if (!hit && e.pointerType === "touch") return;
      c.setPointerCapture(e.pointerId);
      this.turning = { x: e.clientX, from: this.turn };
      c.style.cursor = "grabbing";
    });
    const end = (e) => { this.release(e); this.turning = null; this.dirty = true; c.style.cursor = this.hovered ? "grab" : ""; };
    c.addEventListener("pointerup", end);
    c.addEventListener("pointercancel", end);
  }
}
