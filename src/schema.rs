//! The shapes of worlds, sessions and model output. docs/DESIGN.md says why.
use std::collections::{BTreeMap, HashSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::lang::Lang;

fn is_id(x: &str) -> bool {
    let mut cs = x.chars();
    cs.next().is_some_and(char::is_alphanumeric) && x.chars().count() <= 40 && cs.all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Belief {
    pub id: String,
    pub text: String,
    /// Why this character would really believe it. Not a straw man
    pub reason: String,
    /// Objections, raised one at a time from the first. The player has to answer one before the next comes up
    pub objections: Vec<String>,
    /// ids of the facts that shake this belief
    pub contradicted_by: Vec<String>,
    /// What only this character would do once the belief falls
    pub when_broken: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Lie {
    pub id: String,
    pub says: String,
    pub truth: String,
    /// Excuses, given in this order when pressed
    pub covers: Vec<String>,
    /// ids of the facts that expose this lie
    pub exposed_by: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Character {
    pub id: String,
    pub name: String,
    /// The introduction everyone knows. No secrets
    pub role: String,
    /// How they talk, and their habits
    pub voice: String,
    pub wants: String,
    /// What a stranger sees at first sight. Used to draw the portrait. Never hint at identity or secrets
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<String>,
    pub beliefs: Vec<Belief>,
    pub lies: Vec<Lie>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub id: String,
    /// The character who causes it. They walk in if they were not there. null for something no person causes, like a noise or a breakdown
    pub who: Option<String>,
    /// Something that happens even if the player does nothing. Only what can be seen and heard, never the answer to a hidden fact
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Start {
    pub place: String,
    pub present: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArtStyle {
    /// The drawing style. No secrets, no plot
    pub style: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Fact {
    pub id: String,
    pub text: String,
    /// ids of the places where looking around reveals it
    pub places: Vec<String>,
    /// ids of the characters who know it from the start
    pub known_by: Vec<String>,
}

/// One stat. 10 is an ordinary person.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stat {
    pub id: String,
    /// What this strength is used for
    pub text: String,
    pub start: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Coin {
    pub id: String,
    /// How many of the smallest coin it is worth. Largest coin first, and the last one is 1
    pub worth: i64,
}

/// Adventure rules. In a world that has them the player may try anything, and the code counts body, money, items and time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rules {
    /// When the story starts, like "21:00"
    pub starts_at: String,
    /// Leave empty to decide nothing by dice
    pub stats: Vec<Stat>,
    /// Points the player spreads over the stats at the start. 0 if stats is empty
    pub points: i64,
    /// How much the body can take at the start. 0 means it is not counted
    pub body: i64,
    /// Leave empty to not count money
    pub coins: Vec<Coin>,
    /// Money at the start, counted in the smallest coin
    pub purse: i64,
    /// Items at the start
    pub items: Vec<String>,
    /// The note shown when players write who they are and what they can do. What they write becomes true in this world. null if strength is built up step by step
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hero: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct World {
    pub title: String,
    /// The first screen. Never decides the player's name, past or feelings
    pub opening: String,
    pub start: Start,
    /// What everyone who lives here knows. No secrets
    pub common: String,
    /// Writing style
    pub style: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<ArtStyle>,
    pub places: Vec<Place>,
    pub facts: Vec<Fact>,
    /// What nobody knows, and what the narrator will not answer either
    pub unknowns: Vec<String>,
    pub characters: Vec<Character>,
    /// They happen in this order
    #[serde(default)]
    pub events: Vec<Event>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<Rules>,
}

impl World {
    /// The language this world is written in. The world file doesn't have to say it.
    pub fn lang(&self) -> &'static Lang {
        Lang::of(&self.common)
    }
    pub fn place(&self, id: &str) -> Option<&Place> {
        self.places.iter().find(|p| p.id == id)
    }
    pub fn fact(&self, id: &str) -> Option<&Fact> {
        self.facts.iter().find(|f| f.id == id)
    }
    pub fn character(&self, id: &str) -> Option<&Character> {
        self.characters.iter().find(|c| c.id == id)
    }

    /// Reads a world and reports everything wrong with it.
    pub fn parse(text: &str) -> Result<World, Vec<String>> {
        let mut de = serde_json::Deserializer::from_str(text);
        let w: World = serde_path_to_error::deserialize(&mut de).map_err(|e| vec![format!("{}: {}", e.path(), e.inner())])?;
        let bad = w.problems();
        if bad.is_empty() { Ok(w) } else { Err(bad) }
    }

    /// Places where the shape is right but the content makes no sense.
    pub fn problems(&self) -> Vec<String> {
        let mut bad = Vec::new();
        let ids = |xs: Vec<&str>| xs.into_iter().map(str::to_string).collect::<Vec<_>>();
        let places = ids(self.places.iter().map(|p| p.id.as_str()).collect());
        let facts = ids(self.facts.iter().map(|f| f.id.as_str()).collect());
        let people = ids(self.characters.iter().map(|c| c.id.as_str()).collect());
        let minds: Vec<String> = self.characters.iter().flat_map(|c| c.beliefs.iter().map(|b| b.id.clone()).chain(c.lies.iter().map(|l| l.id.clone()))).collect();
        let rules = self.rules.as_ref();
        for (what, xs) in [
            ("place", &places), ("fact", &facts), ("character", &people), ("belief or lie", &minds),
            ("event", &self.events.iter().map(|e| e.id.clone()).collect()),
            ("stat", &rules.map(|r| r.stats.iter().map(|s| s.id.clone()).collect()).unwrap_or_default()),
            ("coin", &rules.map(|r| r.coins.iter().map(|c| c.id.clone()).collect()).unwrap_or_default()),
        ] {
            let mut seen = HashSet::new();
            for x in xs {
                if !is_id(x) { bad.push(format!("{what} id \"{x}\" must start with a letter or digit and be at most 40 letters, digits, - or _")); }
                if !seen.insert(x) { bad.push(format!("{what} id \"{x}\" appears twice")); }
            }
        }
        let mut refs = |at: String, xs: &[String], of: &[String], what: &str| {
            for x in xs { if !of.contains(x) { bad.push(format!("{at}: points to a {what} \"{x}\" that doesn't exist")); } }
        };
        refs("start.place".into(), std::slice::from_ref(&self.start.place), &places, "place");
        refs("start.present".into(), &self.start.present, &people, "character");
        for f in &self.facts {
            refs(format!("fact {}", f.id), &f.places, &places, "place");
            refs(format!("fact {}", f.id), &f.known_by, &people, "character");
        }
        for e in &self.events { refs(format!("event {}", e.id), e.who.as_slice(), &people, "character"); }
        for c in &self.characters {
            for b in &c.beliefs { refs(format!("belief {}", b.id), &b.contradicted_by, &facts, "fact"); }
            for l in &c.lies { refs(format!("lie {}", l.id), &l.exposed_by, &facts, "fact"); }
        }
        for f in &self.facts { if f.places.is_empty() && f.known_by.is_empty() { bad.push(format!("fact {}: nobody can ever find it, because it has no place and no character knows it", f.id)); } }
        for b in self.characters.iter().flat_map(|c| &c.beliefs) { if b.objections.is_empty() { bad.push(format!("belief {}: needs at least one objection", b.id)); } }
        if self.places.is_empty() { bad.push("a world needs at least one place".into()); }
        if self.characters.is_empty() || self.characters.len() > 20 { bad.push("a world needs 1 to 20 characters".into()); }
        if [&self.title, &self.opening, &self.common, &self.style].iter().any(|x| x.trim().is_empty()) { bad.push("title, opening, common and style can't be empty".into()); }
        if serde_json::to_string(self).map_or(0, |x| x.len()) > 400_000 { bad.push("the world is too large".into()); }
        if let Some(r) = rules {
            if r.starts().is_none() { bad.push("rules.startsAt must look like \"21:00\"".into()); }
            if r.stats.is_empty() && (r.points != 0 || r.hero.is_none()) { bad.push("if rules.stats is empty, points must be 0 and hero must be set".into()); }
            if r.stats.iter().any(|s| !(1..=100).contains(&s.start)) || !(0..=100).contains(&r.points) || !(0..=10_000).contains(&r.body) { bad.push("in rules, stats are 1 to 100, points 0 to 100, body 0 to 10000".into()); }
            if r.coins.last().is_some_and(|c| c.worth != 1) || r.coins.windows(2).any(|w| w[0].worth <= w[1].worth) || r.coins.iter().any(|c| c.worth > 1_000_000_000) { bad.push("rules.coins must go from largest to smallest, and the last one must have worth 1".into()); }
            if !(0..=1_000_000_000_000).contains(&r.purse) { bad.push("rules.purse can't be negative".into()); }
        }
        bad
    }
}

impl Rules {
    /// The minute of the day the story starts at.
    pub fn starts(&self) -> Option<i64> {
        let (h, m) = self.starts_at.split_once(':')?;
        let (h, m) = (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?);
        ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
    }
}

/// How to play a world. Leave everything empty to enter it as yourself.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    #[serde(default)]
    pub world: String,
    /// Play as this character.
    #[serde(default, rename = "as")]
    pub as_: Option<String>,
    /// Call out only these characters.
    #[serde(default)]
    pub with: Option<Vec<String>>,
    /// The place or situation to call them to. The world's first place if empty.
    #[serde(default)]
    pub scene: Option<String>,
    /// Points to spread over the stats, in a world with adventure rules.
    #[serde(default)]
    pub points: BTreeMap<String, i64>,
    /// The player's own story, in a world with rules.hero.
    #[serde(default)]
    pub me: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tension {
    pub earlier: String,
    pub now: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Recall {
    pub turns: Vec<i64>,
    pub words: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Difficulty {
    #[serde(rename = "easy", alias = "쉬움")]
    Easy,
    #[serde(rename = "normal", alias = "보통")]
    Normal,
    #[serde(rename = "hard", alias = "어려움")]
    Hard,
    #[serde(rename = "reckless", alias = "무모함")]
    Reckless,
}
/// Something that can fail. The judge only names its kind; the code decides whether it works.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Attempt {
    pub stat: String,
    pub difficulty: Difficulty,
    pub danger: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Tier {
    #[serde(rename = "great", alias = "대성공")]
    Great,
    #[serde(rename = "success", alias = "성공")]
    Success,
    #[serde(rename = "cost", alias = "대가")]
    Cost,
    #[serde(rename = "fail", alias = "실패")]
    Fail,
}
/// What the code rolled. Once written down it is never rolled again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ruling {
    pub stat: String,
    pub difficulty: Difficulty,
    pub chance: i64,
    pub roll: i64,
    pub tier: Tier,
    pub hurt: i64,
}

/// Before speaking: how the player's words were read. Not trusted; check() goes over it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Judgement {
    pub underlying: String,
    pub rest: Option<String>,
    pub place: String,
    pub present: Vec<String>,
    pub hearers: Vec<String>,
    pub presented: Vec<String>,
    pub answered: Vec<String>,
    pub pressed: Vec<String>,
    pub observed: Vec<String>,
    pub allowed: Vec<String>,
    pub tension: Option<Tension>,
    pub speakers: Vec<String>,
    pub unsure: Vec<String>,
    /// When the next scene is, if the player wants to end or skip this one.
    #[serde(default)]
    pub cut: Option<String>,
    /// Words with which the player gave way, decided or asked to stop, exactly as they wrote them. The judge knows the secrets, so it may not phrase this itself.
    #[serde(default)]
    pub settled: Option<String>,
    /// The player left the stage for good or ended the story. This turn becomes the ending.
    #[serde(default, deserialize_with = "null_default")]
    pub exit: bool,
    /// An action whose result isn't written yet. The narrator shows the result first.
    #[serde(default, deserialize_with = "null_default")]
    pub action: bool,
    /// Characters who left with no intention of returning. No event brings them back until the player meets them again.
    #[serde(default, deserialize_with = "null_default")]
    pub gone: Vec<String>,
    /// Events that would undo something settled or no longer fit. Never used again.
    #[serde(default, deserialize_with = "null_default")]
    pub stale: Vec<String>,
    /// Chosen by the judge; check() decides whether it happens. An id from beats().
    #[serde(default)]
    pub event: Option<String>,
    /// A character who came in during this turn, filled in by the code. They didn't hear what was said before.
    #[serde(default)]
    pub late: Option<String>,
    #[serde(default)]
    pub recall: Recall,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt: Option<Attempt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ruling: Option<Ruling>,
}
fn null_default<'de, D: serde::Deserializer<'de>, T: Default + Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(d)?.unwrap_or_default())
}

/// Chosen by a model that knows only what the player has seen.
#[derive(Clone, Debug, Deserialize)]
pub struct Offer {
    pub fork: bool,
    pub choices: Vec<String>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Moves {
    pub choices: Vec<Move>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Move {
    pub act: String,
    pub say: Option<String>,
}

/// Earlier kinds are kept longest when room runs out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum NoteKind {
    #[serde(rename = "promise", alias = "약속")]
    Promise,
    #[serde(rename = "bond", alias = "관계")]
    Bond,
    #[serde(rename = "secret", alias = "비밀")]
    Secret,
    #[serde(rename = "person", alias = "신상")]
    Person,
    #[serde(rename = "thing", alias = "물건")]
    Thing,
    #[serde(rename = "event", alias = "사건")]
    Event,
}
/// One line of the memory ledger. Only ever added, never edited or removed. line is -1 if it came from the player's words.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub kind: NoteKind,
    pub text: String,
    pub line: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Rest {
    #[default]
    #[serde(rename = "none", alias = "없음")]
    None,
    #[serde(rename = "some", alias = "잠깐")]
    Some,
    #[serde(rename = "full", alias = "푹")]
    Full,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Count {
    pub name: String,
    pub by: i64,
}
/// How the player's situation changed, read from the answer by a call that doesn't know the secrets. The code does the adding and subtracting.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tally {
    pub minutes: i64,
    pub spot: String,
    pub coins: Vec<Count>,
    pub items: Vec<Count>,
    pub marks: Vec<String>,
    pub goals: Vec<String>,
    pub done: Vec<String>,
    #[serde(default)]
    pub ties: Vec<Tie>,
    pub rest: Rest,
}
/// How one person sees the player now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tie {
    pub who: String,
    pub text: String,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Notes {
    pub notes: Vec<Note>,
    #[serde(default)]
    pub tally: Option<Tally>,
}
/// Turn numbers found separately when the ledger overflows.
#[derive(Clone, Debug, Deserialize)]
pub struct Seek {
    pub turns: Vec<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Disclosed {
    pub fact: String,
    pub line: i64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Left {
    pub who: String,
    pub line: i64,
}
/// After speaking: the answer read again. Only what is really written stays.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Review {
    pub disclosed: Vec<Disclosed>,
    pub raised: Vec<String>,
    pub left: Vec<Left>,
    pub slips: Vec<String>,
    #[serde(default)]
    pub notes: Vec<Note>,
    /// Actions offered to the player. Empty when nothing forks here.
    #[serde(default)]
    pub choices: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tally: Option<Tally>,
}

/// The narrator if speaker is None. If fact is set, this is the author's own sentence, copied by the code.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub speaker: Option<String>,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fact: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    pub player: String,
    pub place: String,
    pub witnesses: Vec<String>,
    pub judgement: Judgement,
    pub lines: Vec<Line>,
    pub tokens: u64,
    /// A separate row in the session file, because it only exists after the answer.
    #[serde(skip)]
    pub review: Option<Review>,
}

/// One row of a session file.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Entry {
    Start {
        v: u32,
        world: Box<World>,
        #[serde(rename = "as")]
        as_: Option<String>,
        /// The name of the world's folder, to find what isn't copied into the session, like portraits. Missing in old sessions.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        me: Option<String>,
    },
    Turn {
        turn: Box<Turn>,
    },
    Review {
        review: Box<Review>,
    },
}

#[derive(Clone, Debug)]
pub struct Game {
    pub world: World,
    pub as_: Option<String>,
    pub turns: Vec<Turn>,
    pub from: Option<String>,
    /// The player's own story. Only the narrator and the judge see it. Characters have to live through it or hear of it.
    pub me: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Item {
    pub name: String,
    pub count: i64,
}
/// What the code counts in a world with adventure rules. No model can change these values.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Sheet {
    /// Minutes since the story began.
    pub minutes: i64,
    pub spot: String,
    pub body: i64,
    pub body_max: i64,
    pub purse: i64,
    /// In the order the world lists them.
    pub stats: Vec<(String, i64)>,
    pub practice: BTreeMap<String, i64>,
    pub items: Vec<Item>,
    pub marks: Vec<String>,
    pub goals: Vec<String>,
    pub ties: Vec<Tie>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct State {
    pub place: String,
    pub present: Vec<String>,
    pub found: Vec<String>,
    /// The player left the stage and the story ended once. Cleared by meeting a character again.
    pub out: bool,
    /// Beliefs with an objection waiting for an answer.
    pub asked: Vec<String>,
    /// Belief id -> objections overcome. The belief falls when this reaches the number of objections.
    pub progress: BTreeMap<String, usize>,
    pub used: BTreeMap<String, Vec<String>>,
    /// Lie id -> how many times it was told. The order is [says, covers...].
    pub covers: BTreeMap<String, usize>,
    pub exposed: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet: Option<Sheet>,
}

// ---- JSON Schemas for the models ----

fn obj(properties: Value) -> Value {
    let required: Vec<&String> = properties.as_object().map(|m| m.keys().collect()).unwrap_or_default();
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}
fn one(xs: &[String]) -> Value {
    if xs.is_empty() { json!({ "type": "string" }) } else { json!({ "type": "string", "enum": xs }) }
}
fn pick(xs: &[String]) -> Value {
    json!({ "type": "array", "items": one(xs) })
}
fn or_null(x: Value) -> Value {
    json!({ "anyOf": [x, { "type": "null" }] })
}
fn minds(w: &World, cast: &[String], lies: bool) -> Vec<String> {
    w.characters.iter().filter(|c| cast.contains(&c.id)).flat_map(|c| c.beliefs.iter().map(|b| b.id.clone()).chain(c.lies.iter().filter(move |_| lies).map(|l| l.id.clone()))).collect()
}
fn fact_ids(w: &World) -> Vec<String> {
    w.facts.iter().map(|f| f.id.clone()).collect()
}

pub fn judgement_schema(w: &World, cast: &[String], beats: &[String]) -> Value {
    let (s, facts, people) = (json!({ "type": "string" }), pick(&fact_ids(w)), pick(cast));
    let unsure: Vec<String> = cast.iter().cloned().chain([w.lang().word("narrator").to_string()]).collect();
    let mut p = json!({
        "underlying": s, "rest": or_null(s.clone()), "place": { "type": "string", "enum": w.places.iter().map(|p| &p.id).collect::<Vec<_>>() },
        "present": people, "hearers": people, "presented": facts,
        "answered": pick(&minds(w, cast, false)), "pressed": pick(&minds(w, cast, true)),
        "observed": facts, "allowed": facts, "tension": or_null(obj(json!({ "earlier": s, "now": s }))), "speakers": people, "unsure": pick(&unsure),
        "cut": or_null(json!({ "type": "string", "enum": w.lang().list("cuts") })), "settled": or_null(s.clone()), "exit": { "type": "boolean" }, "action": { "type": "boolean" },
        "gone": people, "stale": pick(beats), "event": if beats.is_empty() { json!({ "type": "null" }) } else { or_null(one(beats)) },
        "recall": obj(json!({ "turns": { "type": "array", "items": { "type": "integer" } }, "words": { "type": "array", "items": s } })),
    });
    if let Some(r) = w.rules.as_ref().filter(|r| !r.stats.is_empty()) {
        let stats: Vec<String> = r.stats.iter().map(|x| x.id.clone()).collect();
        p["attempt"] = or_null(obj(json!({ "stat": one(&stats), "difficulty": { "type": "string", "enum": w.lang().list("difficulty") }, "danger": { "type": "boolean" } })));
    }
    obj(p)
}
pub fn notes_schema(l: &Lang, rules: Option<&Rules>) -> Value {
    let s = json!({ "type": "string" });
    let list = json!({ "type": "array", "items": s });
    let mut p = json!({ "notes": { "type": "array", "items": obj(json!({ "kind": { "type": "string", "enum": l.list("kind") }, "text": s, "line": { "type": "integer" } })) } });
    if let Some(r) = rules {
        let coins: Vec<String> = r.coins.iter().map(|c| c.id.clone()).collect();
        p["tally"] = obj(json!({
            "minutes": { "type": "integer" }, "spot": s,
            "coins": { "type": "array", "items": obj(json!({ "name": one(&coins), "by": { "type": "integer" } })) },
            "items": { "type": "array", "items": obj(json!({ "name": s, "by": { "type": "integer" } })) },
            "marks": list, "goals": list, "done": list, "ties": { "type": "array", "items": obj(json!({ "who": s, "text": s })) }, "rest": { "type": "string", "enum": l.list("rest") },
        }));
    }
    obj(p)
}
pub fn offer_schema() -> Value {
    obj(json!({ "fork": { "type": "boolean" }, "choices": { "type": "array", "items": { "type": "string" } } }))
}
pub fn moves_schema() -> Value {
    let s = json!({ "type": "string" });
    obj(json!({ "choices": { "type": "array", "items": obj(json!({ "act": s, "say": or_null(s.clone()) })) } }))
}
pub fn seek_schema() -> Value {
    obj(json!({ "turns": { "type": "array", "items": { "type": "integer" } } }))
}
pub fn review_schema(w: &World, cast: &[String]) -> Value {
    let line = json!({ "type": "integer" });
    obj(json!({
        "disclosed": { "type": "array", "items": obj(json!({ "fact": one(&fact_ids(w)), "line": line })) },
        "raised": pick(&minds(w, cast, true)),
        "left": { "type": "array", "items": obj(json!({ "who": one(cast), "line": line })) },
        "slips": { "type": "array", "items": { "type": "string" } },
    }))
}

/// The shape given to a model that writes a new world. It has to fill in even the optional fields. The adventure rules are included only for an adventure.
pub fn world_schema(l: &Lang, adventure: bool) -> Value {
    fn strict(l: &Lang, v: &mut Value) {
        match v {
            Value::Object(m) => {
                for k in ["$schema", "title", "format", "default"] { if m.get(k).is_some_and(|x| !x.is_object()) { m.shift_remove(k); } }
                if let Some(Value::Object(p)) = m.get("properties") { let keys: Vec<Value> = p.keys().map(|k| json!(k)).collect(); m.insert("required".into(), json!(keys)); }
                if let Some(Value::String(d)) = m.get_mut("description") { *d = l.describe(d).into(); }
                m.values_mut().for_each(|x| strict(l, x));
            }
            Value::Array(xs) => xs.iter_mut().for_each(|x| strict(l, x)),
            _ => {}
        }
    }
    let settings = schemars::generate::SchemaSettings::draft07().with(|s| s.inline_subschemas = true);
    let mut v = settings.into_generator().into_root_schema_for::<World>().to_value();
    if let Some(p) = v["properties"].as_object_mut() {
        if !adventure { p.shift_remove("rules"); }
        for k in ["art", "rules"] { // drop the null from optional fields
            let full = p.get(k).and_then(|x| x["anyOf"].as_array()).and_then(|xs| xs.iter().find(|x| x["type"] == "object")).cloned();
            if let Some(full) = full { p.insert(k.into(), full); }
        }
    }
    strict(l, &mut v);
    v
}
