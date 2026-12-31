//! Every word a model or a player reads lives in src/prompts/<language>. The code only knows the keys.
//! To add a language: copy the `en` folder, translate it, add it to LANGS, and tell Lang::of how to recognise it.
use std::{collections::HashMap, fmt::Display, sync::LazyLock};

use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Words {
    /// How many letters this language needs compared with Korean. Limits counted in letters are multiplied by it.
    room: usize,
    say: HashMap<String, String>,
    list: HashMap<String, Vec<String>>,
    /// Replaces the English field descriptions of the world schema.
    #[serde(default)]
    describe: HashMap<String, String>,
}
pub struct Lang {
    pub id: &'static str,
    prompts: HashMap<&'static str, &'static str>,
    words: Words,
    checks: &'static str,
}
macro_rules! files {
    ($dir:literal, $($name:literal)*) => { [$(($name, include_str!(concat!("prompts/", $dir, "/", $name, ".md")))),*] };
}
macro_rules! lang {
    ($dir:literal) => {
        Lang {
            id: $dir,
            prompts: files!($dir, "act" "adventure" "attempt" "events" "fit" "free" "grade" "growth" "guide" "hero" "judge" "mark" "moves" "note" "offer" "plot" "review" "seek" "sequel" "shared" "tally" "world").into(),
            words: toml::from_str(include_str!(concat!("prompts/", $dir, "/words.toml"))).expect(concat!($dir, "/words.toml")),
            checks: include_str!(concat!("prompts/", $dir, "/checks.json")),
        }
    };
}
/// The first one is used for every world that no other language claims.
pub static LANGS: LazyLock<[Lang; 4]> = LazyLock::new(|| [lang!("en"), lang!("ko"), lang!("zh"), lang!("ja")]);

/// Replaces {key} once, from left to right, so braces inside a value are never read as a key.
fn fill(text: &str, args: &[(&str, &dyn Display)]) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some(at) = rest.find('{') {
        out += &rest[..at];
        rest = &rest[at..];
        match args.iter().find(|(k, _)| rest[1..].strip_prefix(k).is_some_and(|x| x.starts_with('}'))) {
            Some((k, v)) => { out += &v.to_string(); rest = &rest[k.len() + 2..]; }
            None => { out.push('{'); rest = &rest[1..]; }
        }
    }
    out + rest
}

impl Lang {
    /// The language a text is written in. A world does not have to say it.
    pub fn of(text: &str) -> &'static Lang {
        let (mut hangul, mut kana, mut han, mut letters) = (0, 0, 0, 0);
        for c in text.chars().filter(|c| c.is_alphabetic()) {
            letters += 1;
            match c { '가'..='힣' => hangul += 1, 'ぁ'..='ヿ' => kana += 1, '㐀'..='鿿' => han += 1, _ => {} }
        }
        // Korean and Japanese are written with Han characters as well. Chinese has Hangul or kana only in a name it quotes
        let id = if hangul * 3 > letters { "ko" } else if han * 3 > letters && (hangul + kana) * 10 < han { "zh" } else if (kana + han) * 3 > letters && kana > hangul { "ja" } else { "en" };
        Lang::get(id).unwrap_or(&LANGS[0])
    }
    pub fn get(id: &str) -> Option<&'static Lang> {
        LANGS.iter().find(|l| l.id == id)
    }
    pub fn prompt(&self, name: &str, args: &[(&str, &dyn Display)]) -> String {
        fill(self.prompts[name].trim_end(), args)
    }
    pub fn word(&self, key: &str) -> &str {
        self.words.say.get(key).unwrap_or_else(|| panic!("prompts/{}/words.toml has no \"{key}\"", self.id))
    }
    pub fn say(&self, key: &str, args: &[(&str, &dyn Display)]) -> String {
        fill(self.word(key), args)
    }
    pub fn list(&self, key: &str) -> &[String] {
        self.words.list.get(key).unwrap_or_else(|| panic!("prompts/{}/words.toml has no list \"{key}\"", self.id))
    }
    /// A limit counted in letters.
    pub fn room(&self, letters: usize) -> usize {
        letters * self.words.room
    }
    pub fn describe<'a>(&'a self, english: &'a str) -> &'a str {
        self.words.describe.get(english).map_or(english, String::as_str)
    }
    /// checks.json with every {key} in its texts replaced.
    pub fn checks(&self, args: &[(&str, &dyn Display)]) -> Value {
        fn walk(v: &mut Value, args: &[(&str, &dyn Display)]) {
            match v {
                Value::String(s) => *s = fill(s, args),
                Value::Array(xs) => xs.iter_mut().for_each(|x| walk(x, args)),
                Value::Object(m) => m.values_mut().for_each(|x| walk(x, args)),
                _ => {}
            }
        }
        let mut v = serde_json::from_str(self.checks).expect("checks.json");
        walk(&mut v, args);
        v
    }
    /// For the test that keeps the languages in step.
    pub fn keys(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self.words.say.iter().map(|(k, v)| (k.clone(), v.clone())).chain(self.words.list.iter().map(|(k, v)| (k.clone(), v.len().to_string())))
            .chain(self.prompts.iter().map(|(k, v)| (format!("{k}.md"), v.to_string()))).collect();
        out.sort();
        out
    }
}
