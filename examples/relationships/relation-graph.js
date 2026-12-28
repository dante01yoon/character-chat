// <relation-graph>: how the people of a story stand with the player, turn by turn. One file, no libraries. See README.md next to it.
//   graph.session = session   the object the engine sends. Set it again after `done` and `session`, and after a rewind
//   graph.turn = 3            the turn to show. `turnchange` fires when the reader moves it
const WORDS = {
  en: { me: "You", turn: (n, of) => `Turn ${n} of ${of}`, at: n => `Turn ${n}`, graph: (n, t) => `You and ${n} people, after turn ${t}`, back: "Previous turn", next: "Next turn", slide: "Turn", play: "Play from the start", stop: "Stop", said: "You wrote", bond: "Between you", view: "View of you", fresh: "New", moved: "Changed", was: "before", now: "now", none: "No bond or view changed in this turn.", empty: "Nobody's view of you is on record yet.", here: "here this turn", steps: "turn by turn", shared: "Dotted lines join people who were there together in at least two turns. The engine doesn't record what they are to each other." },
  ko: { me: "나", turn: (n, of) => `${of}턴 중 ${n}턴`, at: n => `${n}턴`, graph: (n, t) => `${t}턴이 끝난 뒤 나와 ${n}명의 사이`, back: "이전 턴", next: "다음 턴", slide: "턴", play: "처음부터 재생", stop: "멈춤", said: "내가 쓴 글", bond: "둘 사이", view: "나를 보는 눈", fresh: "처음 적힘", moved: "바뀜", was: "이전", now: "지금", none: "이 턴에는 바뀐 사이가 없습니다.", empty: "아직 적힌 사람이 없습니다.", here: "이 턴에 함께 있음", steps: "턴마다 바뀐 사이", shared: "점선은 두 턴 이상 같은 자리에 있던 사람끼리 이은 것입니다. 그 둘이 어떤 사이인지는 엔진이 적지 않습니다." },
  zh: { me: "我", turn: (n, of) => `第 ${n} 回合，共 ${of} 回合`, at: n => `第 ${n} 回合`, graph: (n, t) => `第 ${t} 回合之后，我和 ${n} 个人的关系`, back: "上一回合", next: "下一回合", slide: "回合", play: "从头播放", stop: "停止", said: "我写的话", bond: "两人的关系", view: "怎么看我", fresh: "首次记录", moved: "有变化", was: "之前", now: "现在", none: "这一回合没有关系或看法发生变化。", empty: "还没有记录。", here: "这一回合在场", steps: "逐回合的变化", shared: "虚线连接至少在两个回合里同时在场的人。他们彼此是什么关系，引擎并不记录。" },
  ja: { me: "あなた", turn: (n, of) => `全${of}ターン中 ${n}ターン目`, at: n => `${n}ターン目`, graph: (n, t) => `${t}ターン目が終わったあとの、あなたと${n}人の関係`, back: "前のターン", next: "次のターン", slide: "ターン", play: "最初から再生", stop: "止める", said: "あなたが書いた文", bond: "二人の間柄", view: "あなたへの見方", fresh: "初めての記録", moved: "変化", was: "前", now: "今", none: "このターンで変わった間柄や見方はありません。", empty: "まだ記録がありません。", here: "このターンにその場にいた", steps: "ターンごとの変化", shared: "点線は、二つ以上のターンで同じ場にいた人どうしを結びます。その二人がどんな間柄かは、エンジンは記録しません。" },
};
const CSS = `
:host { display: block; --ink: var(--graph-ink, light-dark(#241f18, #ece5d8)); --dim: var(--graph-dim, light-dark(#655d50, #a9a397)); --paper: var(--graph-paper, light-dark(#fbf8f1, #10161c)); --line: var(--graph-line, light-dark(#cbbfa9, #3b4751)); --hot: var(--graph-accent, light-dark(#a86400, #e09a2b)); --on-hot: var(--graph-on-accent, light-dark(#fff, #1a1206)); color: var(--ink); background: var(--paper); line-height: 1.5; }
* { box-sizing: border-box; margin: 0; }
[hidden] { display: none !important; }
#graph { position: relative; overflow: hidden; }
svg { position: absolute; inset: 0; width: 100%; height: 100%; }
line { stroke: var(--line); stroke-width: 1; }
line.near { stroke: var(--dim); stroke-width: 1.75; }
line.hot { stroke: var(--hot); stroke-width: 4; }
line.shared { stroke: var(--dim); stroke-width: 1.5; stroke-dasharray: 2 5; }
.who { position: absolute; left: 0; top: 0; width: 6rem; margin-left: -3rem; padding: 0; border: 0; background: none; color: var(--dim); font: inherit; font-size: .75rem; line-height: 1.25; text-align: center; cursor: pointer; }
.who > * { display: table; max-width: 100%; margin: 1px auto 0; padding: 0 3px; border-radius: 3px; background: var(--paper); overflow-wrap: anywhere; }
.who .face { display: grid; place-items: center; width: 14px; height: 14px; margin: 0 auto; padding: 0; border: 2px solid var(--dim); border-radius: 50%; overflow: hidden; font-size: 0; transition: width .4s, height .4s; }
.who img { width: 100%; height: 100%; object-fit: cover; object-position: 50% 15%; opacity: 0; }
.who:not(.near) .name { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; display: block; width: fit-content; max-width: 84px; }
.near .name, .near .bond { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; width: fit-content; overflow: hidden; }
.near .bond { -webkit-line-clamp: 3; }
.near { z-index: 1; color: var(--ink); font-size: .8125rem; }
.near .face { width: 60px; height: 60px; font-size: 1.375rem; font-weight: 600; }
.near img { opacity: 1; }
.near .name { font-weight: 650; }
.hot .face { border: 4px solid var(--hot); }
.who .tag { position: relative; z-index: 1; margin-top: -10px; padding: 0 6px; border-radius: 9px; background: var(--hot); color: var(--on-hot); font-size: .6875rem; font-weight: 650; }
.who:not(.near) .bond, .who .tag:empty { display: none; }
.who[aria-pressed=true] .name { text-decoration: underline; text-decoration-thickness: 2px; text-underline-offset: 3px; }
.who:hover .face { border-color: var(--hot); }
:focus-visible { outline: 3px solid var(--hot); outline-offset: 2px; }
#me { position: absolute; left: 0; top: 0; display: grid; place-items: center; min-width: 52px; height: 52px; padding: 0 8px; border-radius: 26px; background: var(--ink); color: var(--paper); font-weight: 650; font-size: .9375rem; }
#bar { display: grid; grid-template-columns: auto 1fr auto; gap: .5rem; align-items: center; margin-block: .75rem .25rem; }
#bar input { width: 100%; min-width: 0; height: 2.75rem; margin: 0; accent-color: var(--hot); }
#bar button, #play { min-width: 2.75rem; min-height: 2.75rem; padding: 0 .75rem; border: 1px solid var(--dim); border-radius: 6px; background: none; color: inherit; font: inherit; cursor: pointer; }
#bar button:disabled { opacity: .4; cursor: default; }
#head { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: .5rem 1rem; }
#head b { font-size: 1.125rem; } #head span, #say, #shared, dt { color: var(--dim); }
#say { margin-block: .5rem .75rem; } #say q { color: var(--ink); quotes: none; }
ul, ol { padding: 0; list-style: none; }
#changes > li { margin-bottom: .75rem; padding-left: .75rem; border-left: 4px solid var(--hot); }
dl { display: grid; grid-template-columns: auto 1fr; gap: 0 .75rem; }
.old { color: var(--dim); text-decoration: line-through; } .new { font-weight: 600; }
#one { margin-top: 1rem; padding-top: .75rem; border-top: 1px solid var(--line); } #one li { margin-top: .5rem; }
#shared { margin-top: 1rem; font-size: .8125rem; }
.sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
:host(:lang(ko)) { word-break: keep-all; overflow-wrap: anywhere; }
@media (prefers-reduced-motion: reduce) { .face { transition: none !important; } }
`;
/** Text goes in as text, never as HTML: names and views come from a model. */
const el = (tag, props = {}, ...kids) => { const x = Object.assign(document.createElement(tag), props); x.append(...kids); return x; };
const pair = (a, b) => JSON.stringify([a, b].sort());

/** Everything known after turn n, worked out from the first turn each time, as the engine does. So a rewind needs no code of its own. */
export function standing(turns, n) {
  const ties = new Map(), shared = new Map();
  let was = new Map();
  for (const t of turns.slice(0, n)) {
    was = new Map();
    for (const x of t.ties ?? []) { was.set(x.who, ties.get(x.who)); ties.set(x.who, x); }
    const here = [...ties.keys()].filter(who => t.present?.some(p => p.name === who));
    here.forEach((a, i) => here.slice(i + 1).forEach(b => shared.set(pair(a, b), (shared.get(pair(a, b)) ?? 0) + 1)));
  }
  const here = turns[n - 1]?.present ?? [];
  const near = [...ties.keys()].filter(who => was.has(who) || here.some(p => p.name === who));
  return { ties, was, shared, near, far: [...ties.keys()].filter(who => !near.includes(who)), here };
}

/** People in the scene or changed this turn sit in a ring around the player. Everyone else stands in rows above and below, so forty names still have room. */
export function layout(near, far, width) {
  const at = new Map(), cell = 92, row = 40, cols = Math.max(1, Math.floor(width / cell)), rows = Math.ceil(far.length / cols), above = Math.ceil(rows / 2);
  const rx = Math.max(60, Math.min(width / 2 - 52, 250)), cx = width / 2;
  // equal steps along the edge, not equal angles, or the people at the ends of a long oval would overlap
  const ring = ry => {
    const dots = Array.from({ length: 361 }, (_, i) => { const a = i / 180 * Math.PI - Math.PI / 2; return [Math.cos(a) * rx, Math.sin(a) * ry]; }), run = [0];
    dots.slice(1).forEach((p, i) => run.push(run[i] + Math.hypot(p[0] - dots[i][0], p[1] - dots[i][1])));
    return near.map((_, i) => dots[run.findIndex(x => x >= (i + (near.length % 2 ? 0 : .5)) / near.length * run.at(-1))]);
  };
  const close = (a, b, w, h) => Math.abs(a[0] - b[0]) < w && Math.abs(a[1] - b[1]) < h;
  let ry = near.length ? 72 : 32, spots = near.length < 3 ? near.map((_, i) => [near.length < 2 ? Math.min(rx, 130) : (i * 2 - 1) * Math.min(rx, 150), 0]) : null;
  while (!spots) { spots = ring(ry); if (spots.some((p, i) => close(p, [0, 0], 78, 100) || spots.some((q, k) => k > i && close(p, q, 98, 142)))) { spots = null; ry += 8; } }
  const cy = above * row + ry + 72;
  near.forEach((who, i) => at.set(who, [cx + spots[i][0], cy + spots[i][1] - 36])); // the name hangs under the face, so the pair is centred on the edge
  const low = cy + ry + (near.length ? 74 : 32);
  far.forEach((who, i) => {
    const r = Math.floor(i / cols), left = Math.min(cols, far.length - r * cols), x = cx + (i % cols - (left - 1) / 2) * (width / cols);
    at.set(who, [x, r < above ? 12 + r * row : low + 12 + (r - above) * row]);
  });
  return { at, me: [cx, cy], height: low + (rows - above) * row };
}

const shell = `<style>${CSS}</style><div id="graph" role="group"><svg aria-hidden="true"></svg><span id="me"></span></div><div id="bar"><button id="back" type="button">‹</button><input id="slide" type="range" min="1"><button id="next" type="button">›</button></div>
<div id="head"><div><b id="turn"></b> <span id="clock"></span></div><button id="play" type="button"></button></div><p id="say"></p><div aria-live="polite"><p id="none"></p><ul id="changes"></ul></div><section id="one" hidden></section><p id="shared"></p>`;

class RelationGraph extends HTMLElement {
  #s = { turns: [], cast: [] }; #n = 0; #one = null; #nodes = new Map(); #lines = new Map(); #pos = new Map(); #frame = 0; #timer = 0; #focus = null; #width = 0; #told = "";
  constructor() {
    super();
    this.attachShadow({ mode: "open" }).innerHTML = shell;
    const $ = this.$ = id => this.shadowRoot.getElementById(id);
    $("slide").oninput = e => this.#move(+e.target.value);
    $("back").onclick = () => this.#move(this.#n - 1);
    $("next").onclick = () => this.#move(this.#n + 1);
    $("play").onclick = () => {
      if (this.#timer) return this.#stop();
      this.#go(1);
      this.#timer = setInterval(() => this.#n < this.#s.turns.length ? this.#go(this.#n + 1) : this.#stop(), 2500);
      this.#draw();
    };
    // one stop for the Tab key, then the arrow keys walk from person to person
    $("graph").onkeydown = e => {
      const all = [...this.#nodes.values()], step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key], i = all.indexOf(this.shadowRoot.activeElement);
      const to = step ? all[(i + step + all.length) % all.length] : { Home: all[0], End: all.at(-1) }[e.key];
      if (e.key === "Escape" && this.#one) { this.#one = null; this.#draw(); }
      if (to) { e.preventDefault(); to.focus(); }
    };
    new ResizeObserver(() => { if (this.clientWidth !== this.#width) this.#draw(false); }).observe(this);
  }
  disconnectedCallback() { this.#stop(); }

  get session() { return this.#s; }
  set session(s) {
    const old = this.#s, last = this.#n === old.turns.length || s?.id !== old.id; // someone reading an old turn is left there
    this.#s = s ?? { turns: [], cast: [] };
    if (s?.id !== old.id) this.#one = null;
    this.#n = last ? this.#s.turns.length : Math.min(this.#n, this.#s.turns.length);
    this.#draw();
  }
  get turn() { return this.#n; }
  set turn(n) { this.#n = Math.max(Math.min(1, this.#s.turns.length), Math.min(this.#s.turns.length, Math.round(n) || 0)); this.#draw(); }

  #stop() { clearInterval(this.#timer); this.#timer = 0; this.#draw(); }
  #move(n) { if (this.#timer) this.#stop(); this.#go(n); }
  #go(n) { this.turn = n; this.dispatchEvent(new CustomEvent("turnchange", { detail: { turn: this.#n } })); }

  #face(who) {
    const { cast = [], extras = {} } = this.#s, extra = Object.keys(extras).filter(x => who.includes(x)).sort((a, b) => b.length - a.length)[0];
    return cast.find(c => c.name === who)?.portrait ?? extras[extra];
  }
  #node(who) {
    const face = el("span", { className: "face" }, [...who][0]), src = this.#face(who);
    if (src) { const img = el("img", { alt: "", src, onload: () => face.replaceChildren(img) }); }
    const b = el("button", { type: "button", className: "who", onclick: () => { this.#one = this.#one === who ? null : who; this.#draw(); }, onfocus: () => { this.#focus = who; for (const [x, node] of this.#nodes) node.tabIndex = x === who ? 0 : -1; } }, face, el("span", { className: "tag" }), el("span", { className: "name", textContent: who }), el("span", { className: "bond" }));
    this.$("graph").append(b);
    return b;
  }
  #line(key, kind) {
    const l = document.createElementNS("http://www.w3.org/2000/svg", "line");
    l.dataset.kind = kind;
    kind ? this.shadowRoot.querySelector("svg").prepend(l) : this.shadowRoot.querySelector("svg").append(l);
    this.#lines.set(key, l);
    return l;
  }
  #draw(smooth = true) {
    const $ = this.$, s = this.#s, n = this.#n, w = WORDS[s.lang] ?? WORDS.en, turn = s.turns[n - 1], width = this.#width = this.clientWidth;
    if (!width) return;
    const { ties, was, shared, near, far, here } = standing(s.turns, n), plan = layout(near, far, width);
    if (!ties.has(this.#one)) this.#one = null;
    const tag = who => was.has(who) ? was.get(who) ? w.moved : w.fresh : "";

    for (const [who, node] of this.#nodes) if (!ties.has(who)) { node.remove(); this.#nodes.delete(who); this.#pos.delete(who); }
    const goal = new Map(), wanted = new Set();
    $("me").textContent = w.me;
    goal.set("", plan.me);
    const tab = ties.has(this.#focus) ? this.#focus : [...ties.keys()][0];
    for (const [who, tie] of ties) {
      const node = this.#nodes.get(who) ?? this.#nodes.set(who, this.#node(who)).get(who), kind = (near.includes(who) ? " near" : "") + (was.has(who) ? " hot" : "");
      node.className = "who" + kind;
      node.children[1].textContent = tag(who);
      node.children[3].textContent = tie.bond || tie.text;
      node.tabIndex = who === tab ? 0 : -1;
      node.setAttribute("aria-pressed", who === this.#one);
      node.setAttribute("aria-label", [who, tag(who), tie.bond && `${w.bond}: ${tie.bond}`, tie.text && `${w.view}: ${tie.text}`, here.some(p => p.name === who) && w.here].filter(Boolean).join(". "));
      goal.set(who, plan.at.get(who));
      (this.#lines.get(who) ?? this.#line(who, "")).setAttribute("class", kind.trim());
      wanted.add(who);
    }
    for (const [key, times] of shared) if (times > 1 && JSON.parse(key).every(x => near.includes(x))) { (this.#lines.get(key) ?? this.#line(key, "shared")).setAttribute("class", "shared"); wanted.add(key); }
    for (const [key, l] of this.#lines) if (!wanted.has(key)) { l.remove(); this.#lines.delete(key); }
    $("graph").style.height = `${plan.height}px`;
    $("graph").setAttribute("aria-label", w.graph(ties.size, n));
    this.#glide(goal, smooth);

    $("bar").hidden = $("play").hidden = s.turns.length < 2;
    Object.assign($("slide"), { max: Math.max(1, s.turns.length), value: n });
    $("slide").setAttribute("aria-label", w.slide); $("slide").setAttribute("aria-valuetext", w.turn(n, s.turns.length));
    for (const [id, off] of [["back", n <= 1], ["next", n >= s.turns.length]]) { $(id).disabled = off; $(id).setAttribute("aria-label", w[id]); }
    $("play").textContent = this.#timer ? w.stop : w.play;
    $("turn").textContent = n ? w.turn(n, s.turns.length) : ""; $("clock").textContent = turn?.clock ?? "";
    $("say").replaceChildren(...turn ? [`${w.said}: `, el("q", { textContent: turn.player })] : []);
    const step = (name, a, b) => b || a ? [el("dt", { textContent: name }), el("dd", {}, ...a && a !== b ? [el("span", { className: "sr", textContent: `${w.was}: ` }), el("span", { className: "old", textContent: a }), el("span", { ariaHidden: "true", textContent: " → " }), el("span", { className: "sr", textContent: `, ${w.now}: ` })] : [], el("span", { className: a === b ? "" : "new", textContent: b }))] : [];
    const row = (title, old, now) => el("li", {}, el("b", { textContent: title }), el("dl", {}, ...step(w.bond, old?.bond, now.bond), ...step(w.view, old?.text, now.text)));
    const told = JSON.stringify([n, ...[...was].map(([who, old]) => [who, old, ties.get(who)])]);
    if (told !== this.#told) { // a screen reader hears this part again whenever it is touched
      this.#told = told;
      $("none").textContent = ties.size ? was.size ? "" : w.none : w.empty;
      $("changes").replaceChildren(...[...was].map(([who, old]) => row(`${who} · ${tag(who)}`, old, ties.get(who))));
    }
    $("one").hidden = !this.#one;
    if (this.#one) {
      let old; const rows = s.turns.slice(0, n).flatMap((t, i) => (t.ties ?? []).filter(x => x.who === this.#one).map(x => { const r = row(w.at(i + 1), old, x); old = x; return r; }));
      $("one").replaceChildren(el("b", { textContent: `${this.#one}, ${w.steps}` }), el("ol", {}, ...rows));
    }
    $("shared").textContent = [...wanted].some(k => shared.has(k)) ? w.shared : "";
  }
  /** Moves people and their lines together. */
  #glide(goal, smooth) {
    cancelAnimationFrame(this.#frame);
    const from = new Map(this.#pos), start = performance.now(), still = !smooth || !from.size || matchMedia("(prefers-reduced-motion: reduce)").matches;
    const frame = now => {
      const k = still ? 1 : Math.min(1, (now - start) / 450), e = 1 - (1 - k) ** 3;
      for (const [who, to] of goal) { const a = from.get(who) ?? goal.get(""); this.#pos.set(who, [a[0] + (to[0] - a[0]) * e, a[1] + (to[1] - a[1]) * e]); }
      const [x, y] = this.#pos.get("");
      this.$("me").style.transform = `translate(${x}px, ${y}px) translate(-50%, -50%)`;
      for (const [who, node] of this.#nodes) { const p = this.#pos.get(who); node.style.transform = `translate(${p[0]}px, ${p[1] - (node.classList.contains("near") ? 30 : 7)}px)`; }
      for (const [key, l] of this.#lines) {
        const [a, b] = l.dataset.kind ? JSON.parse(key).map(x => this.#pos.get(x)) : [[x, y], this.#pos.get(key)];
        l.setAttribute("x1", a[0]); l.setAttribute("y1", a[1]); l.setAttribute("x2", b[0]); l.setAttribute("y2", b[1]);
      }
      if (k < 1) this.#frame = requestAnimationFrame(frame);
    };
    still ? frame(start) : this.#frame = requestAnimationFrame(frame);
  }
}
customElements.get("relation-graph") ?? customElements.define("relation-graph", RelationGraph);
