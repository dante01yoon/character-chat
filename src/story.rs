//! The rules of a story. Never calls a model.
use std::collections::HashSet;

use anyhow::{Result, bail};

use crate::{lang::Lang, schema::*, sheet};

pub fn uniq<T: PartialEq + Clone>(xs: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut out = Vec::new();
    for x in xs { if !out.contains(&x) { out.push(x); } }
    out
}

/// Makes a copy of the world changed to fit the chosen way to play. The session stores this copy.
pub fn stage(world: &World, setup: &Setup) -> Result<World> {
    let mut w = world.clone();
    let (l, as_) = (world.lang(), setup.as_.as_deref());
    for x in setup.with.iter().flatten().map(String::as_str).chain(as_) { if w.character(x).is_none() { bail!("This world has no character \"{x}\"."); } }
    let scene = setup.scene.as_deref().map(str::trim).filter(|x| !x.is_empty());
    if scene.is_some_and(|x| x.chars().count() > 1000) { bail!("The place or situation can be up to 1000 letters."); }
    let alone = setup.with.is_some() && scene.is_some(); // a place outside the story has neither the world's places nor the facts found only there
    if let Some(with) = &setup.with {
        if with.is_empty() { bail!("Choose who to call."); }
        let keep = |id: &str| with.iter().any(|x| x == id) || as_ == Some(id);
        w.characters.retain(|c| keep(&c.id));
        for f in &mut w.facts { if alone { f.places.clear(); } f.known_by.retain(|x| keep(x)); }
        w.facts.retain(|f| !f.places.is_empty() || !f.known_by.is_empty());
        let facts: HashSet<String> = w.facts.iter().map(|f| f.id.clone()).collect();
        for c in &mut w.characters {
            if alone || with.contains(&c.id) { c.act = None; }
            for b in &mut c.beliefs { b.contradicted_by.retain(|x| facts.contains(x)); }
            for l in &mut c.lies { l.exposed_by.retain(|x| facts.contains(x)); }
        }
        w.start.present = uniq(with.iter().cloned());
        if alone { w.events.clear(); w.acts.clear(); w.rules = None; }
        w.events.retain(|e| e.who.as_deref().is_none_or(keep));
    }
    w.events.retain(|e| e.who.is_none() || e.who.as_deref() != as_);
    if let Some(scene) = scene {
        let here = Place { id: format!("{}-{}", l.word("here_id"), w.places.len()), name: l.word("here").into(), text: scene.into(), sight: None };
        w.start.place = here.id.clone();
        if alone { w.places.clear(); }
        w.places.push(here);
        w.opening = scene.into();
    } else if as_.is_some() || setup.with.is_some() {
        w.opening = w.place(&w.start.place).map(|p| p.text.clone()).unwrap_or_default();
    }
    w.start.present.retain(|x| Some(x.as_str()) != as_);
    if !w.characters.iter().any(|c| Some(c.id.as_str()) != as_) { bail!("There has to be at least one other character to talk to."); }
    if let Some(me) = setup.me.as_deref().map(str::trim).filter(|x| !x.is_empty()) {
        if w.rules.as_ref().is_none_or(|r| r.hero.is_none()) { bail!("This world doesn't take a story of your own."); }
        if me.chars().count() > 1500 { bail!("Your story can be up to 1500 letters."); }
    }
    if !setup.points.is_empty() {
        let Some(r) = &mut w.rules else { bail!("This world has no stats.") };
        if setup.points.values().any(|n| *n < 0) || setup.points.values().sum::<i64>() > r.points { bail!("You can spread {} points in total.", r.points); }
        for (id, n) in &setup.points {
            let Some(s) = r.stats.iter_mut().find(|s| &s.id == id) else { bail!("There is no stat \"{id}\".") };
            s.start += n;
        }
    }
    Ok(w)
}

impl Game {
    pub fn lang(&self) -> &'static Lang {
        self.world.lang()
    }
    pub fn cast(&self) -> impl Iterator<Item = &Character> {
        self.world.characters.iter().filter(|c| Some(&c.id) != self.as_.as_ref())
    }
    /// The characters the story has reached. The rest aren't in it yet.
    pub fn on_stage(&self, s: &State) -> impl Iterator<Item = &Character> {
        self.cast().filter(|c| c.act.as_ref().is_none_or(|x| self.world.acts.iter().take(s.act + 1).any(|a| &a.id == x)))
    }
    /// Whether a fact belongs to the story so far. One known only to people who haven't come in yet would give them away.
    pub fn in_play(&self, s: &State, f: &Fact) -> bool {
        f.known_by.is_empty() || self.as_.as_ref().is_some_and(|me| f.known_by.contains(me)) || self.on_stage(s).any(|c| f.known_by.contains(&c.id))
    }
    /// The act the calendar calls for, when time has run ahead of the story line.
    pub fn due(&self, s: &State) -> Option<usize> {
        let day = sheet::day(self.world.rules.as_ref()?, s.sheet.as_ref()?);
        self.world.acts.iter().rposition(|a| a.day.is_some_and(|d| d <= day)).filter(|n| *n > s.act)
    }
    /// The next act keeps to its day even if this one is done early, or a ship that comes in May would be there in March.
    fn early(&self, s: &State) -> bool {
        let day = self.world.rules.as_ref().zip(s.sheet.as_ref()).map_or(0, |(r, x)| sheet::day(r, x));
        self.world.acts.get(s.act + 1).and_then(|a| a.day).is_some_and(|d| d > day)
    }
    /// What the acts the calendar passed over were about and nobody settled in front of the player.
    fn missed(&self, before: &State, s: &State, j: &Judgement) -> Vec<&str> {
        self.acts().enumerate().take(s.act).skip(before.act).flat_map(|(i, a)| a.until.iter().enumerate().filter(move |(k, _)| i > before.act || !before.met.contains(&(k + 1)) && !j.met.iter().any(|m| m.n == k + 1))).map(|x| x.1.as_str()).collect()
    }
    pub fn cast_ids(&self) -> Vec<String> {
        self.cast().map(|c| c.id.clone()).collect()
    }
    pub fn name_of<'a>(&'a self, id: Option<&'a str>) -> &'a str {
        match id { None => self.lang().word("narration"), Some(id) => self.world.character(id).map_or(id, |c| &c.name) }
    }
    pub fn player_name(&self) -> &str {
        self.as_.as_deref().map_or(self.lang().word("player"), |x| self.name_of(Some(x)))
    }
    /// The acts of the world, each as it was last written for this player, then the ones made as the player went on.
    pub fn acts(&self) -> impl Iterator<Item = &Act> {
        let made = || self.turns.iter().filter_map(|t| t.review.as_ref()?.act.as_ref());
        self.world.acts.iter().map(move |a| made().filter(|x| x.id == a.id).last().unwrap_or(a)).chain(made().filter(|x| !self.planned(x)))
    }
    /// Whether an act stands in the world, and was only written anew.
    fn planned(&self, x: &Act) -> bool { self.world.acts.iter().any(|a| a.id == x.id) }
    pub fn act(&self, s: &State) -> Option<&Act> { self.acts().take(s.acts).nth(s.act) }
    /// The act that opens in the answer between these two states.
    pub fn opens(&self, before: &State, after: &State) -> Option<&Act> {
        let own = self.world.acts.len();
        let made = before.act_turns == 0 && before.act >= own && self.act(before).is_some() && !after.out; // made after the last answer, so this one opens it
        self.act(after).filter(|_| made || after.act > before.act && after.act < own)
    }
    /// The player comes to a place the story hasn't shown yet. The opening shows the first one.
    pub fn first_time(&self, before: &State, now: &State) -> bool { before.place != now.place && !now.out && now.place != self.world.start.place && self.turns.iter().all(|t| t.place != now.place) }
    /// The acts so far are behind the player and the next one isn't made yet.
    pub fn between(&self, s: &State) -> bool { !self.world.acts.is_empty() && self.act(s).is_none() }
    /// The story line has come to its end, because the world says it ends with the last act. The player may still go on.
    pub fn over(&self, s: &State) -> bool { self.between(s) && self.world.rules.as_ref().is_some_and(Rules::ends) }
    /// A copy with only the first n turns.
    pub fn until(&self, n: usize) -> Game {
        Game { turns: self.turns[..n].to_vec(), world: self.world.clone(), as_: self.as_.clone(), from: self.from.clone(), me: self.me.clone(), drawn: self.drawn.clone() }
    }
}

pub fn start(g: &Game) -> State {
    let w = &g.world;
    State {
        place: w.start.place.clone(), present: w.start.present.clone(), out: false,
        found: w.facts.iter().filter(|f| g.as_.as_ref().is_some_and(|me| f.known_by.contains(me))).map(|f| f.id.clone()).collect(),
        asked: vec![], progress: Default::default(), used: Default::default(), covers: Default::default(), exposed: vec![],
        act: 0, acts: w.acts.len(), act_turns: 0, met: vec![], crisis: None,
        sheet: w.rules.as_ref().map(|r| sheet::fresh(r, w.place(&w.start.place).map_or("", |p| &p.name))),
    }
}
/// State is never stored. It is computed again from the record.
pub fn replay(g: &Game) -> State {
    g.turns.iter().fold(start(g), |s, t| settle(g, step(g, &s, &t.judgement), t))
}

/// The first and last line this character heard. The player's words are line -1. None if they missed the turn.
fn heard(t: &Turn, who: &str) -> Option<(i64, i64)> {
    if !t.witnesses.iter().any(|x| x == who) { return None; }
    let first = if t.judgement.late.as_deref() == Some(who) { t.lines.iter().position(|l| l.speaker.as_deref() == Some(who)).map_or(-1, |i| i as i64) } else { -1 };
    let last = t.review.as_ref().and_then(|r| r.left.iter().find(|l| l.who == who)).map_or(i64::MAX, |l| l.line);
    Some((first, last))
}
pub fn known(g: &Game, who: &str) -> Vec<String> {
    let mut out: Vec<String> = g.world.facts.iter().filter(|f| f.known_by.iter().any(|x| x == who)).map(|f| f.id.clone()).collect();
    for t in &g.turns {
        let Some((first, last)) = heard(t, who) else { continue };
        if first < 0 { out.extend(t.judgement.observed.iter().chain(&t.judgement.presented).cloned()); }
        out.extend(t.review.iter().flat_map(|r| &r.disclosed).filter(|d| d.line >= first && d.line <= last).map(|d| d.fact.clone()));
    }
    uniq(out)
}

/// A turn as a group of characters heard and saw it.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub n: i64,
    pub player: String,
    pub place: String,
    pub lines: Vec<Line>,
    pub notes: Vec<Note>,
}
/// Keeps only the turns and lines that everyone in `who` heard. All of them if `who` is empty.
pub fn visible(g: &Game, who: &[String]) -> Vec<Seen> {
    g.turns.iter().enumerate().filter_map(|(i, t)| {
        let spans = who.iter().map(|w| heard(t, w)).collect::<Option<Vec<_>>>()?;
        let (first, last) = spans.iter().fold((-1, i64::MAX), |(a, b), (x, y)| (a.max(*x), b.min(*y)));
        let inside = |k: i64| k >= first && k <= last;
        Some(Seen {
            n: i as i64 + 1, place: t.place.clone(),
            player: if first < 0 { t.player.clone() } else { g.lang().word("missed").into() },
            lines: t.lines.iter().enumerate().filter(|(k, _)| inside(*k as i64)).map(|(_, l)| l.clone()).collect(),
            notes: t.review.iter().flat_map(|r| &r.notes).filter(|n| inside(n.line)).cloned().collect(),
        })
    }).collect()
}
pub fn transcript(g: &Game, seen: &[Seen]) -> String {
    if seen.is_empty() { g.lang().word("no_record").into() } else { rows(g, seen).join("\n\n") }
}
/// Each turn as text.
pub fn rows(g: &Game, seen: &[Seen]) -> Vec<String> {
    let (l, mut prev) = (g.lang(), 0);
    seen.iter().map(|t| {
        let gap = if t.n > prev + 1 && prev != 0 { format!("{}\n", l.word("gap")) } else { String::new() };
        prev = t.n;
        let lines: Vec<String> = t.lines.iter().map(|l| format!("{}: {}", g.name_of(l.speaker.as_deref()), l.text)).collect();
        format!("{gap}[{} | {}]\n{}: {}\n{}", t.n, g.world.place(&t.place).map_or(t.place.as_str(), |p| &p.name), g.player_name(), t.player, lines.join("\n"))
    }).collect()
}

/// What the player has settled. Only what all these characters heard, the last five.
pub fn settled(g: &Game, who: &[String]) -> Vec<String> {
    let mut xs: Vec<String> = visible(g, who).iter().filter_map(|t| g.turns[t.n as usize - 1].judgement.settled.clone().filter(|x| !x.is_empty() && t.player.contains(x.as_str()))).collect();
    xs.split_off(xs.len().saturating_sub(5))
}
/// Characters who left and haven't met the player since.
fn away(g: &Game) -> HashSet<&str> {
    let mut out = HashSet::new();
    for t in &g.turns {
        for x in &t.judgement.present { out.remove(x.as_str()); }
        out.extend(t.judgement.gone.iter().map(String::as_str));
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct Beat {
    pub id: String,
    pub who: Option<String>,
    pub text: String,
}
pub fn is_broken(s: &State, b: &Belief) -> bool {
    passed(s, &b.id) >= b.objections.len()
}
pub fn passed(s: &State, id: &str) -> usize {
    s.progress.get(id).copied().unwrap_or(0)
}
/// How the crisis ends this turn: true if the player dealt with it, false if time ran out. None if it goes on or there is none.
pub fn crisis_end(s: &State, j: &Judgement) -> Option<bool> {
    let left = s.crisis.as_ref()?.left;
    if j.handled || j.exit { Some(true) } else { (left <= 1).then_some(false) }
}
/// What could happen now. The author's events come first; the rest are made from characters and beliefs, which every world has.
pub fn beats(g: &Game, s: &State) -> Vec<Beat> {
    let (w, l) = (&g.world, g.lang());
    let used: HashSet<&str> = g.turns.iter().flat_map(|t| t.judgement.event.iter().chain(&t.judgement.stale)).map(String::as_str).collect();
    let gone = away(g);
    let to_come: Vec<&str> = g.cast().filter(|c| !g.on_stage(s).any(|x| x.id == c.id)).map(|c| c.id.as_str()).collect();
    let ok = |b: &Beat| !used.contains(b.id.as_str()) && !b.who.as_deref().is_some_and(|x| gone.contains(x) || to_come.contains(&x));
    // what an earlier act never got to can still happen, after what belongs to this one. The judge drops what no longer fits. An old emergency would come out of nowhere
    let at = |e: &Event| e.act.as_ref().map_or(Some(s.act), |x| w.acts.iter().position(|a| &a.id == x));
    let (mine, late): (Vec<&Event>, Vec<&Event>) = w.events.iter().filter(|e| at(e).is_some_and(|n| n == s.act || n < s.act && e.crisis.is_none())).partition(|e| at(e) == Some(s.act));
    let mut out: Vec<Beat> = mine.into_iter().chain(late).map(|e| Beat { id: e.id.clone(), who: e.who.clone(), text: e.text.clone() }).filter(&ok).take(if waits(w) { 12 } else { 2 }).collect();
    if w.rules.is_some() { return out; } // where anything goes, the player's deeds and their aftermath drive the story
    let met: HashSet<&str> = w.start.present.iter().chain(g.turns.iter().flat_map(|t| &t.judgement.present)).map(String::as_str).collect();
    let raised: HashSet<&str> = g.turns.iter().filter_map(|t| t.review.as_ref()).flat_map(|r| &r.raised).map(String::as_str).collect();
    out.extend(g.cast().filter(|c| !met.contains(c.id.as_str())).map(|c| Beat {
        id: format!("{}:{}", l.word("meet_id"), c.id), who: Some(c.id.clone()),
        text: l.say("meet", &[("name", &c.name), ("wants", &c.wants)]),
    }).filter(&ok).take(2));
    out.extend(g.cast().flat_map(|c| c.beliefs.iter().map(move |b| (c, b))).filter(|(_, b)| !raised.contains(b.id.as_str()) && !is_broken(s, b)).map(|(c, b)| Beat {
        id: format!("{}:{}", l.word("belief_id"), b.id), who: Some(c.id.clone()),
        text: l.say("worry", &[("belief", &b.text), ("name", &c.name), ("objection", &b.objections[passed(s, &b.id)])]),
    }).filter(&ok).take(2));
    out
}
/// Whether events wait for the player. Then more of them are laid out at once, so one nobody goes near doesn't block the rest.
fn waits(w: &World) -> bool { w.rules.as_ref().is_some_and(Rules::waits) }
/// How many turns in a row brought nothing new. The opening counts as one, so something happens by the second answer.
pub fn quiet(g: &Game) -> usize {
    let mut seen = HashSet::new();
    let mut n = 1;
    for t in &g.turns {
        let before = seen.len();
        seen.extend(t.judgement.event.iter().chain(&t.judgement.observed).filter(|x| !x.is_empty()));
        if let Some(r) = &t.review { seen.extend(r.disclosed.iter().map(|d| &d.fact).chain(&r.raised).filter(|x| !x.is_empty())); }
        n = if seen.len() > before { 0 } else { n + 1 };
    }
    n
}

/// Removes whatever in the judgement breaks the rules.
pub fn check(g: &Game, s: &State, j: &Judgement, said: &str) -> Judgement {
    let (w, l) = (&g.world, g.lang());
    let is = |b: &Beat, kind: &str| b.id.strip_prefix(l.word(kind)).is_some_and(|x| x.starts_with(':'));
    let free = w.rules.is_some();
    let people = g.cast_ids();
    let place = if w.place(&j.place).is_some() { j.place.clone() } else { s.place.clone() };
    let only = |xs: &[String], of: &[String]| uniq(xs.iter().filter(|x| of.contains(x)).cloned());
    let present = only(&j.present, &people);
    let hearers = only(&j.hearers, &present);
    let observed: Vec<String> = uniq(j.observed.iter().filter(|x| w.fact(x).is_some_and(|f| f.places.contains(&place)) && !s.found.contains(x)).cloned());
    // if the player just says "yeah" the judge leaves speakers empty, and a scene with people in it but nobody talking stalls the conversation
    let last = g.turns.last().and_then(|t| t.judgement.speakers.iter().find(|x| hearers.contains(x))).or(hearers.first());
    let mut speakers: Vec<String> = only(&j.speakers, &hearers).into_iter().take(2).collect();
    if speakers.is_empty() && observed.is_empty() && !free { speakers.extend(last.cloned()); }
    let mine: Vec<&Character> = g.cast().filter(|c| hearers.contains(&c.id)).collect();
    let is_belief = |x: &String| mine.iter().any(|c| c.beliefs.iter().any(|b| &b.id == x));
    let is_lie = |x: &String| mine.iter().any(|c| c.lies.iter().any(|l| &l.id == x));
    let can_tell: Vec<String> = speakers.iter().flat_map(|x| known(g, x)).collect();
    let done = j.settled.clone().filter(|x| !x.is_empty() && said.contains(x.as_str()));
    let gone = only(&j.gone, &present);
    let now = beats(g, s);
    let stale: Vec<String> = uniq(j.stale.iter().filter(|x| now.iter().any(|b| &b.id == *x)).cloned());
    // raising objections and excuses after "you win" or "let's drop it" makes someone who argues even when they got their way
    let presented = only(&j.presented, &s.found);
    let answered: Vec<String> = uniq(j.answered.iter().filter(|x| is_belief(x) && s.asked.contains(x)).cloned());
    let pressed: Vec<String> = if done.is_some() { vec![] } else { uniq(j.pressed.iter().filter(|x| is_belief(x) || is_lie(x)).cloned()) };
    // while the player digs or opens up (no event chosen) nothing interrupts, but if it goes nowhere for long something happens. One-word answers make it happen sooner
    let digging = !(presented.is_empty() && answered.is_empty() && pressed.is_empty() && observed.is_empty());
    let asked_cut = j.cut.as_deref().is_some_and(|x| !x.is_empty());
    let all: Vec<&Beat> = now.iter().filter(|b| {
        let who = b.who.as_ref();
        !stale.contains(&b.id) && !who.is_some_and(|x| gone.contains(x))
            // a third person walking in on two turns the scene into a queue where each states their business
            && (asked_cut || !(is(b, "meet_id") && present.len() > 1) && !(is(b, "belief_id") && !who.is_some_and(|x| present.contains(x))))
    }).collect();
    let exit = j.exit && !s.out;
    let out = exit || (s.out && present.is_empty()); // neither events nor characters follow someone who left
    let next = j.cut.clone().filter(|x| !exit && l.list("cuts").contains(x));
    let short = !said.is_empty() && said.trim().chars().count() < l.room(12) && !digging;
    let patience = match (free, now.iter().any(|b| Some(&b.id) == j.event.as_ref())) { (true, chosen) if waits(w) => if chosen { 1 } else { usize::MAX }, (true, true) => if w.plotted() { 3 } else { 5 }, (true, false) => if w.plotted() { 6 } else { 8 }, _ if short => 1, (_, false) => 4, _ if digging => 4, _ => 2 };
    let until = g.act(s).map_or(0, |a| a.until.len());
    let met: Vec<Met> = j.met.iter().filter(|m| (1..=until).contains(&m.n) && !m.proof.trim().is_empty() && !s.met.contains(&m.n)).cloned().collect();
    let finished = until > 0 && (1..=until).all(|n| s.met.contains(&n) || met.iter().any(|m| m.n == n)) && s.act_turns >= 5 && s.crisis.is_none() && !g.early(s) || s.crisis.is_none() && g.due(s).is_some();
    let beat = if out || finished || s.crisis.is_some() || !(next.is_some() || done.is_none() && quiet(g) >= patience) { None } else { all.iter().find(|b| Some(&b.id) == j.event.as_ref()).or(all.first().filter(|_| !waits(w))).copied() };
    let late = beat.and_then(|b| b.who.clone()).filter(|x| !free && !hearers.contains(x)); // someone in the room who missed a whisper doesn't get what was said before
    // if someone who just left opened the next scene, the farewell would never have happened. With nobody to open it, time doesn't skip
    let opener = beat.and_then(|b| b.who.as_ref()).or_else(|| speakers.iter().chain(&hearers).find(|x| !gone.contains(x))).cloned();
    let cut = next.filter(|_| !free && (opener.is_some() || speakers.is_empty())); // in an adventure the narrator lets time pass
    // in an adventure the narrator plays everyone at once. It doesn't know the secrets, so only a character whose secret was touched speaks for themselves
    if free { speakers.retain(|x| w.character(x).is_some_and(|c| {
        let mine = known(g, x);
        c.beliefs.iter().any(|b| pressed.contains(&b.id) || answered.contains(&b.id) || b.contradicted_by.iter().any(|f| presented.contains(f)))
            || c.lies.iter().any(|l| pressed.contains(&l.id) || l.exposed_by.iter().any(|f| presented.contains(f) || observed.contains(f)))
            || j.allowed.iter().any(|f| mine.contains(f) && !s.found.contains(f))
    })); }
    let mut lead: Vec<String> = if free { speakers.clone() } else if cut.is_some() { speakers.first().cloned().into_iter().chain(opener).collect() } // the one who closes a scene may also open the next
        else if let Some(who) = beat.and_then(|b| b.who.clone()) { uniq(speakers.first().cloned().into_iter().chain([who])) }
        else { speakers.clone() };
    let attempt = j.attempt.clone().filter(|a| !exit && w.rules.as_ref().is_some_and(|r| r.stats.iter().any(|x| x.id == a.stat)));
    let action = if free { (j.action || attempt.is_some()) && !exit } else { j.action && observed.is_empty() && cut.is_none() && !exit };
    // a silent listener joins in. Left to the judge, the player ends up talking to one person only. It waits longer while the player is digging into someone
    let wait = if digging { 4 } else { 2 };
    let recent = |n: usize| &g.turns[g.turns.len().saturating_sub(n)..];
    let still = free || cut.is_some() || exit || done.is_some() || recent(2).iter().any(|t| t.judgement.settled.as_deref().is_some_and(|x| !x.is_empty())) || lead.len() != 1 || g.turns.len() < wait - 1;
    if !still && let Some(x) = hearers.iter().find(|x| !lead.contains(x) && !recent(wait).iter().any(|t| t.judgement.speakers.contains(x))) { lead.push(x.clone()); }
    Judgement {
        underlying: j.underlying.clone(), rest: j.rest.clone().filter(|_| !free), recall: j.recall.clone(), ruling: None, attempt,
        tension: if done.is_some() || exit { None } else { j.tension.clone() },
        present: late.iter().fold(present.clone(), |mut xs, x| { if !xs.contains(x) { xs.push(x.clone()); } xs }),
        allowed: uniq(j.allowed.iter().filter(|x| w.fact(x).is_some() && can_tell.contains(x)).cloned()),
        unsure: uniq(j.unsure.iter().filter(|x| *x == l.word("narrator") || speakers.contains(x)).cloned()),
        event: beat.map(|b| b.id.clone()), speakers: lead, settled: done, pressed: if exit { vec![] } else { pressed },
        met, finished, handled: j.handled && s.crisis.is_some(),
        cut, exit, action, place, hearers, presented, answered, observed, late, gone, stale,
    }
}

/// Applied before speaking.
pub fn step(g: &Game, s: &State, j: &Judgement) -> State {
    let mut next = s.clone();
    next.place = j.place.clone();
    next.out = j.exit || (s.out && j.present.is_empty());
    next.present = if j.exit { vec![] } else { j.present.iter().filter(|x| !j.gone.contains(x)).cloned().collect() };
    next.found = uniq(s.found.iter().chain(&j.observed).cloned());
    let mut fell = false; // two beliefs never fall in the same turn
    for c in g.cast().filter(|c| j.hearers.contains(&c.id)) {
        for b in c.beliefs.iter().filter(|b| !is_broken(s, b)) {
            let used = s.used.get(&b.id).cloned().unwrap_or_default();
            let fresh: Vec<String> = j.presented.iter().filter(|f| b.contradicted_by.contains(f) && !used.contains(f)).cloned().collect();
            if fresh.is_empty() && !j.answered.contains(&b.id) { continue; }
            let to = passed(s, &b.id) + 1;
            if to >= b.objections.len() { if fell { continue; } fell = true; }
            next.progress.insert(b.id.clone(), to);
            next.used.insert(b.id.clone(), used.into_iter().chain(fresh).collect());
            next.asked.retain(|x| x != &b.id);
        }
        for l in &c.lies { if !next.exposed.contains(&l.id) && l.exposed_by.iter().any(|f| j.presented.contains(f) || j.observed.contains(f)) { next.exposed.push(l.id.clone()); } }
    }
    if let (Some(sheet), Some(r)) = (&mut next.sheet, &j.ruling) { sheet::strain(sheet, r); }
    if !next.out { next.act_turns += 1; } // an act made just before the player left still opens when they are back
    next.met = uniq(s.met.iter().copied().chain(j.met.iter().map(|m| m.n)));
    if j.finished && g.act(s).is_some() { (next.act, next.act_turns, next.met) = (g.due(s).unwrap_or(s.act + 1), 0, vec![]); }
    if crisis_end(s, j).is_some() { next.crisis = None; } else if let Some(c) = &mut next.crisis { c.left -= 1; }
    if let Some((e, c)) = j.event.as_ref().and_then(|x| g.world.event(x)).and_then(|e| Some((e, e.crisis.as_ref()?))) { next.crisis = Some(Danger { event: e.id.clone(), left: c.turns }); }
    next
}
/// Applied after speaking.
pub fn settle(g: &Game, mut s: State, t: &Turn) -> State {
    let Some(r) = &t.review else { return s };
    for c in &g.world.characters {
        for l in &c.lies { if r.raised.contains(&l.id) { *s.covers.entry(l.id.clone()).or_default() += 1; } }
        for b in &c.beliefs { if r.raised.contains(&b.id) && !is_broken(&s, b) && !s.asked.contains(&b.id) { s.asked.push(b.id.clone()); } }
    }
    s.found = uniq(s.found.into_iter().chain(r.disclosed.iter().map(|d| d.fact.clone())));
    s.present.retain(|x| !r.left.iter().any(|l| &l.who == x));
    if r.act.as_ref().is_some_and(|x| !g.planned(x)) { (s.acts, s.act_turns) = (s.acts + 1, 0); }
    if let (Some(sheet), Some(rules)) = (&mut s.sheet, &g.world.rules) {
        if let Some(x) = t.judgement.ruling.as_ref().filter(|_| r.tally.as_ref().is_some_and(|t| t.minutes >= 120)) { sheet::learn(sheet, &x.stat, 2); } // hours were spent practising
        let day = sheet::day(rules, sheet);
        sheet::apply(g.lang(), rules, sheet, r.tally.as_ref(), &g.world.characters.iter().map(|c| c.name.as_str()).collect::<Vec<_>>());
        if sheet::day(rules, sheet) > day + 1 { s.crisis = None; } // no emergency waits for days
    }
    s
}
/// Removes values that make no sense from the reread.
pub fn check_review(g: &Game, t: &Turn, mut r: Review) -> Review {
    let spoke: Vec<&str> = t.lines.iter().filter(|l| l.fact.is_none()).filter_map(|l| l.speaker.as_deref()).collect();
    let line = |n: i64| n >= 0 && (n as usize) < t.lines.len();
    let mind = |x: &String| g.world.characters.iter().filter(|c| spoke.contains(&c.id.as_str())).any(|c| c.beliefs.iter().any(|b| &b.id == x) || c.lies.iter().any(|l| &l.id == x));
    r.disclosed.retain(|d| g.world.fact(&d.fact).is_some() && line(d.line));
    r.raised = uniq(r.raised.into_iter().filter(mind));
    r.left.retain(|l| t.witnesses.contains(&l.who) && line(l.line) && !t.lines[l.line as usize + 1..].iter().any(|x| x.speaker.as_ref() == Some(&l.who)));
    r
}

fn list<'a>(out: &mut Vec<String>, title: &str, xs: impl IntoIterator<Item = &'a str>) {
    let rows: Vec<String> = xs.into_iter().map(|x| format!("- {x}")).collect();
    if !rows.is_empty() { out.push(format!("{title}\n{}", rows.join("\n"))); }
}

/// Instructions only the next speaker needs. A hidden truth is left out until it is exposed. With `closing`, this is the turn that closes a scene before time moves on.
pub fn brief(g: &Game, before: &State, s: &State, j: &Judgement, who: Option<&str>, closing: bool) -> String {
    let (w, l) = (&g.world, g.lang());
    let fact = |id: &String| w.fact(id).map_or("", |f| f.text.as_str());
    let mut out: Vec<String> = Vec::new();
    let place = w.place(&s.place);
    out.push(if s.out && !j.exit { l.word("at_out").into() } else { l.say("at", &[("name", &place.map_or("", |p| &p.name)), ("text", &place.map_or("", |p| &p.text))]) });
    out.push(l.say("present", &[("names", &std::iter::once(g.player_name()).chain(j.present.iter().map(|x| g.name_of(Some(x)))).collect::<Vec<_>>().join(", "))]));
    let Some(id) = who else {
        if let Some(x) = place.filter(|_| !s.out).and_then(|p| p.sight.as_deref()) { out.push(l.say(if g.first_time(before, s) { "sight_new" } else { "sight" }, &[("text", &x)])); }
        list(&mut out, l.word("shown"), j.observed.iter().map(fact));
        list(&mut out, l.word("open"), w.facts.iter().filter(|f| g.in_play(s, f) && !s.found.contains(&f.id) && !j.allowed.contains(&f.id)).filter_map(|f| f.open.as_deref()));
        if j.unsure.iter().any(|x| x == l.word("narrator")) { out.push(if w.rules.is_some() { l.word("unsure_free") } else { l.word("unsure_narrator") }.into()); }
        scene(g, before, s, j, who, closing, &mut out);
        return out.join("\n\n");
    };
    let Some(c) = w.character(id) else { return out.join("\n\n") };
    let mine = known(g, id);
    let is_late = j.late.as_deref() == Some(id);
    let kept: Vec<String> = c.beliefs.iter().filter(|b| !is_broken(s, b)).map(|b| l.say("belief", &[("text", &b.text), ("reason", &b.reason)])).collect();
    list(&mut out, l.word("believes"), kept.iter().map(String::as_str));
    list(&mut out, l.word("believed"), c.beliefs.iter().filter(|b| is_broken(before, b)).map(|b| b.text.as_str()));
    list(&mut out, l.word("shared_facts"), s.found.iter().filter(|f| mine.contains(f) && !j.allowed.contains(f)).map(fact));
    list(&mut out, l.word("may_tell"), j.allowed.iter().filter(|f| mine.contains(f)).map(fact));
    if !is_late {
        list(&mut out, l.word("saw"), j.observed.iter().map(fact));
        list(&mut out, l.word("evidence"), j.presented.iter().map(fact));
    }
    if let Some(sheet) = &s.sheet { list(&mut out, l.word("player_marks"), sheet.marks.iter().map(String::as_str)); }
    for b in c.beliefs.iter().filter(|b| !is_broken(before, b)) {
        let (from, to) = (passed(before, &b.id), passed(s, &b.id));
        if !j.pressed.contains(&b.id) && !j.answered.contains(&b.id) && from == to { continue; }
        if is_broken(s, b) { out.push(l.say("breaks", &[("text", &b.text), ("then", &b.when_broken)])); continue; }
        let next = &b.objections[to];
        out.push(l.say("keeps", &[("text", &b.text)]) + &if s.asked.contains(&b.id) {
            l.say("raised", &[("objection", next)])
        } else {
            format!("{}{}", if to > from { l.word("granted") } else { "" }, l.say("raise", &[("objection", next)]))
        });
    }
    for x in &c.lies {
        if s.exposed.contains(&x.id) { out.push(l.say("exposed", &[("says", &x.says), ("truth", &x.truth)])); continue; }
        if !j.pressed.contains(&x.id) { continue; }
        let said: Vec<&str> = std::iter::once(x.says.as_str()).chain(x.covers.iter().map(String::as_str)).collect();
        let told = s.covers.get(&x.id).copied().unwrap_or(0).min(said.len());
        let before = if told > 0 { l.say("said_already", &[("said", &said[..told].join(" / "))]) + "\n" } else { String::new() };
        let now = said.get(told).map_or(l.word("no_cover").to_string(), |x| l.say("cover", &[("text", x)]));
        out.push(format!("{before}{now}\n{}", l.word("no_new_lie")));
    }
    let me = [id.to_string()];
    let fresh = j.settled.as_ref().filter(|_| !is_late);
    let ended: Vec<String> = settled(g, &me).into_iter().chain(fresh.cloned()).collect();
    list(&mut out, l.word("settled"), ended.iter().map(String::as_str));
    if fresh.is_some() { out.push(l.word("settled_now").into()); }
    if let Some(t) = &j.tension {
        let same = |x: &str| x.chars().filter(|c| !c.is_whitespace() && !"\"'“”‘’「」『』".contains(*c)).collect::<String>();
        let earlier = same(&t.earlier);
        if !earlier.is_empty() && visible(g, &me).iter().any(|x| same(&x.player).contains(&earlier)) { out.push(l.say("tension", &[("earlier", &t.earlier)])); }
    }
    if j.unsure.iter().any(|x| x == id) { out.push(l.word("unsure").into()); }
    scene(g, before, s, j, who, closing, &mut out);
    out.join("\n\n")
}

/// After this many turns in one act, a chance to settle it comes to the player now and then, so a story always has a way to its end.
const LONG_ACT: usize = 40;
/// What this answer has to do for the scene: an event, a close, the result of an action.
fn scene(g: &Game, before: &State, s: &State, j: &Judgement, who: Option<&str>, closing: bool, out: &mut Vec<String>) {
    let (w, l) = (&g.world, g.lang());
    let mut say = |x: String| out.push(x);
    let beat = beats(g, before).into_iter().find(|b| Some(&b.id) == j.event.as_ref());
    let mine_now = beat.as_ref().filter(|b| !closing && if w.rules.is_some() { who.is_none() } else { b.who.as_deref().or(j.speakers.first().map(String::as_str)) == who });
    let next = beat.as_ref().filter(|_| mine_now.is_none() && w.rules.is_none()).and_then(|b| b.who.as_deref()).map(|x| g.name_of(Some(x)));
    if j.late.is_some() && j.late.as_deref() == who { say(l.word("arrives").into()); }
    if closing {
        return say(format!("{}{}", if j.exit { l.word("farewell") } else { "" }, l.word("close")));
    }
    if j.exit { return say(l.word("ending").into()); }
    if let (None, Some(rules), Some(sheet)) = (who, &w.rules, &s.sheet) {
        say(format!("{}\n{}", l.word("sheet"), sheet::describe(l, rules, sheet)));
        if let Some(r) = &j.ruling {
            let of = |s: &Sheet| s.stats.iter().find(|x| x.0 == r.stat).map(|x| x.1);
            let grew = if before.sheet.as_ref().and_then(of) < of(sheet) { format!("\n{}", l.say("grows_now", &[("stat", &r.stat)])) } else { String::new() };
            say(sheet::verdict(l, r, sheet) + &grew);
        }
        if before.out && g.opens(before, s).is_none() { say(l.word("acts_after").into()); } // the day after the player called it an end
        else if let Some(a) = g.act(s) { say(l.say(if g.opens(before, s).is_some() { if a.fit { "act_opens_fit" } else { "act_opens" } } else if waits(w) { "act_waits" } else { "act_now" }, &[("title", &a.title), ("text", &a.text)]));
            let missed = if g.opens(before, s).is_some() { g.missed(before, s, j) } else { vec![] };
            if !missed.is_empty() { say(l.say("act_missed", &[("list", &missed.iter().map(|x| format!("- {x}")).collect::<Vec<_>>().join("\n"))])); }
            if s.act_turns >= LONG_ACT && s.act_turns % 10 == 0 && s.crisis.is_none() { say(l.word("act_long").into()); }
        }
        else if g.over(s) { say(l.word(if s.act > before.act { "acts_over" } else { "acts_after" }).into()); }
        else if g.between(s) { say(l.word("acts_go_on").into()); }
        if let Some((d, e)) = before.crisis.as_ref().and_then(|d| Some((d, w.event(&d.event)?))) && let Some(c) = &e.crisis {
            say(match crisis_end(before, j) {
                Some(true) => l.say("crisis_met", &[("title", &c.title)]),
                Some(false) => l.say("crisis_lost", &[("title", &c.title), ("fails", &c.fails)]),
                None => l.say("crisis_on", &[("title", &c.title), ("text", &e.text), ("left", &(d.left - 1))]),
            });
        }
        if let Some(b) = mine_now {
            let rush = if w.event(&b.id).is_some_and(|e| e.crisis.is_some()) { format!("\n{}", l.word("crisis_starts")) } else { String::new() };
            say(format!("{}\n{}{rush}", l.word("event_too"), b.text));
        }
        let names = j.speakers.iter().map(|x| g.name_of(Some(x))).collect::<Vec<_>>().join(", ");
        if !names.is_empty() && !j.action { say(l.say("spoke", &[("names", &names)])); }
        else if !names.is_empty() { say(l.say("speaks_next", &[("names", &names)])); }
        return;
    }
    if who.is_none() && j.action { return say(l.word("outcome").into()); }
    if let Some(cut) = &j.cut { say(l.say("new_scene", &[("cut", cut)])); }
    if mine_now.is_none() && beats(g, s).is_empty() && w.rules.is_none() { say(l.word("winding_down").into()); }
    else if j.cut.is_some() && mine_now.is_none() { say(l.word("quiet_open").into()); }
    if let Some(b) = mine_now {
        say(l.say("event", &[("text", &b.text)]));
    } else if beat.is_none() && let Some(me) = who {
        let at = (g.turns.len().saturating_sub(3)..g.turns.len()).rev().find(|i| g.turns[*i].judgement.event.is_some());
        let live = at.filter(|i| j.settled.is_none() && !g.turns[i + 1..].iter().any(|t| t.judgement.settled.is_some()) && g.turns[*i].witnesses.iter().any(|x| x == me)).and_then(|i| w.events.iter().find(|e| Some(&e.id) == g.turns[i].judgement.event.as_ref()));
        if let Some(e) = live { say(format!("{}\n{}", l.word("event_goes_on"), e.text)); }
    }
    if mine_now.is_none() && j.cut.is_none() && who.is_some() && j.speakers.get(1).map(String::as_str) == who { say(l.word("second").into()); }
    if let Some(next) = next && j.cut.is_none() { say(l.say("short_then", &[("name", &next)])); }
}
