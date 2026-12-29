//! Decides what is plugged in: chat.toml if it exists, environment variables otherwise. See docs/ADAPTERS.md.
use std::{collections::{BTreeMap, HashMap}, path::{Path, PathBuf}, sync::Arc, time::Duration};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::{art::*, model::*, store::*, turn::BUDGET};

/// One text model: { claude = "name" }, { codex = "name" }, { url = "...", model = "..." } or { command = "..." }.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub claude: Option<String>,
    pub codex: Option<String>,
    pub url: Option<String>,
    pub model: Option<String>,
    /// The name of the environment variable that holds the key. Keys are never written in the file.
    pub key_env: Option<String>,
    pub command: Option<String>,
    /// The efforts to offer on screen, for `url` and `command`. Claude and Codex bring their own.
    #[serde(default)]
    pub efforts: Vec<String>,
    /// How many letters of past conversation it can take, in `[text]` and `[models]`.
    pub budget: Option<usize>,
}
impl Spec {
    fn build(&self) -> Result<Arc<dyn Model>> {
        Ok(match (&self.claude, &self.codex, &self.url, &self.command) {
            (Some(m), None, None, None) => Arc::new(Claude(m.clone())),
            (None, Some(m), None, None) => Arc::new(Codex((!m.is_empty()).then(|| m.clone()))),
            (None, None, Some(url), None) => Arc::new(OpenAi { url: url.clone(), model: self.model.clone().unwrap_or("default".into()), key: self.key_env.as_ref().map(|k| std::env::var(k).with_context(|| format!("environment variable {k} is not set"))).transpose()?, efforts: self.efforts.clone() }),
            (None, None, None, Some(c)) => Arc::new(Script { line: c.clone(), efforts: self.efforts.clone() }),
            _ => bail!("Give each model exactly one of claude, codex, url and command."),
        })
    }
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct File {
    pub text: Option<Spec>,
    pub judge: Option<Spec>,
    pub act: Option<Spec>,
    pub review: Option<Spec>,
    pub note: Option<Spec>,
    /// Extra text models to choose from on screen, shown under these names.
    pub models: BTreeMap<String, Spec>,
    /// "codex", or a command that draws.
    pub image: Option<String>,
}

/// A text model to choose on screen. `budget` is how many letters of past conversation to send.
#[derive(Clone)]
pub struct Choice { pub id: String, pub name: String, pub group: String, pub model: Arc<dyn Model>, pub budget: usize }

pub struct Plugged { pub text: Arc<dyn Model>, pub name: String, pub image: Option<Arc<dyn ImageModel>>, pub storage: Arc<dyn Storage>, pub budget: usize, own: bool, extra: Vec<(String, Arc<dyn Model>, Option<usize>)> }

fn env(k: &str) -> Option<String> { std::env::var(k).ok().filter(|x| !x.is_empty()) }
pub fn load(root: &Path) -> Result<Plugged> {
    let path = env("CONFIG").map(PathBuf::from);
    if path.as_ref().is_some_and(|p| !p.exists()) { bail!("The file named in CONFIG doesn't exist."); }
    let path = path.unwrap_or(root.join("chat.toml"));
    let f: File = if path.exists() { toml::from_str(&std::fs::read_to_string(&path)?).with_context(|| format!("could not read {}", path.display()))? } else { File::default() };
    let name = env("MODEL").unwrap_or_else(|| if env("MODEL_URL").is_some() { "default".into() } else { "claude-opus-5-6".into() });
    let rest: Arc<dyn Model> = match (&f.text, env("MODEL_URL")) {
        (Some(s), _) => s.build()?,
        (None, Some(url)) => Arc::new(OpenAi { url, model: name.clone(), key: env("MODEL_KEY"), efforts: vec![] }),
        _ if name == "codex" || name.starts_with("codex:") => Arc::new(Codex(name.strip_prefix("codex:").map(str::to_string))),
        _ => Arc::new(Claude(name.clone())),
    };
    let mut own = HashMap::new();
    for (role, s) in [(Role::Judge, &f.judge), (Role::Act, &f.act), (Role::Review, &f.review), (Role::Note, &f.note)] { if let Some(s) = s { own.insert(role, s.build()?); } }
    let custom = f.text.is_some() || !own.is_empty();
    let image: Option<Arc<dyn ImageModel>> = match env("IMAGE_COMMAND").or(env("IMAGE")).or(f.image) { None => None, Some(x) if x == "codex" => Some(Arc::new(CodexImage)), Some(x) => Some(Arc::new(Command(x))) };
    let budget = env("BUDGET").map(|x| x.parse().context("BUDGET must be a number")).transpose()?.or(f.text.as_ref().and_then(|s| s.budget)).unwrap_or(BUDGET);
    Ok(Plugged {
        text: if own.is_empty() { rest } else { Arc::new(ByRole { own, rest }) }, image, budget, own: custom,
        name: if custom { "chat.toml".into() } else { name }, storage: Arc::new(Files(root.join("sessions"))),
        extra: f.models.iter().map(|(k, s)| Ok((k.clone(), s.build()?, s.budget))).collect::<Result<_>>()?,
    })
}

fn installed(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)).is_file())) // on Windows npm also leaves a `name` that can't be started
}
impl Plugged {
    /// Finds the models usable on this computer. The first is the default.
    pub async fn models(&self) -> Vec<Choice> {
        let mut out = vec![Choice { id: "default".into(), name: self.name.clone(), group: "Default".into(), model: self.text.clone(), budget: self.budget }];
        let mut add = |group: &str, name: String, model: Arc<dyn Model>, budget: usize| if self.own || name != self.name { out.push(Choice { id: format!("{group}:{name}"), name, group: group.into(), model, budget }); };
        for (k, m, budget) in &self.extra { add("My models", k.clone(), m.clone(), budget.unwrap_or(self.budget)); }
        if installed("claude") { for x in ["claude-opus-5-6", "claude-fable-5-2", "claude-sonnet-5-6", "claude-haiku-5-5"] { add("Claude subscription", x.into(), Arc::new(Claude(x.into())), self.budget); } }
        if installed("codex") {
            // Codex has no command that lists models, so this reads the list Codex keeps. Without it only the default Codex model shows
            let home = env("CODEX_HOME").map(PathBuf::from).or_else(|| std::env::home_dir().map(|h| h.join(".codex")));
            let cache: serde_json::Value = home.and_then(|h| std::fs::read_to_string(h.join("models_cache.json")).ok()).and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default();
            add("ChatGPT subscription", "codex".into(), Arc::new(Codex(None)), self.budget);
            for x in cache["models"].as_array().into_iter().flatten().filter(|m| m["visibility"] == "list").filter_map(|m| m["slug"].as_str()).take(8) { add("ChatGPT subscription", format!("codex:{x}"), Arc::new(Codex(Some(x.into()))), self.budget); }
        }
        let local = async |url: &'static str| { let r = reqwest::Client::new().get(format!("{url}/models")).timeout(Duration::from_millis(700)).send().await.ok()?; r.json::<serde_json::Value>().await.ok() };
        const LOCAL: [(&str, &str); 2] = [("http://127.0.0.1:11434/v1", "Ollama"), ("http://127.0.0.1:1234/v1", "LM Studio")];
        for ((url, group), r) in LOCAL.iter().zip(futures::future::join_all(LOCAL.map(|x| local(x.0))).await) {
            // shortcut: assumes 8000 letters for local models instead of asking their context length. Raise it with BUDGET if yours is larger
            let budget = if env("BUDGET").is_some() { self.budget } else { 8000 };
            for m in r.unwrap_or_default()["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str()).filter(|m| !m.to_lowercase().contains("embed")) { add(group, m.into(), Arc::new(OpenAi { url: (*url).into(), model: m.into(), key: None, efforts: vec![] }), budget); }
        }
        out
    }
}
