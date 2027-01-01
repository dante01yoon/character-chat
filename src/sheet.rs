//! Adventure rules. Counts dice, body, money, items, time and growth. A model names the kind; numbers change only here.
use crate::{lang::Lang, schema::*};

const DAY: i64 = 24 * 60;
const YEAR: i64 = 365;

pub fn fresh(r: &Rules, spot: &str) -> Sheet {
    let mut items: Vec<Item> = Vec::new();
    for x in &r.items { add(&mut items, x, 1, usize::MAX); }
    Sheet {
        minutes: 0, spot: spot.into(), body: r.body, body_max: r.body, purse: r.purse, items,
        stats: r.stats.iter().map(|s| (s.id.clone(), s.start)).collect(), practice: Default::default(), marks: vec![], goals: vec![], ties: vec![],
        gauges: r.gauges.iter().map(|x| Level { id: x.id.clone(), now: x.start, max: x.max.unwrap_or(x.start), moves: x.max.is_some() }).collect(),
        traits: r.traits.iter().map(|x| Label { name: x.id.clone(), text: x.start.clone() }).collect(), skills: r.known.clone(),
    }
}

/// Decides whether it works. The same dice give the same result. `dice` is two numbers from 1 to 100.
pub fn rule(r: &Rules, s: &Sheet, a: &Attempt, dice: [i64; 2]) -> Ruling {
    let stat = s.stats.iter().find(|x| x.0 == a.stat).map_or(10, |x| x.1);
    let even = r.stats.iter().find(|x| x.id == a.stat).and_then(|x| x.even).unwrap_or(10);
    // `most` keeps a hero who has grown a lot from being sure of everything: the difficulty was already chosen against what they can do
    let (base, most, near) = match a.difficulty { Difficulty::Easy => (80, 95, 20), Difficulty::Normal => (60, 90, 20), Difficulty::Hard => (40, 65, 20), Difficulty::Reckless => (10, 25, 10) };
    let worn = if s.body * 10 < s.body_max * 3 { 10 } else { 0 }; // a bad wound makes everything a little harder
    let chance = ((base + (stat - even) * 4).min(most) - worn).max(5);
    let roll = dice[0];
    let tier = if roll * 10 <= chance { Tier::Great } else if roll <= chance { Tier::Success } else if roll <= chance + near { Tier::Cost } else { Tier::Fail };
    let percent = if !a.danger { 0 } else {
        let (least, spread) = match tier { Tier::Great => (0, 1), Tier::Success => (0, 6), Tier::Cost => (8, 10), Tier::Fail => (15, 16) };
        let p = least + dice[1] % spread;
        if a.difficulty == Difficulty::Reckless { p * 3 / 2 } else { p }
    };
    Ruling { stat: a.stat.clone(), difficulty: a.difficulty, chance, roll, tier, hurt: s.body_max * percent / 100 }
}

/// Abilities grow with use, faster for hard things and slower when already high.
pub fn strain(s: &mut Sheet, r: &Ruling) {
    s.body = (s.body - r.hurt).max(0);
    let got = match (r.tier, r.difficulty) { (Tier::Fail, _) => 1, (_, Difficulty::Easy | Difficulty::Normal) => 1, (_, Difficulty::Hard) => 2, (_, Difficulty::Reckless) => 3 };
    learn(s, &r.stat, got);
}
pub fn learn(s: &mut Sheet, stat: &str, got: i64) {
    let Some(stat) = s.stats.iter_mut().find(|x| x.0 == stat) else { return };
    let done = s.practice.entry(stat.0.clone()).or_default();
    *done += got;
    let need = 2 + (stat.1 - 10).max(0) / 4;
    if *done >= need { *done -= need; stat.1 += 1; }
}

fn add(items: &mut Vec<Item>, name: &str, by: i64, most: usize) {
    let full = name.trim();
    let name: String = full.chars().take(most).collect();
    let by = by.clamp(-999, 999);
    if let Some(i) = items.iter_mut().find(|i| i.name == name || i.name == full) { // what the world gives at the start keeps its whole name
        i.count += by;
    }
    else if by > 0 && !name.is_empty() && items.len() < 60 { items.push(Item { name, count: by }); }
    items.retain(|i| i.count > 0);
}
fn lines(l: &Lang, xs: &[String], most: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for x in xs { let x: String = x.trim().chars().take(l.room(60)).collect(); if !x.is_empty() && !out.contains(&x) { out.push(x); } }
    out.truncate(most);
    out
}

/// The minutes that went by. If the answer names the date it ends on, that settles which day it is and `minutes` only the hour.
/// Not in a turn under an hour: long jumps are counted badly, short turns are counted well and get a wrong date now and then.
fn passed(r: &Rules, s: &Sheet, t: &Tally) -> i64 {
    let minutes = t.minutes.clamp(1, 366 * DAY);
    if minutes < 60 { return minutes; }
    let Some((first, date)) = r.starts_on.as_deref().and_then(year_day).zip(year_day(&t.date)) else { return minutes };
    let day = |m: i64| (r.starts().unwrap_or(0) + m) / DAY;
    let off = (date - first - day(s.minutes + minutes) + YEAR / 2).rem_euclid(YEAR) - YEAR / 2; // to the nearest such date, so a jump over a year stays one
    if minutes + off * DAY > 0 { minutes + off * DAY } else { minutes }
}

/// The entry of someone whose real name has just come out. Two people made one can't be told apart again, so in any doubt there is none:
/// the old name has to be on the sheet letter for letter and not be a character's own, the new one has to be new and stand for one old name only, and nobody may go by the old one in the same turn.
fn renamed(s: &Sheet, t: &Tally, new: &Tie, cast: &[&str]) -> Option<Tie> {
    let (who, was) = (new.who.trim(), new.was.trim());
    if t.ties.iter().any(|y| y.who.trim() == who && y.was.trim() != was) { return None; }
    if cast.contains(&was) || s.ties.iter().any(|y| y.who == who) || t.ties.iter().any(|y| y.who.trim() == was || y.was.trim() == was && y.who.trim() != who) { return None; }
    s.ties.iter().find(|y| y.who == was).cloned()
}
/// Adds the changes read from the answer. Spending more than the purse holds is dropped, and items nobody has can't be lost.
pub fn apply(l: &Lang, r: &Rules, s: &mut Sheet, t: Option<&Tally>, cast: &[&str]) {
    let fell = s.body == 0 && s.body_max > 0;
    if let Some(t) = t {
        s.minutes += passed(r, s, t);
        if !t.spot.trim().is_empty() { s.spot = t.spot.trim().chars().take(l.room(40)).collect(); }
        let sum = t.coins.iter().filter_map(|c| r.coins.iter().find(|x| x.id == c.name).map(|x| x.worth.saturating_mul(c.by))).fold(0i64, i64::saturating_add);
        if let Some(purse) = s.purse.checked_add(sum).filter(|x| *x >= 0) { s.purse = purse; }
        for i in &t.items { add(&mut s.items, &i.name, i.by, l.room(40)); }
        s.marks = lines(l, &t.marks, 5);
        s.goals.retain(|g| !t.done.iter().any(|d| d.trim() == g));
        let all: Vec<String> = s.goals.iter().chain(&t.goals).cloned().collect();
        s.goals = lines(l, &all, usize::MAX);
        s.goals.drain(..s.goals.len().saturating_sub(12)); // the oldest go, so a new one is never lost
        for x in lines(l, &t.ties.iter().map(|x| x.who.clone()).collect::<Vec<_>>(), 12) {
            let Some(new) = t.ties.iter().rev().find(|y| y.who.trim() == x) else { continue };
            let old = s.ties.iter().find(|y| y.who == x).cloned().or_else(|| renamed(s, t, new, cast));
            if let Some(y) = &old { s.ties.retain(|z| z.who != y.who); } // whoever changed last goes to the end
            let pick = |new: &str, old: Option<String>| { let new: String = new.trim().chars().take(l.room(30)).collect(); if new.is_empty() { old.unwrap_or_default() } else { new } };
            let tie = Tie { text: pick(&new.text, old.as_ref().map(|y| y.text.clone())), bond: pick(&new.bond, old.map(|y| y.bond)), who: x, was: String::new() };
            if tie.text.is_empty() && tie.bond.is_empty() { continue; }
            s.ties.push(tie);
        }
        let heal = match t.rest { Rest::None => 0, Rest::Some => 15, Rest::Full => 60 };
        for x in &t.grows {
            let by = x.by.clamp(0, 200);
            if let Some(stat) = s.stats.iter_mut().find(|y| y.0 == x.name) { stat.1 += by.min(10); }
            else if let Some(g) = s.gauges.iter_mut().find(|y| y.id == x.name && !y.moves) { g.max += by; g.now += by; }
            else if x.name == l.word("body_name") && s.body_max > 0 { s.body_max += by; s.body += by; }
        }
        s.body = (s.body + s.body_max * heal / 100).min(s.body_max);
        for g in &mut s.gauges {
            if g.moves {
                g.now = t.shifts.iter().filter(|x| x.name == g.id).fold(g.now, |n, x| (n + x.by.clamp(-g.max, g.max)).clamp(0, g.max));
                continue;
            }
            let used = t.spent.iter().filter(|x| x.name == g.id).fold(0i64, |n, x| n.saturating_add(x.by.clamp(0, g.max)));
            g.now = (g.now - used).max(0);
            g.now = (g.now + g.max * heal / 60).min(g.max); // a night's sleep fills it
        }
        for x in &t.traits { if let Some(y) = s.traits.iter_mut().find(|y| y.name == x.name) && !x.text.trim().is_empty() { y.text = x.text.trim().chars().take(l.room(40)).collect(); } }
        if r.skills.is_some() {
            for x in &t.skills {
                let (name, text): (String, String) = (x.name.trim().chars().take(l.room(20)).collect(), x.text.trim().chars().take(l.room(20)).collect());
                if let Some(y) = s.skills.iter_mut().find(|y| y.name == name || y.name.trim() == x.name.trim()) { if !text.is_empty() { y.text = text; } }
                else if !name.is_empty() && s.skills.len() < 24 { s.skills.push(Label { name, text }); }
            }
        }
    }
    if fell { s.body = s.body.max((s.body_max / 5).max(1)); } // collapsing doesn't end the story
}

pub fn money(l: &Lang, r: &Rules, purse: i64) -> String {
    let mut left = purse;
    let parts: Vec<String> = r.coins.iter().filter_map(|c| { let n = left / c.worth; left %= c.worth; (n > 0).then(|| {
        // a name like 100M-won would run into a number in front of it
        if c.id.starts_with(char::is_numeric) { format!("{} {n}", c.id) } else { l.say("coin", &[("name", &c.id), ("n", &n)]) }
    }) }).collect();
    if parts.is_empty() { l.word("nothing").into() } else { parts.join(" ") }
}
/// The day of the story, counted from 1.
pub fn day(r: &Rules, s: &Sheet) -> i64 { (r.starts().unwrap_or(0) + s.minutes) / DAY + 1 }
pub fn clock(l: &Lang, r: &Rules, s: &Sheet) -> String {
    let now = r.starts().unwrap_or(0) + s.minutes;
    let (day, time) = (now / DAY + 1, format!("{:02}:{:02}", now % DAY / 60, now % 60));
    let Some(first) = r.starts_on.as_deref().and_then(year_day) else { return l.say("clock", &[("day", &day), ("time", &time)]) };
    let (mut month, mut date) = (0, (first + day - 1) % YEAR);
    while date >= MONTHS[month] { date -= MONTHS[month]; month += 1; }
    l.say("clock_date", &[("day", &day), ("month", &l.list("months")[month]), ("date", &(date + 1)), ("time", &time)])
}
fn part_of_day<'a>(l: &'a Lang, r: &Rules, s: &Sheet) -> &'a str {
    let part = match (r.starts().unwrap_or(0) + s.minutes) % DAY / 60 { 0..=4 => 0, 5..=7 => 1, 8..=11 => 2, 12..=16 => 3, 17..=19 => 4, _ => 5 };
    &l.list("day")[part]
}
fn count(l: &Lang, name: &str, n: i64) -> String {
    if n > 1 { l.say("count", &[("name", &name), ("n", &n)]) } else { name.into() }
}
fn label(x: &Label) -> String { if x.text.is_empty() { x.name.clone() } else { format!("{}({})", x.name, x.text) } }
pub fn describe(l: &Lang, r: &Rules, s: &Sheet) -> String {
    let list = |xs: &[String]| if xs.is_empty() { l.word("nothing").to_string() } else { xs.join(", ") };
    let items: Vec<String> = s.items.iter().map(|i| count(l, &i.name, i.count)).collect();
    let stats: Vec<String> = s.stats.iter().map(|(k, n)| format!("{k} {n}")).collect();
    // shortcut: the 100 who changed last, pick by who is in the scene once stories meet more people than that
    let ties: Vec<String> = s.ties[s.ties.len().saturating_sub(100)..].iter().map(|t| format!("{}({})", t.who, t.full())).collect();
    let mut out = vec![l.say("when", &[("clock", &clock(l, r, s)), ("part", &part_of_day(l, r, s)), ("spot", &s.spot)])];
    if s.body_max > 0 { out.push(l.say("body", &[("now", &s.body), ("max", &s.body_max)])); }
    out.extend(s.gauges.iter().map(|g| l.say("gauge", &[("name", &g.id), ("now", &g.now), ("max", &g.max)])));
    out.extend(s.traits.iter().filter(|x| !x.text.is_empty()).map(|x| format!("{}: {}", x.name, x.text)));
    if r.skills.is_some() { out.push(l.say("skills", &[("list", &list(&s.skills.iter().map(label).collect::<Vec<_>>()))])); }
    if !stats.is_empty() { out.push(l.say("stats", &[("list", &stats.join(", "))])); }
    if !r.coins.is_empty() { out.push(l.say("money", &[("money", &money(l, r, s.purse))])); }
    out.extend([("items", &items), ("marks", &s.marks), ("goals", &s.goals), ("ties", &ties)].map(|(k, xs)| l.say(k, &[("list", &list(xs))])));
    out.iter().map(|x| format!("- {x}")).collect::<Vec<_>>().join("\n")
}

/// Turns a roll into words for the narrator.
pub fn verdict(l: &Lang, r: &Ruling, s: &Sheet) -> String {
    let how = l.word(match (r.tier, r.difficulty) { (Tier::Great, _) => "great", (Tier::Success, Difficulty::Reckless) => "first_gate", (Tier::Cost, Difficulty::Reckless) => "first_gate_cost", (Tier::Success, _) => "success", (Tier::Cost, _) => "cost", (Tier::Fail, _) => "fail" });
    let hurt = if s.body == 0 && s.body_max > 0 { l.word("collapse") } else if r.hurt == 0 { "" } else {
        l.word(match r.hurt * 100 / s.body_max.max(1) { 0..=5 => "hurt_light", 6..=14 => "hurt_some", _ => "hurt_bad" })
    };
    format!("{}\n{how}{hurt}", l.say("verdict", &[("stat", &r.stat)]))
}

/// One thing that changed: in full for a list, and in short for a notice inside the story.
pub struct Change { pub kind: &'static str, pub name: String, pub label: String, pub text: String, pub why: String, pub full: String }

/// What lasts: abilities, limits, ranks, skills and moving values that changed, each with what made it happen.
pub fn grown(l: &Lang, a: &Sheet, b: &Sheet, t: Option<&Tally>) -> Vec<String> { lasting(l, a, b, t).into_iter().map(|x| x.full).collect() }
pub fn lasting(l: &Lang, a: &Sheet, b: &Sheet, t: Option<&Tally>) -> Vec<Change> {
    let why = |name: &str, plain: &str| {
        let why = t.and_then(|t| t.whys.iter().find(|x| x.name.trim() == name)).map_or("", |x| x.text.trim().trim_end_matches(['.', ',', ':', '。', '，', '、'])).chars().take(l.room(90)).collect::<String>();
        if why.is_empty() { plain.to_string() } else { why }
    };
    let new = |kind, name: &str, label: &str, text: String, why: String, full: String| Change { kind, name: name.into(), label: label.into(), text, full: if why.is_empty() { full } else { l.say("why", &[("why", &why)]) + &full }, why };
    let mut out = Vec::new();
    for ((k, x), (_, y)) in a.stats.iter().zip(&b.stats) { if x != y { out.push(new("growth", k, l.word("notice_growth"), format!("{k} {x} → {y}"), why(k, if t.is_some_and(|t| t.grows.iter().any(|x| &x.name == k)) { "" } else { l.word("practised") }), l.say("grew_stat", &[("name", k), ("by", &(y - x)), ("a", x), ("b", y)]))); } }
    let limits = std::iter::once((l.word("body_name"), a.body_max, b.body_max)).chain(a.gauges.iter().zip(&b.gauges).map(|(x, y)| (x.id.as_str(), x.max, y.max)));
    for (name, x, y) in limits { if x != y { out.push(new("growth", name, l.word("notice_growth"), l.say("notice_max", &[("name", &name), ("a", &x), ("b", &y)]), why(name, ""), l.say("grew_max", &[("name", &name), ("by", &(y - x)), ("a", &x), ("b", &y)]))); } }
    for (x, y) in a.traits.iter().zip(&b.traits) { if x != y { out.push(new("growth", &y.name, &y.name, y.text.clone(), why(&y.name, ""), if x.text.is_empty() { format!("{}: {}", y.name, y.text) } else { format!("{}: {} → {}", y.name, x.text, y.text) })); } }
    for (x, y) in a.gauges.iter().zip(&b.gauges) { if y.moves && x.now != y.now { out.push(new("gauge", &y.id, &y.id, format!("{} → {}", x.now, y.now), why(&y.id, ""), format!("{} {} → {}", y.id, x.now, y.now))); } }
    for x in b.skills.iter().filter(|x| !a.skills.contains(x)) { out.push(new("skill", &x.name, l.word("notice_skill"), label(x), why(&x.name, ""), l.say(if a.skills.iter().any(|y| y.name == x.name) { "grew_skill" } else { "new_skill" }, &[("what", &label(x))]))); }
    out
}
/// The people who see the player differently than before, or for the first time.
pub fn tied<'a>(a: &'a Sheet, b: &'a Sheet) -> impl Iterator<Item = &'a Tie> { b.ties.iter().filter(|t| !a.ties.contains(t)) }
/// Turns the other differences between two moments into words for the screen.
pub fn diff(l: &Lang, r: &Rules, a: &Sheet, b: &Sheet) -> Vec<String> { passing(l, r, a, b).into_iter().map(|x| x.full).collect() }
pub fn passing(l: &Lang, r: &Rules, a: &Sheet, b: &Sheet) -> Vec<Change> {
    let new = |kind, name: &str, label: &str, text: String, full: String| Change { kind, name: name.into(), label: label.into(), text, why: String::new(), full };
    let mut out = Vec::new();
    // a value that only rose with its limit was announced with the limit
    let moved = |now: (i64, i64), max: (i64, i64)| now.0 != now.1 && now.1 - now.0 != max.1 - max.0;
    if moved((a.body, b.body), (a.body_max, b.body_max)) { out.push(new("body", l.word("body_name"), l.word("body_name"), format!("{} → {}", a.body, b.body), l.say("diff_body", &[("a", &a.body), ("b", &b.body)]))); }
    for (x, y) in a.gauges.iter().zip(&b.gauges) { if !y.moves && moved((x.now, y.now), (x.max, y.max)) { out.push(new("gauge", &y.id, &y.id, format!("{} → {}", x.now, y.now), format!("{} {} → {}", x.id, x.now, y.now))); } }
    if a.purse != b.purse { let (more, sum) = (b.purse > a.purse, money(l, r, (b.purse - a.purse).abs())); out.push(new("money", "", l.word("notice_money"), format!("{}{sum}", if more { '+' } else { '−' }), l.say(if more { "diff_gain" } else { "diff_spend" }, &[("what", &sum)]))); }
    let have = |s: &Sheet, name: &str| s.items.iter().find(|x| x.name == name).map_or(0, |x| x.count);
    for i in &b.items { let had = have(a, &i.name); if i.count > had { let what = count(l, &i.name, i.count - had); out.push(new("item", &i.name, l.word("notice_item"), what.clone(), l.say("diff_gain", &[("what", &what)]))); } }
    for i in &a.items { let has = have(b, &i.name); if has < i.count { let what = count(l, &i.name, i.count - has); out.push(new("loss", &i.name, l.word("notice_loss"), what.clone(), l.say("diff_lose", &[("what", &what)]))); } }
    out.extend(tied(a, b).map(|t| new("tie", &t.who, &t.who, t.full(), format!("{}: {}", t.who, t.full()))));
    out.extend(b.goals.iter().filter(|g| !a.goals.contains(g)).map(|g| new("goal", g, l.word("notice_goal"), g.clone(), l.say("diff_goal", &[("what", g)]))));
    out.extend(a.goals.iter().filter(|g| !b.goals.contains(g)).map(|g| new("ended", g, l.word("notice_ended"), g.clone(), l.say("diff_done", &[("what", g)]))));
    out
}
