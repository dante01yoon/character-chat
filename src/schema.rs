//! The shapes of worlds, sessions and model output. docs/DESIGN.md says why.
use std::collections::{BTreeMap, HashSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{lang::Lang, model::Tokens};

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
    /// Two to five things they would really say, word for word, each in a different mood. Put how they look or move while saying it in parentheses first. No secrets
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
    /// Anything else whoever plays this character must keep to. No secrets
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub wants: String,
    /// What a stranger sees at first sight. Used to draw the portrait. Never hint at identity or secrets
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<String>,
    /// Expressions that have a picture of their own, one short word each. Empty if there is only the portrait
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moods: Vec<String>,
    /// The act they first appear in. Until it begins the narrator doesn't know they exist. null if they can appear from the start
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub act: Option<String>,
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
    /// The act this belongs to. null if it fits anywhere in the story
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub act: Option<String>,
    /// Set if the player has to deal with it before time runs out. null for an ordinary event
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crisis: Option<Crisis>,
}

/// An emergency. The code counts the turns that are left.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Crisis {
    /// A few words shown on screen. No secrets
    pub title: String,
    /// How many turns the player has, 2 to 5
    pub turns: i64,
    /// What counts as dealing with it. Leave room for ways nobody thought of
    pub solve: String,
    /// What really happens if time runs out. It hurts and can't be undone, but the story goes on
    pub fails: String,
}

/// One stretch of the story line. They follow each other in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Act {
    pub id: String,
    /// Shown on screen. No spoilers
    pub title: String,
    /// What this stretch is about: who wants what, and what is at stake. The narrator reads it, so no secrets
    pub text: String,
    /// What has to have happened for the next act to begin, one thing per line. All of them have to happen. Each can be seen, and can be reached in more than one way
    #[serde(deserialize_with = "one_or_many")]
    pub until: Vec<String>,
    /// The day of the story on which this act begins, even if the ones before it aren't done, and never earlier. The first day is 1. null if it only waits for the act before it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day: Option<i64>,
    /// true if this is only a plan. Before the act opens, it is written anew around what the player has become, whom they know and what they turned down. If that fails, the plan is used as it is
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fit: bool,
}
fn one_or_many<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either { One(String), Many(Vec<String>) }
    Ok(match Either::deserialize(d)? { Either::One(x) => vec![x], Either::Many(xs) => xs })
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
    /// What one sees, hears and smells on walking in, in two or three sentences: the lie of the place, light, sounds, what is underfoot and within reach. True at any hour and in any season. No secrets
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sight: Option<String>,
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
    /// The open question, worded without its answer. The narrator gets it until the fact comes out, so it doesn't make up an answer of its own. null if the question itself gives something away
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<String>,
}

/// One stat. 10 is an ordinary person.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stat {
    pub id: String,
    /// What this strength is used for
    pub text: String,
    pub start: i64,
    /// The value at which the dice favour nobody. null for 10. Raise it for a story that starts with someone already strong
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub even: Option<i64>,
}

/// A number of this world's own. Without `max` it is used up and comes back with rest, like mana. With `max` it goes up and down by what happens, like affection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Gauge {
    pub id: String,
    /// What it is, then what changes it and roughly how much. Players see the first sentence under the number
    pub text: String,
    pub start: i64,
    /// The highest it can go, for something that rises and falls with events and never refills by resting: affection, reputation, suspicion. null for something that is used up, like mana
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
}

impl Gauge {
    /// The first sentence, which says to the player what the number is. The rest is for the model.
    pub fn lead(&self) -> &str {
        let end = self.text.char_indices().map(|(i, c)| (i + c.len_utf8(), c)).find(|&(i, c)| c == '。' || c == '.' && self.text[i..].starts_with(char::is_whitespace));
        self.text[..end.map_or(self.text.len(), |x| x.0)].trim()
    }
}

/// How this kind of story is played. Write only what differs from the defaults; the engine fills in the rest.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Play {
    /// How it is told: how far one message carries, how long an answer is, what it ends on (by default the player sees what they could go after; a mystery may want to end on a clue), what effort earns, the mood. No secrets. null for the defaults
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tell: Option<String>,
    /// What each of the three suggested actions should be. null for head-on, a clever way around, and the player's own plan
    #[serde(skip_serializing_if = "Option::is_none")]
    pub choices: Option<String>,
    /// What can fail in this world and how hard it is. null for the defaults, or if stats is empty
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rolls: Option<String>,
    /// How much money, growth or change things are worth in this world. null for the defaults
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counts: Option<String>,
    /// true if events wait until the player goes toward them. false if they come by themselves when nothing new happens
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub events_wait: bool,
    /// true if nothing new begins after the last act. false if a player who plays on past the ending gets a new act made from what they left open
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ends: bool,
    /// Words of this world's own at the head of the notices in the story, by kind, like "goal" → "Quest"
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub labels: BTreeMap<String, String>,
}
/// The kinds of notices whose heading a world can put in its own words.
pub const LABELS: [&str; 9] = ["goal", "done", "money", "item", "loss", "growth", "skill", "mark", "ruling"];

/// A standing told in words instead of a number, like a rank or a guild.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Trait {
    pub id: String,
    /// The steps it can take and what it needs to change
    pub text: String,
    pub start: String,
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
    /// The date the story starts, month and day like "09-28", if this world keeps our calendar. Then everyone is told today's date and jumps in time land on the right day
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts_on: Option<String>,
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
    /// Leave empty if only the body is used up
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gauges: Vec<Gauge>,
    /// Leave empty if there are no ranks
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub traits: Vec<Trait>,
    /// How skills are named and graded in this world. null to keep no list of skills
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skills: Option<String>,
    /// Skills at the start
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known: Vec<Label>,
    /// The note shown when players write who they are and what they can do. What they write becomes true in this world. null if strength is built up step by step
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hero: Option<String>,
    /// How this kind of story is played. null if the defaults fit
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play: Option<Play>,
}

/// What people want to know before they start or share a world. All of it is optional.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct About {
    pub author: String,
    /// What people read before they choose this story. Two short sentences without spoilers
    pub text: String,
    /// 3 to 5 short tags, such as the genre and the mood
    pub tags: Vec<String>,
    /// Who it is for, such as "15+"
    pub rating: String,
    pub license: String,
    pub version: String,
}

/// A name and what it stands at now, like a skill and its grade.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Label {
    pub name: String,
    pub text: String,
}

/// Where new stories part. One of the ways is drawn for each new story, and that story never holds the others.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fork {
    pub id: String,
    pub ways: Vec<Way>,
}
/// What one way adds to the world. An entry with an id the world already has takes the place of that one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Way {
    pub id: String,
    /// How the story begins. Left out if the player writes a scene of their own
    #[serde(skip_serializing_if = "Option::is_none")]
    pub begin: Option<Begin>,
    /// Goes below what everyone knows. No secrets
    #[serde(skip_serializing_if = "Option::is_none")]
    pub common: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unknowns: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<Place>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<Fact>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub characters: Vec<Character>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<Event>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub acts: Vec<Act>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Begin {
    pub opening: String,
    pub start: Start,
    /// Instead of rules.startsAt
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts_at: Option<String>,
    /// Instead of rules.items
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct World {
    pub title: String,
    /// Who made it and what it is, for people. Models never see it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<About>,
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
    /// The story line of an adventure. Leave empty to let the player's deeds alone drive it
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acts: Vec<Act>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<Rules>,
    /// Several openings, several story lines, or both. Empty in a story that has begun
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forks: Vec<Fork>,
}

/// Which way each fork took, by id.
pub type Drawn = BTreeMap<String, String>;
/// More mixes than this take too long to check each time the worlds are listed.
const MIXES: usize = 200;
/// Entries with a known id take the place of the old ones, the others are added.
fn lay<T: Clone>(on: &mut Vec<T>, more: &[T], id: fn(&T) -> &str) {
    for x in more { match on.iter_mut().find(|y| id(y) == id(x)) { Some(y) => *y = x.clone(), None => on.push(x.clone()) } }
}

impl World {
    /// Takes one way at each fork, but none that the last few stories took. `used` holds what they drew, newest first.
    pub fn draw(&self, used: &[Drawn]) -> Drawn {
        self.forks.iter().filter_map(|f| {
            let mut last: Vec<&str> = Vec::new();
            for x in used.iter().filter_map(|d| d.get(&f.id)) { if last.len() < f.ways.len() / 2 && !last.contains(&x.as_str()) && f.ways.iter().any(|y| &y.id == x) { last.push(x); } }
            let left: Vec<&Way> = f.ways.iter().filter(|y| !last.contains(&y.id.as_str())).collect();
            (!left.is_empty()).then(|| (f.id.clone(), left[rand::random_range(0..left.len())].id.clone()))
        }).collect()
    }
    /// The world with these ways in it and no forks left.
    pub fn mix(&self, drawn: &Drawn) -> World {
        let mut w = World { forks: vec![], ..self.clone() };
        for y in self.forks.iter().filter_map(|f| f.ways.iter().find(|y| Some(&y.id) == drawn.get(&f.id))) {
            if let Some(x) = &y.common { w.common = format!("{}\n{x}", w.common); }
            w.unknowns.extend(y.unknowns.iter().cloned());
            lay(&mut w.places, &y.places, |x| &x.id);
            lay(&mut w.facts, &y.facts, |x| &x.id);
            lay(&mut w.characters, &y.characters, |x| &x.id);
            lay(&mut w.events, &y.events, |x| &x.id);
            lay(&mut w.acts, &y.acts, |x| &x.id);
            let Some(b) = &y.begin else { continue };
            (w.opening, w.start) = (b.opening.clone(), b.start.clone());
            if let Some(r) = &mut w.rules {
                if let Some(x) = &b.starts_at { r.starts_at = x.clone(); }
                if let Some(x) = &b.items { r.items = x.clone(); }
            }
        }
        for c in &mut w.characters { if w.start.present.contains(&c.id) { c.act = None; } } // someone who is there when it begins can't come in later
        w
    }
    /// For a player who brings a scene of their own: the ways without how they begin.
    pub fn without_openings(mut self) -> World {
        for f in &mut self.forks { for y in &mut f.ways { y.begin = None; } }
        self.forks.retain(|f| f.ways.iter().any(|y| *y != Way { id: y.id.clone(), ..Default::default() }));
        self
    }
    fn fork_problems(&self) -> Vec<String> {
        let mut bad = Vec::new();
        let mut once = |what: String, xs: Vec<&str>| { for (i, x) in xs.iter().enumerate() {
            if !is_id(x) { bad.push(format!("{what} id \"{x}\" must start with a letter or digit and be at most 40 letters, digits, - or _")); }
            if xs[..i].contains(x) { bad.push(format!("{what} id \"{x}\" appears twice")); }
        } };
        once("fork".into(), self.forks.iter().map(|f| f.id.as_str()).collect());
        for f in &self.forks {
            once(format!("fork {}: way", f.id), f.ways.iter().map(|y| y.id.as_str()).collect());
            for y in &f.ways {
                let at = |what: &str| format!("way {}: {what}", y.id);
                once(at("place"), y.places.iter().map(|x| x.id.as_str()).collect());
                once(at("fact"), y.facts.iter().map(|x| x.id.as_str()).collect());
                once(at("character"), y.characters.iter().map(|x| x.id.as_str()).collect());
                once(at("event"), y.events.iter().map(|x| x.id.as_str()).collect());
                once(at("act"), y.acts.iter().map(|x| x.id.as_str()).collect());
            }
        }
        for f in &self.forks { if f.ways.is_empty() { bad.push(format!("fork {} has no ways", f.id)); } }
        for y in self.forks.iter().flat_map(|f| &f.ways) { if y.begin.as_ref().is_some_and(|b| b.starts_at.is_some() || b.items.is_some()) && self.rules.is_none() { bad.push(format!("way {}: startsAt and items need rules", y.id)); } }
        let mixes = self.forks.iter().map(|f| f.ways.len()).try_fold(1usize, |a, b| a.checked_mul(b)).filter(|n| *n <= MIXES);
        let Some(mixes) = mixes else { bad.push(format!("the forks make more than {MIXES} different stories")); return bad };
        if !bad.is_empty() { return bad; }
        // what fits in one mix can point at nothing in another, so every one is checked. The first that fails is enough to go on with
        (0..mixes).find_map(|mut n| {
            let drawn: Drawn = self.forks.iter().map(|f| { let y = &f.ways[n % f.ways.len()]; n /= f.ways.len(); (f.id.clone(), y.id.clone()) }).collect();
            let bad = self.mix(&drawn).problems();
            let at = drawn.iter().map(|(f, y)| format!("{f} {y}")).collect::<Vec<_>>().join(", ");
            (!bad.is_empty()).then(|| bad.into_iter().map(|x| format!("with {at}: {x}")).collect())
        }).unwrap_or_default()
    }
    /// The language this world is written in. The world file doesn't have to say it.
    pub fn lang(&self) -> &'static Lang {
        Lang::of(&self.common)
    }
    pub fn event(&self, id: &str) -> Option<&Event> {
        self.events.iter().find(|e| e.id == id)
    }
    /// Whether it has a story line or crises. Other worlds get the same instructions as before.
    pub fn plotted(&self) -> bool {
        !self.acts.is_empty() || self.events.iter().any(|e| e.crisis.is_some())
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
        de.end().map_err(|e| vec![e.to_string()])?;
        let bad = w.problems();
        if bad.is_empty() { Ok(w) } else { Err(bad) }
    }

    /// Places where the shape is right but the content makes no sense.
    pub fn problems(&self) -> Vec<String> {
        if !self.forks.is_empty() { return self.fork_problems(); }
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
            ("act", &self.acts.iter().map(|a| a.id.clone()).collect()),
            ("stat", &rules.map(|r| r.stats.iter().map(|s| s.id.clone()).collect()).unwrap_or_default()),
            ("gauge or trait", &rules.map(|r| r.gauges.iter().map(|x| x.id.clone()).chain(r.traits.iter().map(|x| x.id.clone())).collect()).unwrap_or_default()),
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
        let acts = ids(self.acts.iter().map(|a| a.id.as_str()).collect());
        for e in &self.events {
            refs(format!("event {}", e.id), e.who.as_slice(), &people, "character");
            refs(format!("event {}", e.id), e.act.as_slice(), &acts, "act");
        }
        for c in &self.characters {
            for b in &c.beliefs { refs(format!("belief {}", b.id), &b.contradicted_by, &facts, "fact"); }
            for l in &c.lies { refs(format!("lie {}", l.id), &l.exposed_by, &facts, "fact"); }
        }
        for f in &self.facts { if f.places.is_empty() && f.known_by.is_empty() { bad.push(format!("fact {}: nobody can ever find it, because it has no place and no character knows it", f.id)); } }
        for b in self.characters.iter().flat_map(|c| &c.beliefs) { if b.objections.is_empty() { bad.push(format!("belief {}: needs at least one objection", b.id)); } }
        for c in &self.characters { for m in &c.moods { if !is_id(m) { bad.push(format!("character {}: the mood \"{m}\" must be one word of letters, digits, - or _", c.id)); } } }
        for a in &self.acts { if a.until.iter().all(|x| x.trim().is_empty()) { bad.push(format!("act {} never ends: until is empty", a.id)); } }
        if rules.is_none() && (!self.acts.is_empty() || self.events.iter().any(|e| e.crisis.is_some())) { bad.push("acts and crises need rules".into()); }
        for e in &self.events { if e.crisis.as_ref().is_some_and(|c| !(1..=10).contains(&c.turns)) { bad.push(format!("event {}: a crisis lasts 1 to 10 turns", e.id)); } }
        if self.places.is_empty() { bad.push("a world needs at least one place".into()); }
        if self.characters.is_empty() || self.characters.len() > 100 { bad.push("a world needs 1 to 100 characters".into()); }
        let act_of = |id: &String| self.acts.iter().position(|a| &a.id == id);
        for c in &self.characters { if c.act.as_ref().is_some_and(|x| act_of(x).is_none()) { bad.push(format!("character {}: there is no act {}", c.id, c.act.as_deref().unwrap_or(""))); } }
        for e in &self.events { if let (Some(at), Some(from)) = (e.act.as_ref().and_then(act_of), e.who.as_ref().and_then(|x| self.character(x)?.act.as_ref()).and_then(act_of)) && at < from { bad.push(format!("event {}: {} doesn't appear until a later act", e.id, e.who.as_deref().unwrap_or(""))); } }
        let days: Vec<i64> = self.acts.iter().filter_map(|a| a.day).collect();
        if days.iter().any(|d| *d < 1) || days.windows(2).any(|w| w[0] >= w[1]) { bad.push("the day of each act must be 1 or more, and later than the one before".into()); }
        if [&self.title, &self.opening, &self.common, &self.style].iter().any(|x| x.trim().is_empty()) { bad.push("title, opening, common and style can't be empty".into()); }
        if serde_json::to_string(self).map_or(0, |x| x.len()) > 400_000 { bad.push("the world is too large".into()); }
        if let Some(r) = rules {
            if r.starts_on.as_deref().is_some_and(|x| year_day(x).is_none()) { bad.push("rules.startsOn must look like \"09-28\"".into()); }
            if r.starts().is_none() { bad.push("rules.startsAt must look like \"21:00\"".into()); }
            if r.stats.is_empty() && r.points != 0 { bad.push("if rules.stats is empty, points must be 0".into()); }
            if r.stats.iter().any(|s| !(1..=100).contains(&s.start)) || !(0..=100).contains(&r.points) || !(0..=10_000).contains(&r.body) { bad.push("in rules, stats are 1 to 100, points 0 to 100, body 0 to 10000".into()); }
            if r.coins.last().is_some_and(|c| c.worth != 1) || r.coins.windows(2).any(|w| w[0].worth <= w[1].worth) || r.coins.iter().any(|c| c.worth > 1_000_000_000) { bad.push("rules.coins must go from largest to smallest, and the last one must have worth 1".into()); }
            if r.stats.iter().any(|s| s.even.is_some_and(|n| !(1..=100).contains(&n))) || r.gauges.iter().any(|x| x.max.map_or(!(1..=10_000).contains(&x.start), |m| !(1..=10_000).contains(&m) || !(0..=m).contains(&x.start))) { bad.push("in rules, even is 1 to 100, gauges start at 1 to 10000, and a gauge with max starts between 0 and max".into()); }
            if let Some(p) = &r.play && [&p.tell, &p.choices, &p.rolls, &p.counts].into_iter().flatten().any(|x| x.trim().is_empty() || x.chars().count() > self.lang().room(4000)) { bad.push(format!("each text in rules.play has 1 to {} letters. Leave a field out to keep the default", self.lang().room(4000))); }
            if let Some(p) = &r.play && p.labels.iter().any(|(k, v)| !LABELS.contains(&k.as_str()) || v.trim().is_empty() || v.chars().count() > self.lang().room(12)) { bad.push(format!("rules.play.labels takes {}, each with 1 to {} letters", LABELS.join(", "), self.lang().room(12))); }
            if r.gauges.iter().any(|x| r.stats.iter().any(|s| s.id == x.id) || x.id == self.lang().word("body_name")) { bad.push("in rules, a gauge can't share its name with a stat or the body".into()); }
            if !(0..=1_000_000_000_000).contains(&r.purse) { bad.push("rules.purse can't be negative".into()); }
        }
        bad
    }
}

impl Rules {
    /// Whether growth is told in more than plain numbers. Other worlds get the same instructions as before.
    pub fn rich(&self) -> bool { !self.gauges.is_empty() || !self.traits.is_empty() || self.skills.is_some() }
    /// Whether events wait for the player to come to them.
    pub fn waits(&self) -> bool { self.play.as_ref().is_some_and(|p| p.events_wait) }
    /// Whether the story ends with its last act.
    pub fn ends(&self) -> bool { self.play.as_ref().is_some_and(|p| p.ends) }
    /// The minute of the day the story starts at.
    pub fn starts(&self) -> Option<i64> {
        let (h, m) = self.starts_at.split_once(':')?;
        let (h, m) = (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?);
        ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
    }
}

/// Which day of the year a date like "09-28" is, from 0. Leap days don't exist in stories.
pub fn year_day(x: &str) -> Option<i64> {
    let (m, d) = x.trim().split_once('-')?;
    let (m, d) = (m.parse::<usize>().ok()?, d.parse::<i64>().ok()?);
    (d >= 1 && d <= *MONTHS.get(m.checked_sub(1)?)?).then(|| MONTHS[..m - 1].iter().sum::<i64>() + d - 1)
}
pub const MONTHS: [i64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/// How to play a world. Leave everything empty to enter it as yourself.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    #[serde(default)]
    pub world: String,
    /// The language to play in, if the world has an edition in it. The original otherwise.
    #[serde(default)]
    pub lang: Option<String>,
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
    #[serde(rename = "easy", alias = "쉬움", alias = "容易", alias = "易しい")]
    Easy,
    #[serde(rename = "normal", alias = "보통", alias = "一般", alias = "普通")]
    Normal,
    #[serde(rename = "hard", alias = "어려움", alias = "困难", alias = "難しい")]
    Hard,
    #[serde(rename = "reckless", alias = "무모함", alias = "莽撞", alias = "無謀")]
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
    /// Which of the things the current act waits for have happened, by number from 1. What came true once stays true.
    #[serde(default, deserialize_with = "null_default", skip_serializing_if = "Vec::is_empty")]
    pub met: Vec<Met>,
    /// All that the current act was waiting for has happened. The code decides.
    #[serde(default, deserialize_with = "null_default", skip_serializing_if = "std::ops::Not::not")]
    pub finished: bool,
    /// The player deals with the crisis this turn. A failed roll takes it back.
    #[serde(default, deserialize_with = "null_default", skip_serializing_if = "std::ops::Not::not")]
    pub handled: bool,
}
fn null_default<'de, D: serde::Deserializer<'de>, T: Default + Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(d)?.unwrap_or_default())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Met {
    pub n: usize,
    /// Asked for first, so that the model looks for it instead of guessing.
    #[serde(default)]
    pub proof: String,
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
    #[serde(rename = "promise", alias = "약속", alias = "约定", alias = "約束")]
    Promise,
    #[serde(rename = "bond", alias = "관계", alias = "关系", alias = "関係")]
    Bond,
    #[serde(rename = "secret", alias = "비밀", alias = "秘密")]
    Secret,
    #[serde(rename = "person", alias = "신상", alias = "底细", alias = "素性")]
    Person,
    #[serde(rename = "thing", alias = "물건", alias = "物品", alias = "品物")]
    Thing,
    #[serde(rename = "event", alias = "사건", alias = "事件", alias = "出来事")]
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
    #[serde(rename = "none", alias = "없음", alias = "无", alias = "なし")]
    None,
    #[serde(rename = "some", alias = "잠깐", alias = "片刻", alias = "少し")]
    Some,
    #[serde(rename = "full", alias = "푹", alias = "充分", alias = "十分")]
    Full,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Count {
    pub name: String,
    pub by: i64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub name: String,
    pub after: i64,
}
/// How the player's situation changed, read from the answer by a call that doesn't know the secrets. The code does the adding and subtracting.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tally {
    pub minutes: i64,
    /// The date the answer ends on, like "09-28". Models read a date well and count days badly, so it corrects `minutes`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
    pub spot: String,
    pub coins: Vec<Count>,
    pub items: Vec<Count>,
    pub marks: Vec<String>,
    pub goals: Vec<String>,
    pub done: Vec<String>,
    /// Those of `done` that were really achieved. The rest lapsed or were replaced.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub won: Vec<String>,
    /// The paragraph in which each of these things happened, counted from 1 over the whole turn.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spots: Vec<Spot>,
    #[serde(default)]
    pub ties: Vec<Tie>,
    pub rest: Rest,
    /// A lasting jump written in the text, like a breakthrough. Practice is counted by the code.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grows: Vec<Count>,
    /// What made something grow, in the words of the story. The code decides whether it grew, so a reason can be left unused.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub whys: Vec<Label>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spent: Vec<Count>,
    /// Ups and downs of the gauges that have a `max`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shifts: Vec<Count>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub traits: Vec<Label>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<Label>,
}
/// How one person sees the player now.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tie {
    pub who: String,
    /// What they feel or think right now. Changes often.
    pub text: String,
    /// What the two are to each other, like lovers or partners. In a tally, empty if it stayed the same.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bond: String,
    /// Only in a tally: the name this person was written down under before the player learned the real one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub was: String,
}
impl Tie {
    pub fn full(&self) -> String { if self.bond.is_empty() { self.text.clone() } else { format!("{}; {}", self.bond, self.text) } }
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
    /// A new act for a player who went on after the last one. It opens in the next answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub act: Option<Act>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Sequel {
    pub title: String,
    pub text: String,
    pub until: Vec<String>,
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
    /// What the screen named this message, so that it knows its own among turns with the same words. Empty if it gave none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key: String,
    #[serde(flatten)]
    pub tokens: Tokens,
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
        /// The ways this story took at the forks of its world. Kept here so that no model reads them with the world.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        drawn: Drawn,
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
    pub drawn: Drawn,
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
    pub gauges: Vec<Level>,
    pub traits: Vec<Label>,
    pub skills: Vec<Label>,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Level {
    pub id: String,
    pub now: i64,
    pub max: i64,
    /// Rises and falls with events instead of being used up.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub moves: bool,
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
    /// Which act the story is in. The number of acts once the last one is over.
    pub act: usize,
    /// How many acts there are so far. More are made for a player who goes on after the last.
    pub acts: usize,
    /// Turns spent in this act.
    pub act_turns: usize,
    /// What this act waited for and got.
    pub met: Vec<usize>,
    pub crisis: Option<Danger>,
}
/// A crisis going on now.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Danger {
    pub event: String,
    pub left: i64,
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

/// The ids of events stay out of it, and check() drops those that aren't waiting: they change from turn to turn, and a changed shape makes a model with a cache read everything after it again.
pub fn judgement_schema(w: &World, cast: &[String]) -> Value {
    let (s, facts, people) = (json!({ "type": "string" }), pick(&fact_ids(w)), pick(cast));
    let unsure: Vec<String> = cast.iter().cloned().chain([w.lang().word("narrator").to_string()]).collect();
    let mut p = json!({
        "underlying": s, "rest": or_null(s.clone()), "place": { "type": "string", "enum": w.places.iter().map(|p| &p.id).collect::<Vec<_>>() },
        "present": people, "hearers": people, "presented": facts,
        "answered": pick(&minds(w, cast, false)), "pressed": pick(&minds(w, cast, true)),
        "observed": facts, "allowed": facts, "tension": or_null(obj(json!({ "earlier": s, "now": s }))), "speakers": people, "unsure": pick(&unsure),
        "cut": or_null(json!({ "type": "string", "enum": w.lang().list("cuts") })), "settled": or_null(s.clone()), "exit": { "type": "boolean" }, "action": { "type": "boolean" },
        "gone": people, "stale": { "type": "array", "items": s }, "event": or_null(s.clone()),
        "recall": obj(json!({ "turns": { "type": "array", "items": { "type": "integer" } }, "words": { "type": "array", "items": s } })),
    });
    if let Some(r) = w.rules.as_ref().filter(|r| !r.stats.is_empty()) {
        let stats: Vec<String> = r.stats.iter().map(|x| x.id.clone()).collect();
        p["attempt"] = or_null(obj(json!({ "stat": one(&stats), "difficulty": { "type": "string", "enum": w.lang().list("difficulty") }, "danger": { "type": "boolean" } })));
    }
    if w.plotted() {
        p["met"] = json!({ "type": "array", "items": obj(json!({ "proof": s, "n": { "type": "integer" } })) });
        p["handled"] = json!({ "type": "boolean" });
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
            "marks": list, "goals": list, "done": list, "won": list, "ties": { "type": "array", "items": obj(json!({ "who": s, "was": s, "text": s, "bond": s })) }, "whys": { "type": "array", "items": obj(json!({ "name": s, "text": s })) }, "rest": { "type": "string", "enum": l.list("rest") },
        }));
        let mut more = json!({});
        if r.starts_on.is_some() { more["date"] = s.clone(); }
        if r.rich() {
            let counts = |xs: Vec<String>| json!({ "type": "array", "items": obj(json!({ "name": one(&xs), "by": { "type": "integer" } })) });
            let labels = |name: Value| json!({ "type": "array", "items": obj(json!({ "name": name, "text": s })) });
            let of = |moves: bool| r.gauges.iter().filter(|x| x.max.is_some() == moves).map(|x| x.id.clone()).collect::<Vec<_>>();
            let (gauges, moving) = (of(false), of(true));
            let body = (r.body > 0).then(|| l.word("body_name").to_string());
            more["grows"] = counts(r.stats.iter().map(|x| x.id.clone()).chain(gauges.clone()).chain(body).collect());
            if !gauges.is_empty() { more["spent"] = counts(gauges); }
            if !moving.is_empty() { more["shifts"] = counts(moving); }
            if !r.traits.is_empty() { more["traits"] = labels(one(&r.traits.iter().map(|x| x.id.clone()).collect::<Vec<_>>())); }
            if r.skills.is_some() { more["skills"] = labels(s.clone()); }
        }
        let mut all = p["tally"]["properties"].clone();
        if let (Some(a), Value::Object(b)) = (all.as_object_mut(), more) { a.extend(b); }
        all["spots"] = json!({ "type": "array", "items": obj(json!({ "name": s, "after": { "type": "integer" } })) });
        p["tally"] = obj(all);
    }
    obj(p)
}
pub fn sequel_schema() -> Value {
    let s = json!({ "type": "string" });
    obj(json!({ "title": s, "text": s, "until": { "type": "array", "items": s } }))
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
        let drop = |v: Option<&mut Value>, k: &str| { if let Some(m) = v.and_then(|v| v["items"]["properties"].as_object_mut()) { m.shift_remove(k); } };
        drop(p.get_mut("characters"), "moods"); // pictures come later, and with them their moods
        drop(p.get_mut("characters"), "note"); // these are for the person who made it
        drop(p.get_mut("acts"), "fit");
        p.shift_remove("forks");
        if !adventure {
            p.shift_remove("rules");
            p.shift_remove("acts");
            for k in ["act", "crisis"] { drop(p.get_mut("events"), k); }
        }
        for k in ["about", "art", "rules"] { // drop the null from optional fields
            let full = p.get(k).and_then(|x| x["anyOf"].as_array()).and_then(|xs| xs.iter().find(|x| x["type"] == "object")).cloned();
            if let Some(full) = full { p.insert(k.into(), full); }
        }
        if let Some(about) = p.get_mut("about").and_then(Value::as_object_mut) { // the rest is for the person who made it to say
            about.shift_remove("description");
            if let Some(m) = about["properties"].as_object_mut() { m.retain(|k, _| k == "text" || k == "tags"); }
        }
        if let Some(play) = p.get_mut("rules").and_then(|r| r["properties"]["play"]["properties"].as_object_mut()) { play.shift_remove("labels"); }
    }
    strict(l, &mut v);
    v
}
