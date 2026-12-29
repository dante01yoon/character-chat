//! Memory for long conversations: what goes into the ledger, and what to send when the record exceeds the budget.
use std::collections::HashSet;

use anyhow::Result;

use crate::{model::*, notice, schema::*, sheet, story::*, turn::{bullets, own}};

fn len(x: &str) -> usize {
    x.chars().count()
}
pub fn size(t: &Seen) -> usize {
    20 + len(&t.player) + t.lines.iter().map(|l| len(&l.text) + 8).sum::<usize>()
}
/// What the search compares: pairs of letters, which survive Korean endings without a dictionary. A word in plain Latin letters counts as one piece, cut to five letters so that "promise" and "promised" meet.
fn grams(x: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    x.split(|c: char| !c.is_alphanumeric()).flat_map(|w| {
        if w.len() > 1 && w.chars().all(|c| c.is_ascii_alphabetic()) { return vec![w.to_lowercase().chars().take(5).collect()]; }
        let w: Vec<char> = w.chars().collect();
        w.windows(2).map(|p| p.iter().collect()).collect()
    }).filter(|g: &String| seen.insert(g.clone())).collect()
}
/// Old turns that share the most words, rarer words counting more. Returns positions in `seen`.
pub fn find(seen: &[&Seen], words: &str) -> Vec<usize> {
    let of: Vec<HashSet<String>> = seen.iter().map(|t| grams(&std::iter::once(t.player.as_str()).chain(t.lines.iter().map(|l| l.text.as_str())).chain(t.notes.iter().map(|n| n.text.as_str())).collect::<Vec<_>>().join(" ")).into_iter().collect()).collect();
    let weigh: Vec<(String, f64)> = grams(words).into_iter().map(|w| { let n = of.iter().filter(|x| x.contains(&w)).count(); (w, if n == 0 { 0.0 } else { (seen.len() as f64 / n as f64).ln() }) }).collect();
    let mut scored: Vec<(usize, f64)> = of.iter().enumerate().map(|(i, x)| (i, weigh.iter().filter(|(w, _)| x.contains(w)).map(|(_, n)| n).sum())).filter(|(_, n)| *n > 0.0).collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored.into_iter().map(|x| x.0).collect()
}
/// Who the player is and how they stand with each other is always sent. It can't be searched for before it is needed, and hundreds of everyday promises over a thousand turns would push it out.
fn always(n: &Note) -> bool {
    matches!(n.kind, NoteKind::Bond | NoteKind::Secret) || (n.kind == NoteKind::Person && n.line < 0)
}

pub struct Pack { pub turns: Vec<Seen>, pub ledger: Vec<(i64, Note)> }
/// Within the budget (in letters), the whole record. Beyond it: recent turns, the ledger of old ones, and old turns tied to what was just said.
pub fn pack(seen: &[Seen], budget: usize, recall: &Recall) -> Pack {
    if seen.iter().map(size).sum::<usize>() <= budget { return Pack { turns: seen.to_vec(), ledger: vec![] }; }
    let whole = budget as f64;
    let mut left = whole;
    let mut keep = vec![false; seen.len()];
    let add = |i: usize, floor: f64, left: &mut f64, keep: &mut Vec<bool>| {
        let cost = size(&seen[i]) as f64;
        if !keep[i] && *left - cost >= floor { *left -= cost; keep[i] = true; }
        keep[i]
    };
    for i in (0..seen.len()).rev() { if !add(i, whole * 0.6, &mut left, &mut keep) { break; } }
    if !keep.contains(&true) && let Some(x) = keep.last_mut() { *x = true; }
    let old: Vec<usize> = (0..seen.len()).filter(|i| !keep[*i]).collect();
    let mut ledger: Vec<(i64, Note)> = old.iter().flat_map(|i| seen[*i].notes.iter().map(|n| (seen[*i].n, n.clone()))).collect();
    let rank = |n: &Note| if always(n) { -1 } else { n.kind as i64 };
    ledger.sort_by(|a, b| rank(&a.1).cmp(&rank(&b.1)).then(b.0.cmp(&a.0)));
    // seek() looks for the lines that didn't fit
    ledger.retain(|(_, n)| { let cost = (len(&n.text) + 10) as f64; let ok = left - cost >= whole * 0.2; if ok { left -= cost; } ok });
    ledger.sort_by_key(|x| x.0);
    let olds: Vec<&Seen> = old.iter().map(|i| &seen[*i]).collect();
    let linked = old.iter().copied().filter(|i| recall.turns.contains(&seen[*i].n));
    for i in linked.chain(find(&olds, &recall.words.join(" ")).into_iter().take(8).map(|k| old[k])) { add(i, 0.0, &mut left, &mut keep); }
    for i in (0..seen.len()).rev() { if !add(i, 0.0, &mut left, &mut keep) { break; } }
    Pack { turns: seen.iter().zip(&keep).filter(|(_, k)| **k).map(|(t, _)| t.clone()).collect(), ledger }
}
pub fn memory(g: &Game, seen: &[Seen], budget: usize, recall: &Recall) -> String {
    let p = pack(seen, budget, recall);
    let rows: Vec<String> = p.ledger.iter().map(|(n, x)| format!("[{n}] {}", x.text)).collect();
    let l = g.lang();
    let (ledger, record) = if rows.is_empty() { (String::new(), "record") } else { (format!("{}\n{}\n\n", l.word("ledger"), rows.join("\n")), "record_some") };
    format!("{ledger}{}\n{}", l.word(record), transcript(g, &p.turns))
}

/// When the ledger exceeds its share, searches the old lines whose turns aren't sent, in blocks and in parallel. Runs alongside the judge.
pub async fn seek(g: &Game, seen: &[Seen], input: &str, budget: usize, model: &dyn Model) -> (Vec<i64>, Tokens) {
    let p = pack(seen, budget, &Recall::default());
    let old: Vec<String> = seen.iter().filter(|t| !p.turns.iter().any(|x| x.n == t.n)).flat_map(|t| t.notes.iter().map(|n| format!("[{}] {}\n", t.n, n.text))).collect();
    if p.ledger.len() == old.len() { return (vec![], Tokens::default()); }
    let mut blocks = vec![(String::new(), 0)];
    for row in old {
        if blocks.last().is_some_and(|b| b.1 > budget) { blocks.push((String::new(), 0)); }
        if let Some(b) = blocks.last_mut() { b.1 += len(&row); b.0 += &row; }
    }
    // the ledger only grows, so earlier blocks stay identical. Placed in `system`, they hit the cache
    let l = g.lang();
    let recent = transcript(g, &seen[seen.len().saturating_sub(2)..]);
    let found = futures::future::join_all(blocks.iter().map(|b| parsed::<Seek>(model, Call::new(Role::Judge,
        format!("{}\n\n{}\n{}", l.prompt("seek", &[]), l.word("ledger"), b.0), l.say("seek_now", &[("recent", &recent), ("input", &input)])).json(seek_schema())))).await;
    found.into_iter().flatten().fold((vec![], Tokens::default()), |(mut turns, mut n), (x, t)| { turns.extend(x.turns.into_iter().take(4)); n += t; (turns, n) })
}

/// A memory can't reach the screen if nobody speaks. Lets a character who heard it do so.
pub fn rouse(g: &Game, j: &Judgement, input: &str) -> Vec<String> {
    if !j.speakers.is_empty() { return j.speakers.clone(); }
    let heard: Vec<&String> = j.hearers.iter().filter(|x| visible(g, std::slice::from_ref(*x)).iter().any(|t| j.recall.turns.contains(&t.n))).collect();
    heard.iter().find(|x| input.contains(g.name_of(Some(x)))).or(heard.first()).map(|x| vec![(*x).clone()]).unwrap_or_default()
}

/// Puts the memories that were found right in front of the speaker. Buried in a long record they are known and still missed.
pub fn remind(g: &Game, seen: &[Seen], turns: &[i64]) -> String {
    let rows: Vec<String> = seen.iter().filter(|t| turns.contains(&t.n)).flat_map(|t| if t.notes.is_empty() { vec![format!("- {}", transcript(g, std::slice::from_ref(t)).replace('\n', " / "))] } else { t.notes.iter().map(|n| format!("- [{}] {}", t.n, n.text)).collect() }).collect();
    if rows.is_empty() { return String::new(); }
    format!("{}\n{}\n\n", g.lang().word("remind"), rows.join("\n"))
}

pub fn check_notes(t: &Turn, notes: Vec<Note>) -> Vec<Note> {
    notes.into_iter().filter(|n| !n.text.trim().is_empty() && n.line >= -1 && n.line < t.lines.len() as i64).take(4).collect()
}
/// Picks the lines for the memory ledger, and with adventure rules also reads how the player's situation changed.
/// It never gets the world's secrets, because the ledger goes to characters and the sheet to the screen. g must hold only the turns before this one.
pub async fn jot(g: &Game, t: &Turn, model: &dyn Model) -> Result<(Vec<Note>, Option<Tally>)> {
    let (l, before) = (g.lang(), visible(g, &t.witnesses));
    let line = |n: i64, name: &str, text: &str| l.say("line", &[("n", &n), ("name", &name), ("text", &text)]);
    let numbered = if g.world.rules.is_some() { notice::numbered(t) } else { vec![] };
    let turn: Vec<String> = std::iter::once(line(-1, g.player_name(), &t.player)).chain(t.lines.iter().enumerate().map(|(i, x)| line(i as i64, g.name_of(x.speaker.as_deref()), numbered.get(i).unwrap_or(&x.text)))).collect();
    let mut system = l.prompt("note", &[("me", &g.player_name())]);
    let mut prompt = l.say("jot_now", &[("before", &transcript(g, &before[before.len().saturating_sub(3)..])), ("turn", &turn.join("\n"))]);
    let old = replay(g);
    let state = g.world.rules.as_ref().map(|r| (r, step(g, &old, &t.judgement)));
    if let Some((r, now @ State { sheet: Some(s), .. })) = &state {
        system = format!("{system}\n\n{}", l.prompt("tally", &[]));
        if r.rich() {
            let kinds: Vec<String> = r.gauges.iter().map(|x| format!("- {}: {}", x.id, x.text)).chain(r.traits.iter().map(|x| format!("- {}: {}", x.id, x.text))).chain(r.skills.iter().map(|x| format!("- {}: {x}", l.word("skill_name")))).collect();
            let shifts = if r.gauges.iter().any(|x| x.max.is_some()) { format!("\n{}", l.word("shifts")) } else { String::new() };
            system = format!("{system}\n{}{shifts}\n{}", l.prompt("growth", &[]), kinds.join("\n"));
        }
        system += &own(l, "play_counts", r, |p| &p.counts);
        // coins counted out in one answer are often picked up in the next, and would be added twice
        let last = g.turns.len().checked_sub(1).and_then(|n| { let (a, b) = (replay(&g.until(n)).sheet?, replay(g).sheet?); Some([sheet::grown(l, &a, &b, None), sheet::diff(l, r, &a, &b)].concat()) }).filter(|x| !x.is_empty());
        let counted = last.map_or(String::new(), |x| format!("\n\n{}\n{}", l.word("jot_counted"), x.join(", ")));
        let used = t.judgement.ruling.as_ref().map_or(String::new(), |x| format!("\n\n{}", l.say("jot_used", &[("stat", &x.stat)])));
        let loose: Vec<&str> = s.ties.iter().filter(|x| x.bond.is_empty() && prompt.contains(&x.who)).map(|x| x.who.as_str()).collect(); // met before bonds were written down
        let bonds = if loose.is_empty() { String::new() } else { format!("\n\n{}", l.say("jot_bonds", &[("names", &loose.join(", "))])) };
        // three turns say little about what two people are to each other, so what the ledger says about it comes along. All of it, because the sheet belongs to the player
        let near: Vec<&str> = s.ties.iter().map(|x| x.who.as_str()).filter(|x| prompt.contains(x)).collect();
        let mut past: Vec<String> = visible(g, &[]).iter().rev().flat_map(|t| t.notes.iter().rev()).filter(|n| n.kind == NoteKind::Bond && near.iter().any(|x| n.text.contains(x))).map(|n| n.text.clone()).take(12).collect();
        past.reverse();
        let past = if past.is_empty() { String::new() } else { format!("\n\n{}\n{}", l.word("jot_past"), bullets(l, past)) };
        prompt = format!("{}\n{}{counted}{used}{past}{bonds}{}\n\n{prompt}", l.word("jot_sheet"), sheet::describe(l, r, s), notice::ask(g, &old, now, t));
    }
    let (r, _) = parsed::<Notes>(model, Call::new(Role::Note, system, prompt).json(notes_schema(l, g.world.rules.as_ref()))).await?;
    Ok((check_notes(t, r.notes), r.tally.filter(|_| state.is_some())))
}
