"use strict";
const $ = (s) => document.querySelector(s);
const STORE = "partituras.v1";
const NAMES = ["Do", "Re", "Mi", "Fa", "Sol", "La", "Si"];
const DURS = { 1: "Redonda", 2: "Blanca", 4: "Negra", 8: "Corchea", 16: "Semicorchea" };

let wasm, view, shown = [], zoom = +localStorage.getItem(STORE + ".zoom") || (innerWidth < 700 ? 1.8 : 1);
let sound = localStorage.getItem(STORE + ".sound") !== "off";
let paper = localStorage.getItem(STORE + ".paper") === "letter" ? "letter" : "a4";

/* ---------- Núcleo (WebAssembly) ---------- */
function call(message) {
  const input = new TextEncoder().encode(JSON.stringify(message));
  const ptr = wasm.alloc(input.length);
  new Uint8Array(wasm.memory.buffer, ptr, input.length).set(input);
  const packed = wasm.handle(ptr, input.length);
  const out = Number(packed >> 32n), len = Number(packed & 0xffffffffn);
  const text = new TextDecoder().decode(new Uint8Array(wasm.memory.buffer, out, len));
  wasm.release(out, len);
  return JSON.parse(text);
}

/** Envía una edición y redibuja. Devuelve false si el mensaje era inválido. */
function edit(cmd, args = {}) {
  const count = view?.score.events.length ?? 0;
  const res = call({ op: "edit", cmd, paper, ...args });
  if (res.error) return false;
  const moved = !view || view.state.head !== res.state.head;
  view = res;
  if (!["render", "select", "cursor"].includes(cmd)) {
    stop();
    save();
  }
  draw(moved || res.score.events.length > count);
  if (["note", "place", "move", "accidental"].includes(cmd)) preview();
  return true;
}

let saveTimer;
/** Hace sonar la nota recién escrita o corregida. */
function preview() {
  const e = view.score.events[view.state.head ?? view.score.events.length - 1];
  if (!sound || !e?.pitch || player) return;
  const { d, alter } = e.pitch;
  const midi = (Math.floor(d / 7) + 1) * 12 + [0, 2, 4, 5, 7, 9, 11][d % 7] + (alter ?? 0);
  const ctx = context();
  hum(ctx, ctx.destination, midi, ctx.currentTime + 0.01, 0.22);
}

function save() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(flush, 300);
}
function flush() {
  clearTimeout(saveTimer);
  try { localStorage.setItem(STORE, JSON.stringify(view.score)); }
  catch { toast("No se pudo autoguardar: usá «Guardar archivo»."); }
}

/* ---------- Dibujo ---------- */
function pageSize() {
  const { width, height } = view.layout;
  return { w: width * 1.75, h: height * 1.75 };
}

function sizePages() {
  requestAnimationFrame(placePop);
  const { w, h } = pageSize();
  const fit = Math.min($("#main").clientWidth - 32, 900);
  for (const el of $("#pages").children) {
    el.style.width = fit * zoom + "px";
    el.style.height = (fit * zoom * h) / w + "px";
    el.style.containIntrinsicSize = `${fit * zoom}px ${(fit * zoom * h) / w}px`;
  }
}

function printSize() {
  const { w, h } = pageSize();
  // Un pelo menos de alto evita hojas en blanco por redondeo.
  $("#page-size").textContent = `@page { size: ${w}mm ${h}mm; margin: 0 } :root { --paper-w: ${w}mm; --paper-h: ${h - 0.3}mm }`;
}

function draw(scroll) {
  const { layout, score, state } = view;
  const box = $("#pages");
  while (box.children.length > layout.pages.length) box.lastChild.remove();
  layout.pages.forEach((svg, i) => {
    let el = box.children[i];
    if (!el) {
      el = box.appendChild(document.createElement("div"));
      el.className = "page";
      el.dataset.page = i;
      shown[i] = null;
    }
    if (shown[i] !== svg) el.innerHTML = shown[i] = svg;
  });
  shown.length = layout.pages.length;
  sizePages();
  printSize();

  for (const [id, value] of [["title", score.title], ["composer", score.composer], ["tempo", score.tempo],
    ["chord", state.chord ?? ""], ["lyric", state.lyric ?? ""]]) {
    const el = $("#" + id);
    if (document.activeElement !== el || scroll) el.value = value;
  }
  $("#clef").value = score.clef;
  $("#key").value = score.key;
  const time = `${score.beats}/${score.beat_unit}`;
  if (![...$("#time").options].some((o) => o.value === time)) $("#time").add(new Option(time));
  $("#time").value = time;
  $("#undo").disabled = !state.canUndo;
  $("#redo").disabled = !state.canRedo;
  $("#hint").hidden = score.events.length > 0;

  const press = (el, on) => el.setAttribute("aria-pressed", on);
  for (const b of $("#durations").children) press(b, +b.dataset.dur === state.dur);
  press($("#dot"), state.dot);
  press($("#triplet"), state.triplet);
  press($("#tie"), state.tie);
  for (const b of document.querySelectorAll("[data-acc]")) press(b, state.pitch?.alter === +b.dataset.acc && state.pitch.alter !== 0);
  press($('[data-cmd="tie"]'), state.tie);
  press($('[data-cmd="dot"]'), state.head !== null && state.dot);
  status(describe());
  const last = state.head ?? score.events.length - 1;
  if (scroll) $(`g[data-i="${last}"]`)?.scrollIntoView({ block: "nearest", inline: "nearest" });
  placePop();
}

/** Coloca el menú de la nota seleccionada sobre ella, sin taparla ni tapar su pentagrama. */
function placePop() {
  const pop = $("#pop");
  const i = view?.state.head ?? null;
  const note = i === null || player ? null : $(`g[data-i="${i}"]`);
  const sys = note && view.layout.systems.find((s) => i >= s.first && i < s.end);
  if (!sys) return void (pop.hidden = true);
  pop.hidden = false;
  const svg = note.closest("svg").getBoundingClientRect();
  const k = svg.width / view.layout.width;
  const n = note.getBoundingClientRect();
  // Fuera de todo el renglón, para dejar a la vista sus acordes y su letra.
  const top = Math.min(n.top, svg.top + sys.top * k) - 6;
  const bottom = Math.max(n.bottom, svg.top + sys.bottom * k) + 6;
  const w = pop.offsetWidth, h = pop.offsetHeight;
  const y = top - h >= 62 ? top - h : bottom;
  pop.style.left = Math.min(innerWidth - w - 6, Math.max(6, n.left + n.width / 2 - w / 2)) + "px";
  pop.style.top = y + "px";
  // Fuera de la vista se esconde, salvo que se esté escribiendo en él.
  const gone = n.bottom < 60 || n.top > innerHeight - 70;
  pop.style.visibility = gone && !pop.contains(document.activeElement) ? "hidden" : "";
}

const pitchName = (p) => NAMES[((p.d % 7) + 7) % 7] + ["𝄫", "♭", "", "♯", "𝄪"][p.alter + 2] + " " + Math.floor(p.d / 7);

function describe() {
  const { state, score } = view;
  const off = state.balance ? ` · compás con figuras de ${state.balance > 0 ? "más" : "menos"}` : "";
  const linked = state.tie ? " · ligada a la siguiente" : "";
  if (state.head === null) return `${DURS[state.dur]}${state.dot ? " con puntillo" : ""} · al final${linked}${off}`;
  const e = score.events[state.head];
  const extra = (e.dot ? " con puntillo" : "") + (e.triplet ? " (tresillo)" : "");
  const many = state.range[1] - state.range[0];
  if (many > 1) return `${many} figuras seleccionadas`;
  return `${e.pitch ? pitchName(e.pitch) : "Silencio"} · ${DURS[e.dur].toLowerCase()}${extra}${off}`;
}
const status = (text) => ($("#status").textContent = text);

let toastTimer;
function toast(text) {
  const el = $("#toast");
  el.textContent = text;
  el.classList.add("on");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove("on"), 3000);
}

/* ---------- Ratón y táctil ---------- */
/** Traduce un punto de pantalla a una acción sobre la partitura. */
function locate(ev) {
  const svg = ev.target.closest?.(".page svg");
  if (!svg) return null;
  const page = +svg.parentElement.dataset.page;
  const box = svg.getBoundingClientRect();
  const scale = view.layout.width / box.width;
  const x = (ev.clientX - box.left) * scale, y = (ev.clientY - box.top) * scale;
  const sys = view.layout.systems.find((s) => s.page === page && y >= s.top && y <= s.bottom);
  if (!sys || y < sys.y - 5 || y > sys.y + 9 || x < 8.5 || x > view.layout.width - 8.5) return { svg };
  const near = sys.xs.findIndex((cx) => Math.abs(cx - x) < 1.1);
  const top = view.score.clef === "bass" ? 26 : 38;
  const d = top - Math.round((y - sys.y) * 2);
  return { svg, sys, x, y, d, near: near < 0 ? null : sys.first + near, at: sys.first + sys.xs.filter((cx) => cx < x).length };
}

function ghost(ev) {
  document.querySelector(".ghost")?.remove();
  if (ev.pointerType !== "mouse" || player) return;
  const hit = locate(ev);
  if (!hit?.sys || hit.near !== null) return view && status(describe());
  const rel = hit.sys.y + ((view.score.clef === "bass" ? 26 : 38) - hit.d) / 2;
  const ns = "http://www.w3.org/2000/svg";
  const g = document.createElementNS(ns, "g");
  g.setAttribute("class", "ghost");
  const name = { 1: "noteheadWhole", 2: "noteheadHalf" }[view.state.dur] ?? "noteheadBlack";
  g.innerHTML = `<use href="#g-${name}" x="${hit.x - 0.6}" y="${rel}"/>`;
  for (let l = -1; hit.sys.y + l >= rel; l--) g.innerHTML += `<path d="M${hit.x - 1.1} ${hit.sys.y + l}h2.2" stroke="currentColor" stroke-width=".16"/>`;
  for (let l = 5; hit.sys.y + l <= rel; l++) g.innerHTML += `<path d="M${hit.x - 1.1} ${hit.sys.y + l}h2.2" stroke="currentColor" stroke-width=".16"/>`;
  hit.svg.appendChild(g);
  status(NAMES[hit.d % 7] + " " + Math.floor(hit.d / 7));
}

function click(ev) {
  const hit = locate(ev);
  if (!hit) return;
  document.activeElement?.blur();
  const index = hit.near ?? (ev.shiftKey ? +ev.target.closest("g.ev")?.dataset.i : null);
  if (index !== null && !Number.isNaN(index)) edit("select", { index, extend: ev.shiftKey });
  else if (hit.sys) edit("place", { d: hit.d, at: hit.at });
  else edit("select", { index: null, extend: false });
}

/* ---------- Tarareo ---------- */
let audio, player;

function context() {
  audio ??= new (window.AudioContext || window.webkitAudioContext)();
  audio.resume();
  return audio;
}

/** Una nota con timbre de boca cerrada ("mmm"). */
function hum(ctx, out, midi, at, len, slides = []) {
  const hz = (m) => 440 * 2 ** ((m - 69) / 12);
  const freq = hz(midi);
  ctx.humWave ??= ctx.createPeriodicWave(new Float32Array(9), new Float32Array([0, 1, 0.55, 0.28, 0.12, 0.09, 0.05, 0.03, 0.02]));
  const osc = ctx.createOscillator(), filter = ctx.createBiquadFilter(), gain = ctx.createGain();
  const lfo = ctx.createOscillator(), depth = ctx.createGain();
  osc.setPeriodicWave(ctx.humWave);
  // La voz entra apenas por debajo de la nota y se acomoda.
  osc.frequency.setValueAtTime(freq * 0.975, at);
  osc.frequency.exponentialRampToValueAtTime(freq, at + Math.min(0.06, (slides[0]?.[1] ?? at + len) / 2 - at / 2));
  // Notas ligadas: la misma voz se desliza a la altura siguiente sin volver a atacar.
  let previous = freq;
  for (const [next, when] of slides) {
    osc.frequency.setValueAtTime(previous, when - 0.012);
    previous = hz(next);
    osc.frequency.exponentialRampToValueAtTime(previous, when + 0.012);
  }
  lfo.frequency.value = 5.2;
  depth.gain.setValueAtTime(0, at);
  depth.gain.setValueAtTime(0, at + Math.min(0.2, len));
  depth.gain.linearRampToValueAtTime(freq * 0.007, at + Math.min(0.45, len + 0.01));
  lfo.connect(depth).connect(osc.frequency);
  filter.type = "lowpass";
  filter.frequency.value = Math.max(900, ...[freq, ...slides.map(([m]) => hz(m))].map((f) => f * 2.5));
  const attack = Math.min(0.05, len * 0.3), release = Math.min(0.08, len * 0.3);
  gain.gain.setValueAtTime(0, at);
  gain.gain.linearRampToValueAtTime(0.32, at + attack);
  gain.gain.setValueAtTime(0.28, at + len - release);
  gain.gain.linearRampToValueAtTime(0, at + len);
  osc.connect(filter).connect(gain).connect(out);
  for (const node of [osc, lfo]) {
    node.start(at);
    node.stop(at + len);
  }
}

function play() {
  if (player) return stop();
  const { tones } = call({ op: "play", from: view.state.range?.[0] ?? 0 });
  if (!tones.length) return toast("Todavía no hay notas para tararear.");
  context();
  const out = audio.createGain();
  out.connect(audio.destination);
  const start = audio.currentTime + 0.08;
  const end = tones.at(-1).start + tones.at(-1).len;
  let next = 0, lit = null;
  // Programa de a poco para poder detener y no crear miles de nodos juntos.
  const schedule = () => {
    while (next < tones.length && start + tones[next].start < audio.currentTime + 1.5) {
      const t = tones[next++];
      const slur = [];
      while (tones[next]?.legato) slur.push(tones[next++]);
      const len = slur.reduce((sum, s) => sum + s.len, t.len);
      if (t.midi !== null) hum(audio, out, t.midi, start + t.start, len, slur.map((s) => [s.midi, start + s.start]));
    }
  };
  const follow = () => {
    const now = audio.currentTime - start;
    if (now > end + 0.1) return stop();
    let current = null;
    for (const t of tones) {
      if (t.start > now) break;
      current = t;
    }
    if (current && current.i !== lit) {
      lit = current.i;
      light(lit);
    }
    player.frame = requestAnimationFrame(follow);
  };
  schedule();
  player = { out, timer: setInterval(schedule, 200) };
  player.frame = requestAnimationFrame(follow);
  $("#play").textContent = "■";
  placePop();
}

function light(i) {
  document.querySelector("g.playing")?.classList.remove("playing");
  const g = $(`g[data-i="${i}"]`);
  g?.classList.add("playing");
  g?.scrollIntoView({ block: "nearest", inline: "nearest" });
}

function stop() {
  if (!player) return;
  clearInterval(player.timer);
  cancelAnimationFrame(player.frame);
  player.out.disconnect();
  player = null;
  document.querySelector("g.playing")?.classList.remove("playing");
  $("#play").textContent = "▶";
  placePop();
}

/* ---------- Archivos e impresión ---------- */
function download() {
  const blob = new Blob([JSON.stringify(view.score, null, 1)], { type: "application/json" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = (view.score.title.trim().replace(/[^\p{L}\p{N} _-]/gu, "") || "partitura") + ".partitura.json";
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}

async function openFile(file) {
  if (!file) return;
  try {
    if (file.size > 2e6) throw new Error("grande");
    const score = JSON.parse(await file.text());
    if (!Array.isArray(score?.events) || !edit("load", { score })) throw new Error("formato");
    toast("Partitura abierta.");
  } catch {
    toast("Ese archivo no es una partitura válida.");
  }
}

function printBlank() {
  const clef = $("#blank-clef").value || null;
  const { layout } = call({ op: "blank", paper, clef, staves: +$("#blank-staves").value });
  $("#blank-page").innerHTML = `<div class="page">${layout.pages[0]}</div>`;
  document.body.classList.add("blank-sheet");
  window.print();
}
addEventListener("afterprint", () => {
  document.body.classList.remove("blank-sheet");
  $("#blank-page").innerHTML = "";
});

/* ---------- Controles ---------- */
const meta = (args) => edit("meta", args);

function setZoom(value) {
  zoom = Math.min(2.5, Math.max(0.5, value));
  localStorage.setItem(STORE + ".zoom", zoom);
  sizePages();
}

/** Pasa a la nota siguiente o anterior mientras se escribe letra o acordes. */
function step(delta) {
  const events = view.score.events;
  let i = view.state.head + delta;
  while (events[i] && !events[i].pitch) i += delta;
  if (events[i]) {
    edit("select", { index: i, extend: false });
    document.activeElement.select();
  } else document.activeElement.blur();
}

function textKeys(ev) {
  const lyric = ev.target.id === "lyric";
  if (ev.key === "Enter" || (lyric && ev.key === " ") || ev.key === "Tab") {
    ev.preventDefault();
    step(ev.shiftKey && ev.key === "Tab" ? -1 : 1);
  }
}

const focusText = (id) => {
  if (!view.score.events.length) return toast("Primero escribí una nota.");
  if (view.state.head === null) edit("select", { index: view.score.events.length - 1, extend: false });
  const el = $("#" + id);
  el.focus();
  el.select();
};

const KEYS = {
  c: ["note", { step: 0 }], d: ["note", { step: 1 }], e: ["note", { step: 2 }], f: ["note", { step: 3 }],
  g: ["note", { step: 4 }], a: ["note", { step: 5 }], b: ["note", { step: 6 }],
  1: ["duration", { dur: 1 }], 2: ["duration", { dur: 2 }], 3: ["duration", { dur: 4 }],
  4: ["duration", { dur: 8 }], 5: ["duration", { dur: 16 }],
  ".": ["dot"], r: ["rest"], 0: ["rest"], t: ["tie"], v: ["triplet"],
  "+": ["accidental", { alter: 1 }], "=": ["accidental", { alter: 1 }], "-": ["accidental", { alter: -1 }],
  n: ["accidental", { alter: 0 }], "[": ["repeat_start"], "]": ["repeat_end"],
  delete: ["delete"], backspace: ["backspace"], escape: ["select", { index: null, extend: false }],
};

function keydown(ev) {
  const tag = ev.target.tagName;
  const key = ev.key.toLowerCase();
  const ctrl = ev.ctrlKey || ev.metaKey;
  if (document.querySelector("dialog[open]")) return;
  if (ctrl && ["s", "o", "p"].includes(key)) {
    ev.preventDefault();
    return key === "s" ? download() : key === "o" ? $("#file").click() : window.print();
  }
  if (tag === "INPUT" || tag === "SELECT") {
    if (key === "escape") ev.target.blur();
    else if (ev.target.id === "chord" || ev.target.id === "lyric") textKeys(ev);
    else if (key === "enter") ev.target.blur();
    return;
  }
  if (ctrl) {
    const cmd = { z: ev.shiftKey ? "redo" : "undo", y: "redo", c: "copy", x: "cut", v: "paste", a: "select_all" }[key];
    if (cmd) {
      ev.preventDefault();
      edit(cmd);
    }
    return;
  }
  if (ev.altKey) return;
  // Espacio y Enter sobre un botón enfocado ya lo activan.
  if ((key === " " || key === "enter") && (tag === "BUTTON" || tag === "SUMMARY")) return;
  if (key === " ") {
    ev.preventDefault();
    return play();
  }
  if (key === "arrowup" || key === "arrowdown") {
    ev.preventDefault();
    return edit("move", { steps: (key === "arrowup" ? 1 : -1) * (ev.shiftKey ? 7 : 1) });
  }
  if (key === "arrowleft" || key === "arrowright") {
    ev.preventDefault();
    return edit("cursor", { delta: key === "arrowleft" ? -1 : 1, extend: ev.shiftKey });
  }
  if (key === "k" || key === "l") {
    ev.preventDefault();
    return focusText(key === "k" ? "chord" : "lyric");
  }
  if (key === "?") return $("#help").showModal();
  if (KEYS[key]) {
    ev.preventDefault();
    edit(...KEYS[key]);
  }
}

function icon(dur) {
  const head = { 1: "noteheadWhole", 2: "noteheadHalf" }[dur] ?? "noteheadBlack";
  let s = `<use href="#g-${head}" x="0" y="0"/>`;
  if (dur > 1) s += `<path d="M1.12 0V-3.5" stroke="currentColor" stroke-width=".14"/>`;
  if (dur >= 8) s += `<use href="#g-flag${dur}thUp" x="1.06" y="-3.5"/>`;
  return `<svg viewBox="-.4 -4 3 5" aria-hidden="true">${s}</svg>`;
}

function setup() {
  Object.entries(DURS).forEach(([dur, name], i) => {
    const b = $("#durations").appendChild(document.createElement("button"));
    b.dataset.dur = dur;
    b.title = `${name} (${i + 1})`;
    b.setAttribute("aria-label", name);
    b.innerHTML = icon(+dur);
    b.onclick = () => edit("duration", { dur: +dur });
  });
  NAMES.forEach((name, step) => {
    const b = $("#notes").appendChild(document.createElement("button"));
    b.textContent = name;
    b.title = `${name} (${"CDEFGAB"[step]})`;
    b.onclick = () => edit("note", { step });
  });
  const keys = ["Do♭", "Sol♭", "Re♭", "La♭", "Mi♭", "Si♭", "Fa", "Do", "Sol", "Re", "La", "Mi", "Si", "Fa♯", "Do♯"];
  keys.forEach((name, i) => {
    const n = i - 7;
    $("#key").add(new Option(n ? `${name} mayor (${Math.abs(n)}${n > 0 ? "♯" : "♭"})` : "Do mayor", n));
  });
  for (const t of ["4/4", "3/4", "2/4", "2/2", "3/8", "6/8", "9/8", "12/8", "5/4"]) $("#time").add(new Option(t));

  const simple = { dot: "dot", rest: "rest", tie: "tie", triplet: "triplet", undo: "undo", redo: "redo",
    };
  for (const [id, cmd] of Object.entries(simple)) $("#" + id).onclick = () => edit(cmd);
  for (const b of document.querySelectorAll("[data-acc]")) b.onclick = () => edit("accidental", { alter: +b.dataset.acc });
  // Los botones no roban el foco: el teclado sigue escribiendo notas.
  document.addEventListener("mousedown", (ev) => !ev.target.closest("dialog") && ev.target.closest("button, summary") && ev.preventDefault());
  for (const b of document.querySelectorAll("[data-cmd]")) b.onclick = () => edit(b.dataset.cmd);

  const panel = $("#panel");
  const showPanel = (on) => {
    panel.hidden = !on;
    $("#settings").setAttribute("aria-expanded", on);
  };
  $("#settings").onclick = () => showPanel(panel.hidden);
  document.addEventListener("pointerdown", (ev) => !ev.target.closest("#panel, #settings") && showPanel(false));
  addEventListener("keydown", (ev) => ev.key === "Escape" && showPanel(false));

  const theme = (value) => {
    if (value === "auto") delete document.documentElement.dataset.theme;
    else document.documentElement.dataset.theme = value;
    localStorage.setItem(STORE + ".theme", value);
  };
  $("#theme").value = localStorage.getItem(STORE + ".theme") || "auto";
  theme($("#theme").value);
  $("#theme").onchange = (ev) => theme(ev.target.value);

  $("#main").addEventListener("scroll", placePop, { passive: true });
  $("#main").addEventListener("wheel", (ev) => {
    if (!ev.ctrlKey) return;
    ev.preventDefault();
    setZoom(zoom * (ev.deltaY < 0 ? 1.1 : 1 / 1.1));
  }, { passive: false });

  for (const field of ["title", "composer", "chord", "lyric"]) {
    $("#" + field).oninput = (ev) => {
      edit("text", { field, value: ev.target.value });
      if (field === "lyric" && ev.target.value.endsWith("-")) step(1);
    };
  }
  $("#clef").onchange = (ev) => meta({ clef: ev.target.value });
  $("#key").onchange = (ev) => meta({ key: +ev.target.value });
  $("#time").onchange = (ev) => {
    const [beats, beat_unit] = ev.target.value.split("/").map(Number);
    meta({ beats, beat_unit });
  };
  $("#tempo").onchange = (ev) => meta({ tempo: Math.min(300, Math.max(30, Math.round(+ev.target.value) || 90)) });
  for (const el of document.querySelectorAll("#panel select")) el.addEventListener("change", () => el.blur());

  $("#paper").value = paper;
  $("#paper").onchange = (ev) => {
    paper = ev.target.value;
    localStorage.setItem(STORE + ".paper", paper);
    edit("render");
  };
  $("#sound").checked = sound;
  $("#sound").onchange = (ev) => {
    sound = ev.target.checked;
    localStorage.setItem(STORE + ".sound", sound ? "on" : "off");
    ev.target.blur();
  };
  $("#blank").addEventListener("click", () => ($("#blank-dialog").returnValue = ""));
  $("#play").onclick = play;
  $("#print").onclick = () => window.print();
  $("#zoom-in").onclick = () => setZoom(zoom * 1.15);
  $("#zoom-out").onclick = () => setZoom(zoom / 1.15);
  $("#new").onclick = () => {
    edit("new");
    toast("Partitura nueva. Con Ctrl+Z recuperás la anterior.");
  };
  $("#open").onclick = () => $("#file").click();
  $("#file").onchange = (ev) => {
    openFile(ev.target.files[0]);
    ev.target.value = "";
  };
  $("#save").onclick = download;
  $("#help-open").onclick = () => $("#help").showModal();
  $("#blank").onclick = () => $("#blank-dialog").showModal();
  $("#blank-dialog").addEventListener("close", () => $("#blank-dialog").returnValue === "print" && printBlank());
  document.addEventListener("click", (ev) => {
    const menu = $("#menu");
    if (menu.open && (!menu.contains(ev.target) || ev.target.closest("button"))) menu.open = false;
  });

  $("#pages").addEventListener("click", click);
  $("#pages").addEventListener("pointermove", ghost);
  $("#pages").addEventListener("pointerleave", () => {
    document.querySelector(".ghost")?.remove();
    status(describe());
  });
  addEventListener("keydown", keydown);
  addEventListener("resize", sizePages);
  addEventListener("pagehide", flush);
}

async function main() {
  const bytes = Uint8Array.from(atob(WASM), (c) => c.charCodeAt(0));
  wasm = (await WebAssembly.instantiate(bytes)).instance.exports;
  $("#defs defs").innerHTML = call({ op: "glyphs" }).defs;
  setup();
  let score;
  try { score = JSON.parse(localStorage.getItem(STORE)); } catch { /* autoguardado dañado */ }
  if (!score || !edit("load", { score, fresh: true })) edit("render");
  document.body.dataset.ready = "1";
}

main().catch((err) => {
  console.error(err);
  $("#hint").textContent = "No se pudo iniciar. Probá con una versión actual de Firefox, Chrome o Edge.";
});
