//! Adventure rules. Counts dice, body, money, items, time and growth. A model names the kind; numbers change only here.
use crate::{lang::Lang, schema::*};

const DAY: i64 = 24 * 60;

pub fn fresh(r: &Rules, spot: &str) -> Sheet {
    let mut items: Vec<Item> = Vec::new();
    for x in &r.items { add(&mut items, x, 1, usize::MAX); }
    Sheet {
        minutes: 0, spot: spot.into(), body: r.body, body_max: r.body, purse: r.purse, items,
        stats: r.stats.iter().map(|s| (s.id.clone(), s.start)).collect(), practice: Default::default(), marks: vec![], goals: vec![], ties: vec![],
    }
}

/// Decides whether it works. The same dice give the same result. `dice` is two numbers from 1 to 100.
pub fn rule(s: &Sheet, a: &Attempt, dice: [i64; 2]) -> Ruling {
    let stat = s.stats.iter().find(|x| x.0 == a.stat).map_or(10, |x| x.1);
    let base = match a.difficulty { Difficulty::Easy => 80, Difficulty::Normal => 60, Difficulty::Hard => 40, Difficulty::Reckless => 20 };
    let worn = if s.body * 10 < s.body_max * 3 { 10 } else { 0 }; // a bad wound makes everything a little harder
    let chance = (base + (stat - 10) * 4 - worn).clamp(5, 95);
    let roll = dice[0];
    let tier = if roll * 10 <= chance { Tier::Great } else if roll <= chance { Tier::Success } else if roll <= chance + 20 { Tier::Cost } else { Tier::Fail };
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
    let name: String = name.trim().chars().take(most).collect();
    let by = by.clamp(-999, 999);
    if let Some(i) = items.iter_mut().find(|i| i.name == name) { i.count += by; }
    else if by > 0 && !name.is_empty() && items.len() < 60 { items.push(Item { name, count: by }); }
    items.retain(|i| i.count > 0);
}
fn lines(l: &Lang, xs: &[String], most: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for x in xs { let x: String = x.trim().chars().take(l.room(60)).collect(); if !x.is_empty() && !out.contains(&x) { out.push(x); } }
    out.truncate(most);
    out
}

/// Adds the changes read from the answer. Spending more than the purse holds is dropped, and items nobody has can't be lost.
pub fn apply(l: &Lang, r: &Rules, s: &mut Sheet, t: Option<&Tally>) {
    let fell = s.body == 0 && s.body_max > 0;
    if let Some(t) = t {
        s.minutes += t.minutes.clamp(1, 14 * DAY);
        if !t.spot.trim().is_empty() { s.spot = t.spot.trim().chars().take(l.room(40)).collect(); }
        let sum = t.coins.iter().filter_map(|c| r.coins.iter().find(|x| x.id == c.name).map(|x| x.worth.saturating_mul(c.by))).fold(0i64, i64::saturating_add);
        if let Some(purse) = s.purse.checked_add(sum).filter(|x| *x >= 0) { s.purse = purse; }
        for i in &t.items { add(&mut s.items, &i.name, i.by, l.room(40)); }
        s.marks = lines(l, &t.marks, 5);
        s.goals.retain(|g| !t.done.iter().any(|d| d.trim() == g));
        let all: Vec<String> = s.goals.iter().chain(&t.goals).cloned().collect();
        s.goals = lines(l, &all, 6);
        for x in lines(l, &t.ties.iter().map(|x| x.who.clone()).collect::<Vec<_>>(), 12) {
            let Some(text) = t.ties.iter().rev().find(|y| y.who.trim() == x).map(|y| y.text.trim().chars().take(l.room(30)).collect::<String>()).filter(|y| !y.is_empty()) else { continue };
            s.ties.retain(|y| y.who != x); // whoever changed last goes to the end
            s.ties.push(Tie { who: x, text });
        }
        s.ties.drain(..s.ties.len().saturating_sub(12));
        let heal = match t.rest { Rest::None => 0, Rest::Some => 15, Rest::Full => 60 };
        s.body = (s.body + s.body_max * heal / 100).min(s.body_max);
    }
    if fell { s.body = s.body.max(s.body_max / 5); } // collapsing doesn't end the story
}

pub fn money(l: &Lang, r: &Rules, purse: i64) -> String {
    let mut left = purse;
    let parts: Vec<String> = r.coins.iter().filter_map(|c| { let n = left / c.worth; left %= c.worth; (n > 0).then(|| format!("{} {n}", c.id)) }).collect();
    if parts.is_empty() { l.word("nothing").into() } else { parts.join(" ") }
}
pub fn clock(l: &Lang, r: &Rules, s: &Sheet) -> String {
    let now = r.starts().unwrap_or(0) + s.minutes;
    l.say("clock", &[("day", &(now / DAY + 1)), ("time", &format!("{:02}:{:02}", now % DAY / 60, now % 60))])
}
fn part_of_day<'a>(l: &'a Lang, r: &Rules, s: &Sheet) -> &'a str {
    let part = match (r.starts().unwrap_or(0) + s.minutes) % DAY / 60 { 0..=4 => 0, 5..=7 => 1, 8..=11 => 2, 12..=16 => 3, 17..=19 => 4, _ => 5 };
    &l.list("day")[part]
}
fn count(l: &Lang, name: &str, n: i64) -> String {
    if n > 1 { l.say("count", &[("name", &name), ("n", &n)]) } else { name.into() }
}
pub fn describe(l: &Lang, r: &Rules, s: &Sheet) -> String {
    let list = |xs: &[String]| if xs.is_empty() { l.word("nothing").to_string() } else { xs.join(", ") };
    let items: Vec<String> = s.items.iter().map(|i| count(l, &i.name, i.count)).collect();
    let stats: Vec<String> = s.stats.iter().map(|(k, n)| format!("{k} {n}")).collect();
    let ties: Vec<String> = s.ties.iter().map(|t| format!("{}({})", t.who, t.text)).collect();
    let mut out = vec![l.say("when", &[("clock", &clock(l, r, s)), ("part", &part_of_day(l, r, s)), ("spot", &s.spot)])];
    if s.body_max > 0 { out.push(l.say("body", &[("now", &s.body), ("max", &s.body_max)])); }
    if !stats.is_empty() { out.push(l.say("stats", &[("list", &stats.join(", "))])); }
    if !r.coins.is_empty() { out.push(l.say("money", &[("money", &money(l, r, s.purse))])); }
    out.extend([("items", &items), ("marks", &s.marks), ("goals", &s.goals), ("ties", &ties)].map(|(k, xs)| l.say(k, &[("list", &list(xs))])));
    out.iter().map(|x| format!("- {x}")).collect::<Vec<_>>().join("\n")
}

/// Turns a roll into words for the narrator.
pub fn verdict(l: &Lang, r: &Ruling, s: &Sheet) -> String {
    let how = l.word(match r.tier { Tier::Great => "great", Tier::Success => "success", Tier::Cost => "cost", Tier::Fail => "fail" });
    let hurt = if s.body == 0 && s.body_max > 0 { l.word("collapse") } else if r.hurt == 0 { "" } else {
        l.word(match r.hurt * 100 / s.body_max.max(1) { 0..=5 => "hurt_light", 6..=14 => "hurt_some", _ => "hurt_bad" })
    };
    format!("{}\n{how}{hurt}", l.say("verdict", &[("stat", &r.stat)]))
}

/// Turns the difference between two moments into words for the screen.
pub fn diff(l: &Lang, r: &Rules, a: &Sheet, b: &Sheet) -> Vec<String> {
    let mut out = Vec::new();
    for ((k, x), (_, y)) in a.stats.iter().zip(&b.stats) { if x != y { out.push(format!("{k} {x} → {y}")); } }
    if a.body != b.body { out.push(l.say("diff_body", &[("a", &a.body), ("b", &b.body)])); }
    if a.purse != b.purse { out.push(l.say(if b.purse > a.purse { "diff_gain" } else { "diff_spend" }, &[("what", &money(l, r, (b.purse - a.purse).abs()))])); }
    let have = |s: &Sheet, name: &str| s.items.iter().find(|x| x.name == name).map_or(0, |x| x.count);
    for i in &b.items { let had = have(a, &i.name); if i.count > had { out.push(l.say("diff_gain", &[("what", &count(l, &i.name, i.count - had))])); } }
    for i in &a.items { let has = have(b, &i.name); if has < i.count { out.push(l.say("diff_lose", &[("what", &count(l, &i.name, i.count - has))])); } }
    out.extend(b.ties.iter().filter(|t| !a.ties.contains(t)).map(|t| format!("{}: {}", t.who, t.text)));
    out.extend(b.goals.iter().filter(|g| !a.goals.contains(g)).map(|g| l.say("diff_goal", &[("what", g)])));
    out.extend(a.goals.iter().filter(|g| !b.goals.contains(g)).map(|g| l.say("diff_done", &[("what", g)])));
    out
}
