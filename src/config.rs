//! Decides what is plugged in: chat.toml if it exists, environment variables otherwise. See docs/ADAPTERS.md.
use std::{collections::{BTreeMap, HashMap}, path::{Path, PathBuf}, sync::Arc, time::Duration};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::{acp, art::*, connect::{self, Connection}, image::*, model::*, recipe::Recipe, store::*, turn::BUDGET};

fn key(name: &Option<String>) -> Result<Option<String>> { name.as_ref().map(|k| std::env::var(k).ok().filter(|x| !x.is_empty()).or_else(|| connect::secret(k)).with_context(|| format!("environment variable {k} is not set"))).transpose() }
/// One text model: { claude = "name" }, { codex = "name" }, { app = "antigravity:name" }, { url = "...", model = "..." } or { command = "..." }.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub claude: Option<String>,
    pub codex: Option<String>,
    /// Another product, from the list in `acp.rs`, with a model of it or without.
    pub app: Option<String>,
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
        if let Some(x) = &self.app {
            if self.claude.is_some() || self.codex.is_some() || self.url.is_some() || self.command.is_some() { bail!("Give each model exactly one of claude, codex, app, url and command."); }
            return Ok(Arc::new(acp::named(x).with_context(|| format!("There is no app called {x}. There are: {}", acp::AGENTS.iter().map(|a| a.id).collect::<Vec<_>>().join(", ")))?));
        }
        Ok(match (&self.claude, &self.codex, &self.url, &self.command) {
            (Some(m), None, None, None) => Arc::new(Claude(m.clone())),
            (None, Some(m), None, None) => Arc::new(Codex((!m.is_empty()).then(|| m.clone()))),
            (None, None, Some(url), None) => Arc::new(OpenAi { url: url.clone(), model: self.model.clone().unwrap_or("default".into()), key: key(&self.key_env)?, efforts: self.efforts.clone(), service: false }),
            (None, None, None, Some(c)) => Arc::new(Script { line: c.clone(), efforts: self.efforts.clone() }),
            _ => bail!("Give each model exactly one of claude, codex, app, url and command."),
        })
    }
}
/// One way to draw: exactly one of `codex = true`, `higgsfield`, `comfy`, `url` and `command`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ImageSpec {
    pub codex: bool,
    /// The model of the Higgsfield CLI.
    pub higgsfield: Option<String>,
    /// The address of a ComfyUI, or of Comfy Cloud.
    pub comfy: Option<String>,
    /// A workflow exported from ComfyUI with `%prompt%` in it, next to this file. Z-Image Turbo without one.
    pub workflow: Option<PathBuf>,
    /// Another one, for pictures of people who have a portrait already. It has a node titled `%reference%`. With `body`, another address.
    pub edit: Option<PathBuf>,
    pub url: Option<String>,
    /// What to send to `url`, if it doesn't speak OpenAI's shape. See `recipe.rs` for this and the next four.
    pub body: Option<serde_json::Value>,
    pub headers: BTreeMap<String, String>,
    pub form: bool,
    pub image: Option<String>,
    pub poll: Option<String>,
    pub name: Option<String>,
    pub model: Option<String>,
    pub quality: Option<String>,
    pub command: Option<String>,
    /// Whether `higgsfield`, `url` or `command` takes portraits to keep a face. The others are known.
    pub references: Option<bool>,
    pub key_env: Option<String>,
    /// What one picture costs in US dollars, to show before drawing.
    pub price: Option<f64>,
}
/// Who pays for a picture.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Pays { Free, Plan, Credit, Money, Unknown }
/// A way to draw to choose on screen.
#[derive(Clone)]
pub struct Pen { pub id: String, pub name: String, pub note: String, pub pays: Pays, pub price: Option<f64>, pub image: Arc<dyn ImageModel> }
impl ImageSpec {
    /// `dir` is where the file with the settings is.
    fn build(&self, dir: &Path) -> Result<Pen> {
        let flow = |f: &PathBuf| Workflow::read(&std::fs::read_to_string(dir.join(f)).with_context(|| format!("could not read {}", f.display()))?).with_context(|| f.display().to_string());
        let host = |x: &str| reqwest::Url::parse(x).ok().and_then(|u| Some(format!("{}{}", u.host_str()?, u.port().map_or(String::new(), |p| format!(":{p}"))))).with_context(|| "The address of an image model must start with http:// or https://.");
        let (name, note, pays, image): (&str, String, Pays, Arc<dyn ImageModel>) = match (self.codex, &self.higgsfield, &self.comfy, &self.url, &self.command) {
            (true, None, None, None, None) => ("ChatGPT subscription", "Codex".into(), Pays::Plan, Arc::new(CodexImage)),
            (false, Some(m), None, None, None) => ("Higgsfield", m.clone(), Pays::Credit, Arc::new(Higgsfield { model: m.clone(), references: self.references == Some(true) })),
            (false, None, Some(url), None, None) => {
                let (v2, key) = (is_cloud(url), key(&self.key_env)?);
                if v2 && key.is_none() { bail!("Comfy Cloud needs a key. Name the environment variable that holds it in key_env."); }
                let flows = (self.workflow.as_ref().map(flow).transpose()?, self.edit.as_ref().map(flow).transpose()?);
                let note = format!("{}, {}", host(url)?, self.workflow.as_ref().map_or("Z-Image Turbo".into(), |f| f.display().to_string()));
                let pays = if v2 { Pays::Credit } else if is_here(url) { Pays::Free } else { Pays::Unknown };
                (if v2 { "Comfy Cloud" } else { "ComfyUI" }, note, pays, Arc::new(Comfy { url: url.clone(), key, workflow: flows.0.unwrap_or_else(Workflow::own), edit: flows.1, v2 }))
            }
            (false, None, None, Some(url), None) if let Some(body) = &self.body => {
                let model = self.model.as_deref().unwrap_or("");
                if model.is_empty() && url.contains("%model%") { bail!("The url has %model% in it, so it needs a model."); }
                let of = |x: &str| x.replace("%model%", model);
                let url = of(url);
                let note = [host(&url)?, model.into()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
                let router = note.split(',').next() == Some("api.comfy.org");
                let recipe = Recipe { edit: self.edit.as_ref().map(|x| of(&x.to_string_lossy())), key: key(&self.key_env)?, headers: self.headers.clone(), body: body.clone(), form: self.form, image: self.image.clone(), poll: self.poll.clone(), router, url: url.clone() };
                ("Image server", note, if is_here(&url) { Pays::Free } else { Pays::Money }, Arc::new(recipe.checked()?))
            }
            _ if self.form || self.image.is_some() || self.poll.is_some() || !self.headers.is_empty() || self.body.is_some() => bail!("headers, body, form, image and poll go together with a url and a body."),
            (false, None, None, Some(url), None) => {
                let (model, host) = (self.model.clone().context("An image model with a url needs a model.")?, host(url)?);
                let references = self.references.unwrap_or(host == "api.openai.com");
                ("Image server", format!("{host}, {model}"), if is_here(url) { Pays::Free } else { Pays::Money }, Arc::new(OpenAiImage { url: url.clone(), model, quality: self.quality.clone(), key: key(&self.key_env)?, references }))
            }
            (false, None, None, None, Some(line)) => ("Your own command", String::new(), Pays::Unknown, Arc::new(Command { line: line.clone(), references: self.references == Some(true) })),
            _ => bail!("Give each image model exactly one of codex, higgsfield, comfy, url and command."),
        };
        let pays = if self.price.is_some_and(|p| p > 0.) && matches!(pays, Pays::Free | Pays::Unknown) { Pays::Money } else { pays };
        Ok(Pen { id: "default".into(), name: self.name.clone().unwrap_or(name.into()), note, pays, price: self.price, image })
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
    /// "codex", a command that draws, or a table with an ImageSpec.
    pub image: Option<toml::Value>,
    /// Extra ways to draw to choose from on screen, shown under these names.
    pub images: BTreeMap<String, ImageSpec>,
}

/// A text model to choose on screen. `budget` is how many letters of past conversation to send.
#[derive(Clone)]
pub struct Choice { pub id: String, pub name: String, pub group: String, pub model: Arc<dyn Model>, pub budget: usize, /// Too many for the menu, so only the page of connections has it.
    pub more: bool }

pub struct Plugged { pub text: Arc<dyn Model>, pub name: String, /// Draws when nothing else is chosen.
    pub image: Option<Pen>, /// The others in chat.toml.
    pub pens: Vec<Pen>, pub storage: Arc<dyn Storage>, pub budget: usize, own: bool, extra: Vec<(String, Arc<dyn Model>, Option<usize>)>, /// What was found, until someone looks again.
    accounts: tokio::sync::Mutex<Option<Vec<Arc<Connection>>>> }

/// A key can also be one that `storyajar connect` saved.
pub(crate) fn env(k: &str) -> Option<String> { std::env::var(k).ok().filter(|x| !x.is_empty()).or_else(|| if k.ends_with("_KEY") || k.ends_with("_TOKEN") { connect::secret(k) } else { None }) }
pub fn load(root: &Path) -> Result<Plugged> {
    let path = env("CONFIG").map(PathBuf::from);
    if path.as_ref().is_some_and(|p| !p.exists()) { bail!("The file named in CONFIG doesn't exist."); }
    let path = path.unwrap_or(root.join("chat.toml"));
    let f: File = if path.exists() { toml::from_str(&std::fs::read_to_string(&path)?).with_context(|| format!("could not read {}", path.display()))? } else { File::default() };
    let name = env("MODEL").unwrap_or_else(|| if env("MODEL_URL").is_some() { "default".into() } else { "claude-opus-5-6".into() });
    let rest: Arc<dyn Model> = match (&f.text, env("MODEL_URL")) {
        (Some(s), _) => s.build()?,
        (None, Some(url)) => Arc::new(OpenAi { url, model: name.clone(), key: env("MODEL_KEY"), efforts: vec![], service: false }),
        _ if acp::named(&name).is_some() => Arc::new(acp::named(&name).context("app")?),
        _ if name == "codex" || name.starts_with("codex:") => Arc::new(Codex(name.strip_prefix("codex:").map(str::to_string))),
        _ => Arc::new(Claude(name.clone())),
    };
    let mut own = HashMap::new();
    for (role, s) in [(Role::Judge, &f.judge), (Role::Act, &f.act), (Role::Review, &f.review), (Role::Note, &f.note)] { if let Some(s) = s { own.insert(role, s.build()?); } }
    let custom = f.text.is_some() || !own.is_empty();
    let dir = path.parent().unwrap_or(root);
    let image = match (env("IMAGE_COMMAND"), env("IMAGE"), env("IMAGE_URL"), f.image) {
        (Some(x), ..) => Some((if x == "codex" { named(&x) } else { ImageSpec { command: Some(x), ..Default::default() } }, dir)),
        (_, Some(x), ..) => Some((named(&x), Path::new(""))),
        (_, _, Some(url), _) => Some((ImageSpec { url: Some(url), model: env("IMAGE_MODEL"), key_env: env("IMAGE_KEY").map(|_| "IMAGE_KEY".into()), ..Default::default() }, dir)),
        (.., Some(toml::Value::String(x))) => Some((named(&x), dir)),
        (.., Some(x)) => Some((x.try_into().context("could not read [image]")?, dir)),
        _ => None,
    }.map(|(x, dir)| x.build(dir)).transpose()?;
    let pens = f.images.iter().map(|(k, x)| Ok(Pen { id: format!("My images:{k}"), name: k.clone(), ..x.build(dir).with_context(|| format!("[images.\"{k}\"]"))? })).collect::<Result<Vec<_>>>()?;
    let budget = env("BUDGET").map(|x| x.parse().context("BUDGET must be a number")).transpose()?.or(f.text.as_ref().and_then(|s| s.budget)).unwrap_or(match f.text.as_ref().map_or(Some(&name), |s| s.app.as_ref()).and_then(|x| acp::named(x)) { Some(x) => BUDGET.min(x.agent.budget), None => BUDGET });
    Ok(Plugged {
        text: if own.is_empty() { rest } else { Arc::new(ByRole { own, rest }) }, image, pens, budget, own: custom,
        name: if custom { "chat.toml".into() } else { name }, storage: Arc::new(Files(root.join("sessions"))),
        accounts: Default::default(), extra: f.models.iter().map(|(k, s)| Ok((k.clone(), s.build()?, s.budget))).collect::<Result<_>>()?,
    })
}

const COMFY: &str = "http://127.0.0.1:8188";
/// A ComfyUI as the environment describes it. The key is only for Comfy Cloud: another server has no use for it.
fn comfy(url: String) -> ImageSpec {
    ImageSpec { key_env: is_cloud(&url).then(|| "COMFY_API_KEY".into()), workflow: env("COMFY_WORKFLOW").map(Into::into), edit: env("COMFY_EDIT").map(Into::into), comfy: Some(url), ..Default::default() }
}
/// What IMAGE says. Anything that isn't a name is a command.
fn named(x: &str) -> ImageSpec {
    match x {
        "codex" => ImageSpec { codex: true, ..Default::default() },
        "comfy" => comfy(env("COMFY_URL").unwrap_or(COMFY.into())),
        _ => {
            let (name, model) = x.split_once(':').map_or((x, None), |(a, b)| (a, Some(b.to_string())));
            if let (true, Some(_)) = (name == "higgsfield", &model) { return ImageSpec { higgsfield: model, ..Default::default() }; }
            match services().remove(name) { Some(s) => ImageSpec { model: model.or(s.model), ..s }, None => ImageSpec { command: Some(x.into()), ..Default::default() } }
        }
    }
}
/// The services known by name.
fn services() -> BTreeMap<String, ImageSpec> { toml::from_str(include_str!("recipes.toml")).expect("recipes.toml") }

pub(crate) fn installed(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)).is_file())) // on Windows npm also leaves a `name` that can't be started
}
impl Plugged {
    /// Finds the ways to draw on this computer. Looking for them draws nothing. The connected one comes first.
    pub async fn images(&self) -> Vec<Pen> {
        let mut out: Vec<Pen> = self.image.iter().chain(&self.pens).cloned().collect();
        let mut add = |id: &str, x: ImageSpec| match x.build(Path::new("")) {
            Ok(p) => if !out.iter().any(|o| (&o.note, o.pays) == (&p.note, p.pays)) { out.push(Pen { id: id.into(), ..p }); },
            Err(e) => eprintln!("{e:#}"),
        };
        if installed("codex") { add("codex", ImageSpec { codex: true, ..Default::default() }); }
        if installed(HIGGSFIELD.command) { add("higgsfield", ImageSpec { higgsfield: Some("z_image".into()), ..Default::default() }); }
        let here = env("COMFY_URL").unwrap_or(COMFY.into());
        if is_cloud(&here) && env("COMFY_API_KEY").is_some() || reqwest::Client::new().get(format!("{}/system_stats", here.trim_end_matches('/'))).timeout(Duration::from_millis(700)).send().await.is_ok_and(|r| r.status().is_success()) { add("comfy", comfy(here)); }
        for (id, x) in services() { if x.key_env.as_deref().and_then(env).is_some() { add(&id, x); } }
        if env("COMFY_API_KEY").is_some() { add("comfy-cloud", comfy("https://cloud.comfy.org".into())); }
        out
    }
    /// Everything the page of connections shows. `again` looks anew for products and keys; servers on this computer are asked each time.
    pub async fn connections(&self, again: bool) -> Vec<Arc<Connection>> {
        // shortcut: assumes 8000 letters for local models instead of asking their context length. Raise it with BUDGET if yours is larger
        let locals = connect::locals(if env("BUDGET").is_some() { self.budget } else { 8000 });
        let accounts = async {
            let mut kept = self.accounts.lock().await; // whoever comes meanwhile waits for the same answer
            if again || kept.is_none() { *kept = Some(connect::accounts(self.budget).await.into_iter().map(Arc::new).collect()); }
            kept.clone().unwrap_or_default()
        };
        let (accounts, locals) = tokio::join!(accounts, locals);
        accounts.into_iter().chain(locals.into_iter().map(Arc::new)).collect()
    }
    /// Finds the models usable on this computer. The first is the default.
    pub async fn models(&self) -> Vec<Choice> {
        let default = Choice { id: "default".into(), name: self.name.clone(), group: "Default".into(), model: self.text.clone(), budget: self.budget, more: false };
        let extra = self.extra.iter().map(|(k, m, budget)| Choice { id: format!("My models:{k}"), name: k.clone(), group: "My models".into(), model: m.clone(), budget: budget.unwrap_or(self.budget), more: false });
        let found = self.connections(false).await;
        std::iter::once(default).chain(extra.chain(found.iter().flat_map(|c| c.models.iter().cloned())).filter(|c| self.own || c.name != self.name)).collect()
    }
}
