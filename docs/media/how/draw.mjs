// Draws the pictures of docs/HOW.md, one light and one dark SVG each. No packages.
//   node docs/media/how/draw.mjs                      English, next to this file
//   node docs/media/how/draw.mjs <folder> en ko zh    named <picture>-<language>-<light|dark>.svg, for storyajar.com
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";

const LANGS = ["en", "ko", "zh", "ja"], W = 360, M = 16; // as wide as a phone, so the letters keep their size there
const COLOURS = {
  light: { card: "#fbf8f1", edge: "#d9cfbc", ink: "#241f18", dim: "#5f574b", line: "#8b8272", model: "#f8e3b8", modelEdge: "#a86400", code: "#dbe8ec", codeEdge: "#35687a", you: "#241f18", youInk: "#fbf8f1", hot: "#a86400", faint: "#e6dece" },
  dark: { card: "#141b22", edge: "#2f3a44", ink: "#ece5d8", dim: "#aca598", line: "#7d8890", model: "#3d2b0c", modelEdge: "#e09a2b", code: "#17323c", codeEdge: "#6fb0c4", you: "#ece5d8", youInk: "#141b22", hot: "#e8a73e", faint: "#26303a" },
};
let L = 0, C = COLOURS.light, out = [];
/** The same words in English, Korean, Chinese and Japanese. */
const t = (...xs) => xs[L];
const esc = x => x.replace(/[&<>]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]);
const wide = x => [...x].reduce((n, c) => n + (/[\u1100-\u11ff\u3000-\u9fff\uac00-\ud7af\uff00-\uffef]/.test(c) ? 1 : c === " " ? .29 : /[iljtfr.,:;'|!()]/.test(c) ? .34 : /[mwMW]/.test(c) ? .86 : /[A-Z]/.test(c) ? .68 : .56), 0);
function rows(text, size, room) {
  const lines = [""], spaced = L < 2, bits = spaced ? text.split(/(?<= )/) : text.match(/[A-Za-z0-9_'%]+ ?|[^A-Za-z0-9_'%]/g) ?? [];
  for (const b of bits) {
    if (wide((lines.at(-1) + b).trimEnd()) * size > room && lines.at(-1) && !/^[，。、：；！？」』）,.:;!?)]/.test(b)) lines.push("");
    lines[lines.length - 1] += b;
  }
  // Chinese and Japanese break anywhere, so a line of one or two letters can be left over. A narrower text shares them out
  if (!spaced && lines.length > 1 && lines.at(-1).length < 4) { const even = rows(text, size, room - size); if (even.length === lines.length) return even; }
  return lines.map(x => x.trim());
}
/** Writes text and gives back the y under it. */
function say(x, y, text, { size = 13, bold = false, fill = C.ink, room = W - x - M, anchor = "start", strike = false } = {}) {
  const xs = rows(text, size, room), step = Math.round(size * 1.35);
  xs.forEach((r, i) => out.push(`<text x="${x}" y="${y + size + i * step}" font-size="${size}" fill="${fill}"${bold ? ' font-weight="700"' : ""}${anchor === "start" ? "" : ` text-anchor="${anchor}"`}${strike ? ' text-decoration="line-through"' : ""}>${esc(r)}</text>`));
  return y + xs.length * step;
}
const rect = (x, y, w, h, fill, edge = "none", more = "") => out.push(`<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${h < 20 ? 2 : 7}" fill="${fill}" stroke="${edge}" stroke-width="1.5" ${more}/>`);
const path = (d, colour = C.line, more = "") => out.push(`<path d="${d}" fill="none" stroke="${colour}" ${more.includes("stroke-width") ? "" : 'stroke-width="2" '}${more}/>`);
function arrow(x1, y1, x2, y2, colour = C.line, more = "") {
  const a = Math.atan2(y2 - y1, x2 - x1), p = (k, r) => `${(x2 - r * Math.cos(a + k)).toFixed(1)} ${(y2 - r * Math.sin(a + k)).toFixed(1)}`;
  path(`M${x1} ${y1}L${p(0, 6)}`, colour, more);
  out.push(`<path d="M${x2} ${y2}L${p(.45, 10)}L${p(-.45, 10)}Z" fill="${colour}"/>`);
}
const MODEL = () => t("model", "모델", "模型", "モデル"), CODE = () => t("code", "코드", "代码", "コード");
/** A box with a title and a line under it. Its kind is written in the corner, never told by colour alone. Gives back the y under it. */
function box(kind, x, y, w, title, sub = "") {
  const [fill, edge, ink] = { model: [C.model, C.modelEdge, C.ink], code: [C.code, C.codeEdge, C.ink], you: [C.you, C.you, C.youInk], plain: [C.card, C.line, C.ink], gone: [C.card, C.line, C.ink] }[kind];
  const at = out.length, name = { model: MODEL(), code: CODE() }[kind] ?? "", side = name ? wide(name) * 11 + 10 : 0;
  let end = say(x + 11, y + 9, title, { size: 14.5, bold: true, fill: ink, room: w - 22 - side });
  if (side) say(x + w - 10, y + 10, name, { size: 11, bold: true, fill: edge, anchor: "end", room: side });
  if (sub) end = say(x + 11, end + 2, sub, { size: 12.5, fill: kind === "you" ? ink : C.ink, room: w - 22 });
  const body = out.splice(at);
  rect(x, y, w, end + 9 - y, fill, edge, kind === "gone" ? 'stroke-dasharray="5 4"' : "");
  out.push(...body);
  return end + 9;
}
const full = (kind, y, title, sub) => box(kind, M, y, W - 2 * M, title, sub);
const down = (y, h = 18) => { arrow(W / 2, y + 2, W / 2, y + h); return y + h + 1; };

const PICTURES = {
  turn: { alt: () => t("One turn from top to bottom. You write. A model judges, code applies the rules, code puts together what this speaker may know, and a model writes the words, which you read as they come. Code saves the turn. Then up to three model calls run at once: a reread, a clerk and suggestions.", "한 턴이 위에서 아래로 흐른다. 내가 글을 쓰면 모델이 읽어 판단하고, 코드가 규칙을 적용하고, 코드가 이번에 말할 인물이 알아도 되는 것만 모으고, 모델이 대답을 쓴다. 나는 쓰이는 대로 읽는다. 코드가 턴을 저장한 뒤 다시 읽기, 서기, 다음 행동 제안까지 모델 호출이 셋까지 함께 돈다.", "一个回合自上而下。你写下一句话，模型判断，代码执行规则，代码备好这位说话者可以知道的内容，模型写出回答，写出来的部分你马上就能读到。代码保存回合，随后最多三次模型调用同时进行：重读、书记和行动建议。", "一ターンの流れを上から下へ示す。あなたが書くと、モデルが判断し、コードがルールを当てはめ、コードが話し手の知ってよいことだけを集め、モデルが返事を書く。あなたは書かれるそばから読む。コードがターンを保存したあと、読み直し、書記、次の行動の提案という最大三つのモデル呼び出しが同時に動く。"),
    draw(y) {
      y = full("you", y, t("You write", "내가 쓴다", "你写下一句话", "あなたが書く"));
      y = down(y); y = full("model", y, t("Judge", "심판", "裁判", "審判"), t("Reads the secrets in play and writes no story. Says who hears you, what was tried and what may be told.", "지금까지의 비밀을 모두 읽지만 이야기는 쓰지 않는다. 누가 듣는지, 무엇을 시도했는지, 무엇을 말해도 되는지 고른다.", "读得到目前的所有秘密，但不写故事。判断谁听见了、你尝试了什么、哪些可以说出口。", "ここまでの秘密をすべて読むが、物語は書かない。誰が聞くか、何を試みたか、何を話してよいかを選ぶ。"));
      y = down(y); y = full("code", y, t("Rules", "규칙", "规则", "ルール"), t("Drops what isn't allowed, rolls the dice, moves beliefs one step.", "안 되는 것은 버리고, 주사위를 굴리고, 믿음을 한 걸음만 움직인다.", "丢掉不合规则的，掷骰子，让信念只动一步。", "許されないものを捨て、サイコロを振り、信念を一歩だけ動かす。"));
      y = down(y); y = full("code", y, t("This speaker's prompt", "이번 인물의 프롬프트", "这位说话者的提示词", "この話し手のプロンプト"), t("Only what they may know, cut to fit the budget.", "알아도 되는 것만 골라 예산에 맞게 담는다.", "只放他可以知道的，并压到预算以内。", "知ってよいことだけを、予算に収めて入れる。"));
      y += 12; path(`M${M} ${y}H${W - M}`, C.hot, 'stroke-dasharray="6 4"');
      y = say(W / 2, y + 5, t("You are reading from here on", "여기서부터 읽을 수 있다", "从这里开始你就能读到", "ここから読める"), { bold: true, fill: C.hot, anchor: "middle", room: W - 40 }) + 5;
      y = full("model", y, t("Actor or narrator", "인물 또는 내레이터", "角色或旁白", "人物または語り手"), t("Writes the words. One call for each speaker.", "대답을 쓴다. 말하는 이마다 한 번씩 부른다.", "写出回答。每位说话者调用一次。", "返事を書く。話し手ごとに一回呼ぶ。"));
      y = down(y); y = full("code", y, t("Turn saved", "턴 저장", "保存回合", "ターンを保存"));
      const top = y, w = (W - 2 * M - 16) / 3, s = [[t("Reread", "다시 읽기", "重读", "読み直し"), t("What was really said?", "정말 무엇을 말했나?", "实际说了什么？", "本当に何を言ったか")], [t("Clerk", "서기", "书记", "書記"), t("What to remember, what changed?", "무엇을 기억하고 무엇이 바뀌었나?", "该记住什么？什么变了？", "何を覚え、何が変わったか")], [t("Ideas", "제안", "建议", "提案"), t("What could you do next?", "다음에 무엇을 할 수 있나?", "接下来可以做什么？", "次に何ができるか")]];
      y = top + 62 + Math.max(...s.map(x => rows(x[1], 12, w - 14).length)) * 16;
      s.forEach((x, i) => { const a = M + i * (w + 8); rect(a, top + 22, w, y - top - 22, C.model, C.modelEdge); arrow(W / 2 + (i - 1) * 40, top + 2, a + w / 2, top + 20); say(a + 9, top + 31, x[0], { size: 14, bold: true, room: w - 14 }); say(a + 9, top + 52, x[1], { size: 12, room: w - 14 }); });
      return say(W / 2, y + 6, t("Usually up to three model calls at once, while you read", "읽는 동안 모델 호출이 보통 셋까지 함께 돈다", "你阅读时，通常最多三次模型调用同时进行", "読む間に、ふつう最大三つの呼び出しが動く"), { size: 12.5, fill: C.dim, anchor: "middle", room: W - 20 });
    } },

  memory: { alt: () => t("Two grids of 96 turns. On disk every turn is whole. In the prompt only the newest turns and a few old ones are whole, some old turns are one line in the ledger, and the rest are left out.", "96턴을 나타낸 두 격자. 디스크에는 모든 턴이 원문 그대로 있다. 프롬프트에는 최근 턴과 옛 턴 몇 개만 원문으로 들어가고, 어떤 옛 턴은 장부의 한 줄로만, 나머지는 빠진다.", "两个网格，各代表 96 个回合。硬盘上每个回合都是完整原文。提示词里只有最近的回合和几个旧回合是原文，一些旧回合只剩账本里的一行，其余都没有放进去。", "96ターンを表す二つのマス目。ディスクには全ターンが原文のまま残る。プロンプトには新しいターンと一部の古いターンだけが原文で入り、一部は台帳の一行になり、残りは入らない。"),
    draw(y) {
      const cols = 24, step = (W - 2 * M) / cols, n = 96, line = new Set([2, 5, 6, 11, 14, 19, 23, 25, 30, 33, 38, 41, 46, 47, 52, 55]), old = new Set([9, 28, 44]);
      const grid = (y, of) => { for (let i = 0; i < n; i++) { const x = M + (i % cols) * step + 1.5, a = y + Math.floor(i / cols) * 17, k = of(i); if (k === "full") out.push(`<rect x="${x}" y="${a}" width="${step - 3}" height="13" rx="2" fill="${C.codeEdge}"/>`); else out.push(`<rect x="${x + .5}" y="${a + .5}" width="${step - 4}" height="12" rx="2" fill="none" stroke="${C.edge}"/>`); if (k === "line") out.push(`<rect x="${x}" y="${a + 5}" width="${step - 3}" height="3.5" fill="${C.hot}"/>`); } return y + Math.ceil(n / cols) * 17; };
      y = say(M, y, t("On your disk: every turn, word for word", "디스크: 모든 턴이 원문 그대로", "硬盘上：每个回合，一字不少", "ディスク：全ターンが原文のまま"), { size: 14.5, bold: true }) + 6;
      y = grid(y, () => "full"); y = down(y + 2, 22) + 4;
      y = say(M, y, t("In the prompt this time", "이번 프롬프트에 들어간 것", "这一次放进提示词的", "今回プロンプトに入ったもの"), { size: 14.5, bold: true }) + 6;
      y = grid(y, i => i > 77 || old.has(i) ? "full" : line.has(i) ? "line" : "") + 8;
      for (const [k, text] of [["full", t("whole turn: the newest, and old ones tied to this moment", "턴 원문: 최근 것과 지금 일에 얽힌 옛것", "完整回合：最近的，以及与眼前有关的旧回合", "ターンの原文：最新のものと、今に関わる古いもの")], ["line", t("one line in the ledger", "장부의 한 줄", "账本里的一行", "台帳の一行")], ["", t("not sent. Still on disk", "보내지 않음. 디스크에는 있음", "没有发送，但还在硬盘上", "送らない。ディスクには残る")]]) {
        if (k === "full") rect(M, y + 2, 13, 13, C.codeEdge); else rect(M + .5, y + 2.5, 12, 12, "none", C.line); if (k === "line") out.push(`<rect x="${M}" y="${y + 7}" width="13" height="3.5" fill="${C.hot}"/>`);
        y = say(M + 22, y, text, { size: 12.5 }) + 4;
      }
      return y;
    } },

  budget: { alt: () => t("The budget is filled in three steps. First the newest turns, whole. Second the ledger of older turns, at most 40 percent. When these two pass 85 percent, the oldest whole turns go until 65 percent is left. Third, in what is left, old turns tied to this moment.", "예산을 세 단계로 채운다. 첫째 최근 턴을 원문 그대로. 둘째 옛 턴의 장부, 많아야 40퍼센트. 둘을 합쳐 85퍼센트를 넘으면 65퍼센트가 될 때까지 가장 오래된 원문부터 뺀다. 셋째 남은 자리에 지금 일에 얽힌 옛 턴.", "预算分三步填满。第一步放最近的回合，完整原文。第二步放旧回合的账本，最多四成。两者合计超过 85% 时，从最旧的原文开始拿掉，直到剩下 65%。第三步在剩下的位置放与眼前有关的旧回合。", "予算を三段階で埋める。一、最新のターンを原文のまま。二、古いターンの台帳を多くて四割。二つで八割五分を超えたら、六割五分になるまで古い原文から外す。三、残りに今に関わる古いターン。"),
    draw(y) {
      const top = y, h = [136, 118, 46], x = M + 58, items = [
        [t("1. The newest turns", "1. 최근 턴", "1. 最近的回合", "1. 最新のターン"), t("Whole. When they and the ledger pass 85%, the oldest go until 65% is left. Until then the text only grows at its end.", "원문 그대로. 장부와 합쳐 85%를 넘으면 65%가 될 때까지 오래된 것부터 뺀다. 그때까지 글은 뒤에만 붙는다.", "完整原文。加上账本超过 85% 时，从最旧的拿掉，直到剩 65%。在那之前，文字只在末尾增加。", "原文のまま。台帳と合わせて85%を超えたら、65%になるまで古いものから外す。それまで文は末尾にだけ増える。")],
        [t("2. The ledger", "2. 장부", "2. 账本", "2. 台帳"), t("One-line notes of older turns, at most 40%: bonds, secrets and who you are first, then promises, people, things and events.", "옛 턴의 한 줄 메모, 많아야 40%. 관계, 비밀, 내가 누구인지가 먼저고 약속, 사람, 물건, 사건이 뒤따른다.", "旧回合的一行笔记，最多 40%。先放关系、秘密和你是谁，再放约定、人物、物品和事件。", "古いターンの一行メモ、多くて40%。関係、秘密、あなたが誰かが先で、約束、人物、物、出来事が続く。")],
        [t("3. Old turns that matter now", "3. 지금 필요한 옛 턴", "3. 现在用得上的旧回合", "3. 今必要な古いターン"), ""]];
      items.forEach(([a, b], i) => { rect(x, y, W - x - M, h[i] - 4, C.code, C.codeEdge); const e = say(x + 11, y + 9, a, { size: 14, bold: true, room: W - x - M - 20 }); if (b) say(x + 11, e + 3, b, { size: 12.5, room: W - x - M - 26 }); y += h[i]; });
      for (const [p, a] of [["0%", top], ["85%", top + h[0] + h[1]], ["100%", y]]) { path(`M${x - 12} ${a - 2}H${x - 3}`); out.push(`<text x="${x - 16}" y="${a + 3}" font-size="12.5" text-anchor="end" fill="${C.dim}">${p}</text>`); }
      return say(M, y + 6, t("The budget is 120,000 letters at first, less for a local model. While the record fits in it, all of it is sent and none of this happens.", "예산은 처음에 12만 글자이고, 로컬 모델은 더 적다. 기록이 그 안에 들어가는 동안은 전부 보내고, 이 과정은 일어나지 않는다.", "预算默认是 12 万字符，本地模型更少。只要记录放得下，就全部发送，不会走这几步。", "予算は初め12万文字で、ローカルモデルではもっと少ない。記録が収まるうちは全部送り、この手順は起きない。"), { size: 12.5, fill: C.dim });
    } },

  find: { alt: () => t("Three ways to find an old turn. A model that judges your text names turns from the ledger. Code compares pieces of words. When the ledger itself doesn't fit, a model reads all the old lines. All three give turn numbers, and code gives those turns to a character only if they were there.", "옛 턴을 찾는 세 가지 길. 심판 모델이 장부에서 턴 번호를 고르고, 코드가 낱말 조각을 견주고, 장부가 다 들어가지 못하면 모델이 옛 줄을 모두 읽는다. 셋 다 턴 번호를 내놓고, 코드는 그 턴을 그 자리에 있던 이에게만 보낸다.", "找回旧回合的三条路。裁判模型从账本里点出回合号，代码比较词的片段，账本放不下时再由模型读完所有旧的行。三条路都给出回合号，代码只把这些回合交给当时在场的人。", "古いターンを探す三つの道。審判モデルが台帳から番号を選び、コードが言葉のかけらを比べ、台帳が入りきらないときはモデルが古い行をすべて読む。どれも番号を返し、コードはその場にいた者にだけ送る。"),
    draw(y) {
      y = full("you", y, t("“I take out the peanut brittle.”", "“땅콩 과자를 꺼낸다.”", "“我拿出花生糖。”", "「ピーナッツ菓子を取り出す。」"));
      y = down(y); y = full("model", y, t("The judge names turns", "심판이 턴을 짚는다", "裁判点出回合", "審判がターンを挙げる"), t("It sees the ledger lines that fit.", "들어간 장부 줄을 보고 고른다.", "它看得到放进去的账本。", "入った台帳の行を見て選ぶ。")) + 7;
      y = full("code", y, t("Matching pieces of words", "낱말 조각 맞추기", "比对词的片段", "言葉のかけらを照合"), t("Rarer ones count more. The best eight turns.", "드문 조각일수록 크게 친다. 위에서 여덟 턴.", "越少见的权重越高，取前八个回合。", "珍しいものほど重い。上位八ターン。")) + 7;
      y = full("model", y, t("A search of the whole old ledger", "옛 장부 전체 뒤지기", "翻找整本旧账本", "古い台帳を全部探す"), t("Only when not all of its lines fit.", "장부 줄이 다 들어가지 못할 때만.", "只在账本的行放不下时。", "台帳の行が入りきらないときだけ。"));
      y = down(y); y = full("code", y, t("Turn numbers, then who was there", "턴 번호, 그리고 그 자리에 있던 이", "先有回合号，再看谁在场", "ターン番号、そして誰がいたか"), t("A character who didn't hear that turn doesn't get it.", "그 턴을 듣지 못한 인물은 받지 못한다.", "没听见那一回合的人物拿不到它。", "そのターンを聞いていない人物には渡らない。"));
      y = down(y);
      return full("plain", y, t("Turn 12: “Peanuts make my throat swell.”", "12턴: “땅콩을 먹으면 목이 부어요.”", "第 12 回合：“我吃花生喉咙会肿。”", "12ターン目「ピーナッツで喉が腫れる。」"));
    } },

  secrets: { alt: () => t("Three turns are on record. In turn 2 you whisper a password to Jay. Jay's prompt has turns 1, 2 and 3. Moonsun's prompt has turns 1 and 3 only.", "기록에 턴이 셋 있다. 2턴에 나는 제이에게 암호를 귓속말한다. 제이의 프롬프트에는 1, 2, 3턴이 있고 문순의 프롬프트에는 1턴과 3턴만 있다.", "记录里有三个回合。第 2 回合你悄悄把暗号告诉杰伊。杰伊的提示词有第 1、2、3 回合，文顺的只有第 1 和第 3 回合。", "記録に三つのターンがある。2ターン目であなたはジェイに合言葉をささやく。ジェイのプロンプトには1、2、3が、ムンスンのプロンプトには1と3だけがある。"),
    draw(y) {
      const jay = t("Jay", "제이", "杰伊", "ジェイ"), moon = t("Moonsun", "문순", "文顺", "ムンスン"), say2 = t("“The password is bluebutton.”", "“암호는 파란단추야.”", "“暗号是蓝纽扣。”", "「合言葉は青ボタン。」");
      y = say(M, y, t("The record, with who heard each turn", "기록과, 턴마다 들은 사람", "记录，以及每回合谁听见了", "記録と、各ターンを聞いた人"), { size: 14.5, bold: true }) + 6;
      const all = [["1", t("“Morning, both of you.”", "“두 분, 좋은 아침이에요.”", "“两位早上好。”", "「お二人とも、おはよう。」"), `${jay}, ${moon}`], ["2", say2, jay], ["3", t("“Any letters today?”", "“오늘 편지 왔어요?”", "“今天有信吗？”", "「今日は手紙ある？」"), `${jay}, ${moon}`]];
      for (const [n, a, who] of all) { rect(M, y, W - 2 * M, 44, n === "2" ? C.model : C.card, n === "2" ? C.modelEdge : C.line); say(M + 10, y + 5, `${n}  ${a}`, { size: 13.5, bold: n === "2" }); say(M + 26, y + 23, `${t("heard by", "들은 사람", "听见的人", "聞いた人")}: ${who}`, { size: 12, fill: C.dim }); y += 50; }
      const w = (W - 2 * M - 12) / 2, top = y + 22; arrow(M + w / 2, y, M + w / 2, top - 2); arrow(W - M - w / 2, y, W - M - w / 2, top - 2);
      [[jay, [0, 1, 2]], [moon, [0, 2]]].forEach(([who, has], i) => { const x = M + i * (w + 12); rect(x, top, w, 158, C.code, C.codeEdge); let e = say(x + 10, top + 8, t(`${who}'s prompt`, `${who}의 프롬프트`, `${who}的提示词`, `${who}のプロンプト`), { size: 14, bold: true, room: w - 16 }) + 4; [0, 1, 2].forEach(k => { const a = top + 34 + k * 40; if (has.includes(k)) { rect(x + 8, a, w - 16, 36, C.card, k === 1 ? C.modelEdge : "none"); say(x + 14, a + 3, `${k + 1} ${all[k][1]}`, { size: 11.5, bold: k === 1, room: w - 26 }); } else { rect(x + 8, a, w - 16, 36, "none", C.line, 'stroke-dasharray="4 4"'); say(x + w / 2, a + 10, t("nothing here", "아무것도 없음", "什么也没有", "何もない"), { size: 12, fill: C.dim, anchor: "middle" }); } }); });
      return say(M, top + 164, t("She can't let slip what was never sent to her.", "받은 적 없는 말은 흘릴 수도 없다.", "没有发给她的话，她不可能说漏嘴。", "送られていない言葉は、漏らしようがない。"), { bold: true });
    } },

  replay: { alt: () => t("A saved game is a row of entries: the world, turn 1 and its reread, turn 2, turn 3. Code works out the state after each from the start. Rewinding to turn 1 cuts the row after turn 1, a new turn 2 is added, and the state follows from what is left.", "저장된 판은 기록의 줄이다. 세계, 1턴과 그 다시 읽기, 2턴, 3턴. 코드는 처음부터 계산해 각 턴 뒤의 상태를 얻는다. 1턴으로 되감으면 그 뒤를 자르고 새 2턴을 붙이며, 상태는 남은 줄에서 다시 나온다.", "存档是一行行记录：世界、第 1 回合及其重读、第 2 回合、第 3 回合。代码从头算出每回合之后的状态。退回第 1 回合就是把后面剪掉，接上新的第 2 回合，状态由剩下的记录重新算出。", "保存されたゲームは記録の列だ。世界、1ターン目とその読み直し、2、3。コードは最初から計算して各ターン後の状態を出す。1に巻き戻すと後ろを切り、新しい2を足し、状態は残った列から出る。"),
    draw(y) {
      const w = (W - 2 * M - 3 * 8) / 4, x = i => M + i * (w + 8), turn = n => t(`Turn ${n}`, `${n}턴`, `第${n}回合`, `${n}ターン`), money = n => t(`${n} silver`, `은화 ${n}`, `${n} 银币`, `銀貨${n}`);
      const cells = (y, xs, kind) => { xs.forEach(([a, b], i) => { if (!a) return; rect(x(i), y, w, 46, kind[0], kind[1]); say(x(i) + w / 2, y + 6, a, { size: 13, bold: true, anchor: "middle", room: w - 4 }); say(x(i) + w / 2, y + 24, b, { size: 11.5, anchor: "middle", room: w - 2 }); }); return y + 46; };
      const world = [t("World", "세계", "世界", "世界"), t("a copy", "복사본", "副本", "コピー")], paid = n => t(n > 0 ? `+${n} silver` : `−${-n} silver`, n > 0 ? `은화 +${n}` : `은화 −${-n}`, n > 0 ? `+${n} 银币` : `−${-n} 银币`, n > 0 ? `銀貨+${n}` : `銀貨−${-n}`);
      const head = (y, a) => say(M, y, a, { size: 14.5, bold: true }) + 5, arrows = (y, n) => { for (let i = 0; i < n; i++) arrow(x(i) + w / 2, y + 2, x(i) + w / 2, y + 18); return y + 20; };
      y = head(y, t("Saved: only what happened", "저장하는 것: 일어난 일만", "保存的：只有发生过的事", "保存するもの：起きたことだけ"));
      y = cells(y, [world, [turn(1), paid(30)], [turn(2), paid(-10)], [turn(3), paid(-15)]], [C.card, C.line]); y = arrows(y, 4);
      y = cells(y, [5, 35, 25, 10].map(n => [t("State", "상태", "状态", "状態"), money(n)]), [C.code, C.codeEdge]);
      y = say(M, y + 5, t("Worked out from the start each time, never saved", "매번 처음부터 계산하고, 저장하지 않는다", "每次从头计算，从不保存", "毎回最初から計算し、保存しない"), { size: 12.5, fill: C.dim }) + 14;
      y = head(y, t("Rewind to turn 1, then write something else", "1턴으로 되감고 다른 말을 쓰면", "退回第 1 回合，写点别的", "1に巻き戻して別のことを書くと"));
      const cut = x(2) - 4; y = cells(y, [world, [turn(1), paid(30)], [t("New 2", "새 2턴", "新的 2", "新しい2"), paid(-2)]], [C.card, C.line]); path(`M${cut} ${y - 49}V${y + 8}`, C.hot, 'stroke-dasharray="4 3" stroke-width="3"');
      rect(x(3), y - 46, w, 46, "none", C.line, 'stroke-dasharray="4 4"'); say(x(3) + w / 2, y - 31, t("cut", "잘림", "剪掉", "切る"), { size: 12.5, fill: C.dim, anchor: "middle" }); y = arrows(y, 3);
      return cells(y, [5, 35, 33].map(n => [t("State", "상태", "状态", "状態"), money(n)]), [C.code, C.codeEdge]);
    } },

  tie: { alt: () => t("How a tie changes. The answer is written. A clerk model that knows no secrets writes that Gaston now sees you as someone he is proud of, and that you two are teacher and pupil. Code puts this over the old entry. A part left empty keeps its old value.", "사이가 바뀌는 과정. 대답이 쓰인 뒤, 비밀을 모르는 서기 모델이 가스통이 나를 자랑스러워하고 둘은 창술 스승과 제자라고 적는다. 코드가 이전 항목 위에 덮어쓴다. 비워 둔 칸은 이전 값을 지킨다.", "关系怎样变化。回答写完后，一个不知道秘密的书记模型写下：加斯东为你骄傲，你们是枪术师徒。代码用它更新旧条目，留空的部分保持原值。", "間柄が変わる流れ。返事が書かれたあと、秘密を知らない書記モデルが、ガストンはあなたを誇りに思い、二人は槍の師弟だと書く。コードが前の項目に重ねる。空欄は前の値のまま。"),
    draw(y) {
      const g = t("Gaston", "가스통", "加斯东", "ガストン"), bond = t("Bond", "사이", "关系", "間柄"), view = t("View of you", "나를 보는 눈", "怎么看你", "あなたへの見方");
      const card = (y, a, b, hot) => { rect(M, y, W - 2 * M, 66, C.card, hot ? C.hot : C.line); say(M + 11, y + 6, g, { size: 14, bold: true }); say(M + 11, y + 25, `${bond}: ${a}`, { size: 12.5, bold: hot }); say(M + 11, y + 43, `${view}: ${b}`, { size: 12.5, bold: hot }); return y + 66; };
      y = say(M, y, t("Before", "이전", "之前", "前"), { size: 14.5, bold: true }) + 4;
      y = card(y, t("captain and sworn witness", "대장과 선서한 증인", "队长与宣誓的证人", "隊長と宣誓した証人"), t("disarmed by your honesty", "솔직함에 마음이 풀림", "被你的坦诚打动", "正直さに気を許した"));
      y = down(y, 20); y = full("model", y, t("The clerk reads the answer", "서기가 대답을 읽는다", "书记读这次的回答", "書記が返事を読む"), t("It is never given the secrets. It writes who changed. An empty bond means the same as before.", "비밀은 받지 않는다. 달라진 사람을 적는다. 사이를 비워 두면 전과 같다는 뜻이다.", "它拿不到秘密，写下有变化的人。关系留空表示和以前一样。", "秘密は渡されない。変わった人を書く。間柄が空なら前と同じ。"));
      y = down(y, 20); y = full("code", y, t("Code puts it over the old entry", "코드가 이전 항목에 덮어쓴다", "代码更新旧条目", "コードが前の項目に重ねる"), t("One entry per name. Empty parts keep their old words.", "이름 하나에 항목 하나. 빈칸은 예전 말을 지킨다.", "一个名字一条。留空处保留旧的说法。", "名前ごとに一項目。空欄は前の言葉を残す。"));
      y = down(y, 20); y = say(M, y, t("After", "지금", "之后", "今"), { size: 14.5, bold: true }) + 4;
      return card(y, t("spear teacher and pupil", "창술 스승과 제자", "枪术师徒", "槍の師匠と弟子"), t("proud of you", "나를 자랑스러워함", "为你骄傲", "あなたを誇りに思う"), true);
    } },

  rag: { alt: () => t("Where an embedding index would go. First a model reads the ledger and names turns. Then code keeps only the turns this character heard. Among those, code matches pieces of words, and an embedding index would stand next to that. Last, code puts whole turns into the prompt, within the budget.", "임베딩 색인이 들어갈 자리. 먼저 모델이 장부를 읽고 턴을 짚는다. 다음에 코드가 이 인물이 들은 턴만 남긴다. 그 안에서 코드가 낱말 조각을 맞추는데, 임베딩 색인은 그 옆에 선다. 끝으로 코드가 턴 원문을 예산 안에서 프롬프트에 넣는다.", "嵌入索引该放在哪里。先由模型读账本，点出回合。接着代码只留下这个人物听见的回合。代码在其中比对词的片段，嵌入索引就放在它旁边。最后代码在预算之内把完整回合放进提示词。", "埋め込み索引の置き場所。まずモデルが台帳を読み、ターンを挙げる。次にコードが、この人物の聞いたターンだけを残す。その中でコードが言葉のかけらを照合する。埋め込み索引はその隣に立つ。最後にコードが、ターンの原文を予算内でプロンプトに入れる。"),
    draw(y) {
      y = full("model", y, t("A model reads the ledger", "모델이 장부를 읽는다", "模型读账本", "モデルが台帳を読む"), "judge, seek()"); y = down(y);
      y = full("code", y, t("Only turns this character heard", "이 인물이 들은 턴만", "只留这个人物听见的回合", "この人物が聞いたターンだけ"), "visible()"); y = down(y);
      const top = y; y = say(M + 12, y + 9, t("Find among those", "그 안에서 찾기", "在其中查找", "その中から探す"), { size: 14.5, bold: true }) + 5;
      const x = M + 12, w = W - 2 * M - 24;
      y = box("code", x, y, w, t("Matching pieces of words", "낱말 조각 맞추기", "比对词的片段", "言葉のかけらを照合"), "find()") + 7;
      y = box("gone", x, y, w, t("An embedding index", "임베딩 색인", "嵌入索引", "埋め込み索引"), t("Not there today. This is where it would go.", "지금은 없다. 붙인다면 여기다.", "现在没有。要加就加在这里。", "今はない。足すならここ。")) + 11;
      const body = out.splice(0); rect(M, top, W - 2 * M, y - top, "none", C.line); out.unshift(...body);
      y = down(y); y = full("code", y, t("Whole turns, within the budget", "턴 원문을 예산 안에서", "完整回合，不超过预算", "ターンの原文を予算内で"), "pack()"); y = down(y);
      return full("plain", y, t("The prompt", "프롬프트", "提示词", "プロンプト"));
    } },

  ontology: { alt: () => t("Above, what the engine keeps: you in the middle and one line of words to each person. Below, what an ontology would add: typed links between the people themselves, such as sister of and serves, and a rule about them.", "위는 엔진이 가진 것. 내가 가운데 있고 사람마다 글로 된 사이가 하나씩 있다. 아래는 온톨로지가 더할 것. 사람들끼리의 정해진 종류의 관계, 이를테면 자매, 섬긴다, 그리고 그에 관한 규칙이다.", "上面是引擎现有的：你在中间，与每个人之间有一句话。下面是本体会增加的：人物彼此之间有类型的关系，例如姐妹、效忠，以及相关的规则。", "上はエンジンが持つもの。あなたが中央にいて、一人ずつに言葉の間柄がある。下はオントロジーが足すもの。姉妹、仕えるといった型の決まった人どうしの関係と、その規則。"),
    draw(y) {
      const names = [t("Mara", "마라", "玛拉", "マーラ"), t("Rosa", "로사", "罗莎", "ローザ"), t("Otto", "오토", "奥托", "ハンス")], me = t("You", "나", "我", "あなた");
      const person = (x, y, a, you) => { out.push(`<circle cx="${x}" cy="${y}" r="25" fill="${you ? C.you : C.card}" stroke="${you ? C.you : C.line}" stroke-width="2"/>`); say(x, y - 9, a, { size: 12.5, bold: true, fill: you ? C.youInk : C.ink, anchor: "middle", room: 60 }); };
      const tag = (x, y, a, colour) => { const w = wide(a) * 12.5 + 10; out.push(`<rect x="${x - w / 2}" y="${y - 10}" width="${w}" height="20" rx="4" fill="${C.card}"/>`); say(x, y - 9, a, { size: 12.5, anchor: "middle", fill: colour, bold: colour !== C.ink, room: 200 }); };
      const scene = (y, typed) => { const p = [[56, y + 30], [W - 56, y + 30], [W / 2, y + 190]], c = [W / 2, y + 88], words = [t("owes you a boat", "배 한 척을 빚짐", "欠你一条船", "船の借りがある"), t("thinks you lie", "내가 거짓말한다고 봄", "觉得你在撒谎", "嘘つきだと思う"), t("old shipmate", "옛 뱃동료", "老船友", "昔の船仲間")];
        p.forEach(q => path(`M${c[0]} ${c[1]}L${q[0]} ${q[1]}`, C.line, typed ? 'opacity=".5"' : ""));
        if (typed) { path(`M${p[0][0]} ${p[0][1]}L${p[1][0]} ${p[1][1]}`, C.hot, 'stroke-width="3"'); path(`M${p[1][0]} ${p[1][1]}L${p[2][0]} ${p[2][1]}`, C.hot, 'stroke-width="3"'); }
        person(...c, me, true); p.forEach((q, i) => person(...q, names[i]));
        if (typed) { tag(W / 2, y + 30, t("sister of", "자매", "姐妹", "姉妹"), C.hot); tag(242, y + 110, t("serves", "섬긴다", "效忠", "仕える"), C.hot); } else [[92, y + 74], [W - 92, y + 74], [W / 2, y + 142]].forEach((q, i) => tag(...q, words[i], C.ink));
        return y + 216; };
      y = say(M, y, t("What the engine keeps", "엔진이 가진 것", "引擎现有的", "エンジンが持つもの"), { size: 14.5, bold: true }); y = say(M, y + 1, t("You and each person, in words", "나와 각 사람의 사이, 글로", "你和每个人之间，用文字写", "あなたと一人ひとりの間柄を、言葉で"), { size: 12.5, fill: C.dim }) + 4;
      y = scene(y, false) + 8; path(`M${M} ${y}H${W - M}`, C.edge); y += 12;
      y = say(M, y, t("What an ontology would add", "온톨로지가 더할 것", "本体会增加的", "オントロジーが足すもの"), { size: 14.5, bold: true }); y = say(M, y + 1, t("Typed links between people, and rules about them", "사람끼리의 정해진 종류의 관계와 그 규칙", "人物之间有类型的关系，以及规则", "人どうしの型の決まった関係と、その規則"), { size: 12.5, fill: C.dim }) + 4;
      y = scene(y, true) + 12;
      return box("gone", M, y, W - 2 * M, t("Rule: “sister of” goes both ways", "규칙: “자매”는 서로에게 성립한다", "规则：“姐妹”是双向的", "規則：「姉妹」は互いに成り立つ"), t("So if Mara is Rosa's sister, Rosa is Mara's.", "마라가 로사의 자매면 로사도 마라의 자매다.", "玛拉是罗莎的姐妹，罗莎也就是玛拉的姐妹。", "マーラがローザの姉妹なら、ローザもマーラの姉妹。"));
    } },
};

const [folder = dirname(fileURLToPath(import.meta.url)), ...langs] = process.argv.slice(2);
mkdirSync(folder, { recursive: true });
// each language names its own font, or Chinese and Japanese get Korean commas and strokes
const FONTS = { en: "'Noto Sans'", ko: "'Apple SD Gothic Neo', 'Malgun Gothic', 'Noto Sans KR'", zh: "'PingFang SC', 'Microsoft YaHei', 'Noto Sans SC'", ja: "'Hiragino Sans', 'Yu Gothic', 'Noto Sans JP'" };
const alts = {};
for (const lang of langs.length ? langs : ["en"]) for (const [name, p] of Object.entries(PICTURES)) for (const theme of ["light", "dark"]) {
  L = LANGS.indexOf(lang); C = COLOURS[theme]; out = [];
  if (L < 0) throw new Error(`There are no words in "${lang}".`);
  const h = Math.ceil(p.draw(M)) + M - 4, alt = p.alt();
  (alts[lang] ??= {})[name] = alt;
  writeFileSync(`${folder}/${name}${langs.length ? `-${lang}` : ""}-${theme}.svg`, `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${h}" width="${W}" height="${h}" role="img" aria-label="${esc(alt).replaceAll('"', "&quot;")}" lang="${lang}" font-family="system-ui, -apple-system, 'Segoe UI', ${FONTS[lang]}, sans-serif">\n<rect x=".5" y=".5" width="${W - 1}" height="${h - 1}" rx="12" fill="${C.card}" stroke="${C.edge}"/>\n${out.join("\n")}\n</svg>\n`);
}
if (process.env.ALTS) writeFileSync(process.env.ALTS, JSON.stringify(alts, null, 1)); // the words for alt="" in the pages
