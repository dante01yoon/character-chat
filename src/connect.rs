//! What a story can be played with on this computer: products that are signed in, services with a key, and models that run here. Finding out calls no model.
use std::{io::{IsTerminal, Write}, path::PathBuf, process::Stdio, sync::Arc, time::Duration};

use anyhow::{Context, Result, bail};
use futures::future::join_all;
use serde_json::Value;

use crate::{acp::{AGENTS, Acp, look}, config::{Choice, Pays, env, installed}, model::*};

/// A service with OpenAI's chat API that is known to take a JSON schema. `key` is the environment variable its own documents use.
#[derive(Debug, PartialEq)]
pub struct Service { pub id: &'static str, pub name: &'static str, pub url: &'static str, pub key: &'static str, pub page: &'static str, /// Goes behind `models`, to get a short list.
    pub ask: &'static str }
const fn service(id: &'static str, name: &'static str, url: &'static str, key: &'static str, page: &'static str) -> Service { Service { id, name, url, key, page, ask: "" } }
/// Services that only draw: what to call them here, their name, the key and where to get one.
pub const DRAW: [(&str, &str, &str, &str); 4] = [
    ("comfy", "Comfy, for pictures", "COMFY_API_KEY", "https://platform.comfy.org/profile/api-keys"),
    ("fal", "fal, for pictures", "FAL_KEY", "https://fal.ai/dashboard/keys"),
    ("replicate", "Replicate, for pictures", "REPLICATE_API_TOKEN", "https://replicate.com/account/api-tokens"),
    ("stability", "Stability AI, for pictures", "STABILITY_API_KEY", "https://platform.stability.ai/dashboard/api-keys"),
];
pub const SERVICES: &[Service] = &[
    Service { ask: "?supported_parameters=structured_outputs&sort=most-popular&limit=20", ..service("openrouter", "OpenRouter", "https://openrouter.ai/api/v1", "OPENROUTER_API_KEY", "https://openrouter.ai/keys") },
    service("openai", "OpenAI API", "https://api.openai.com/v1", "OPENAI_API_KEY", "https://platform.openai.com/api-keys"),
    service("gemini", "Gemini API", "https://generativelanguage.googleapis.com/v1beta/openai", "GEMINI_API_KEY", "https://aistudio.google.com/apikey"),
    service("xai", "xAI API", "https://api.x.ai/v1", "XAI_API_KEY", "https://console.x.ai"),
    service("mistral", "Mistral", "https://api.mistral.ai/v1", "MISTRAL_API_KEY", "https://admin.mistral.ai/organization/api-keys"),
    service("moonshot", "Kimi API", "https://api.moonshot.ai/v1", "MOONSHOT_API_KEY", "https://platform.kimi.ai/console/api-keys"),
    service("vercel", "Vercel AI Gateway", "https://ai-gateway.vercel.sh/v1", "AI_GATEWAY_API_KEY", "https://vercel.com/docs/ai-gateway/authentication-and-byok"),
];
/// Models in the lists of the services that don't write text.
const OTHER: [&str; 22] = ["embed", "tts", "whisper", "audio", "image", "dall-e", "moderation", "realtime", "transcribe", "sora", "video", "veo", "imagen", "rerank", "ocr", "speech", "guard", "lyria", "live", "voice", "robotics", "search"];

/// The menu shows only this many of one connection in the menu. The rest are on the page of connections.
const MENU: usize = 8;
const MOST: usize = 500;
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind { App, Key, Local }
/// One product, service or server on the page of connections.
pub struct Connection { pub id: String, pub name: String, pub kind: Kind, pub pays: Pays, pub trouble: Option<Trouble>, pub models: Vec<Choice> }

fn choices(group: &str, budget: usize, models: Vec<(String, String, Arc<dyn Model>)>) -> Vec<Choice> {
    models.into_iter().take(MOST).enumerate().map(|(n, (id, name, model))| Choice { id: format!("{group}:{id}"), name, group: group.into(), model, budget, more: n >= MENU }).collect()
}
/// Products and services. Starting the products takes a few seconds, so the server keeps the answer.
pub async fn accounts(budget: usize) -> Vec<Connection> {
    let claude = async {
        let models = ["claude-opus-5-6", "claude-fable-5-2", "claude-sonnet-5-6", "claude-haiku-5-5"].map(|x| (x.to_string(), x.to_string(), Arc::new(Claude(x.into())) as Arc<dyn Model>)).into();
        app("claude", &CLAUDE, if std::env::var_os("ANTHROPIC_API_KEY").is_some() { Pays::Money } else { Pays::Plan }, "Claude subscription", budget, models).await
    };
    let codex = async {
        // Codex has no command that lists models, so this reads the list Codex keeps. Without it only the default Codex model shows
        let home = env("CODEX_HOME").map(PathBuf::from).or_else(|| std::env::home_dir().map(|h| h.join(".codex")));
        let cache: Value = home.and_then(|h| std::fs::read_to_string(h.join("models_cache.json")).ok()).and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default();
        let listed = cache["models"].as_array().into_iter().flatten().filter(|m| m["visibility"] == "list").filter_map(|m| m["slug"].as_str()).take(MENU - 1);
        let models = std::iter::once(None).chain(listed.map(|x| Some(x.to_string()))).map(|m| { let id = m.as_ref().map_or("codex".into(), |x| format!("codex:{x}")); (id.clone(), id, Arc::new(Codex(m)) as Arc<dyn Model>) }).collect();
        app("codex", &CODEX, Pays::Plan, "ChatGPT subscription", budget, models).await
    };
    let agents = join_all(AGENTS.iter().map(|agent| async move {
        let found = if installed(agent.program.command) { look(agent).await } else { Err(Trouble::Missing(&agent.program)) };
        let (trouble, models) = match found {
            Err(t) => (Some(t), vec![]),
            Ok((models, efforts)) => {
                let one = |m: Option<String>| Arc::new(Acp { agent, model: m, efforts: efforts.clone() }) as Arc<dyn Model>;
                (None, if models.is_empty() { vec![(agent.id.to_string(), agent.program.name.to_string(), one(None))] } else { models.into_iter().map(|(id, name)| (id.clone(), name, one(Some(id)))).collect() })
            }
        };
        Connection { id: agent.id.into(), name: agent.program.name.into(), kind: Kind::App, pays: agent.pays, trouble, models: choices(agent.program.name, budget.min(agent.budget), models) }
    }));
    let services = join_all(SERVICES.iter().map(|s| async move {
        let (trouble, models) = match env(s.key) { None => (Some(Trouble::NoKey(s)), vec![]), Some(key) => match list(s, &key).await { Ok(m) => (None, m), Err(t) => (Some(t), vec![]) } };
        Connection { id: s.id.into(), name: s.name.into(), kind: Kind::Key, pays: Pays::Money, trouble, models: choices(s.name, budget, models) }
    }));
    let (claude, codex, agents, services) = tokio::join!(claude, codex, agents, services);
    [claude, codex].into_iter().chain(agents).chain(services).collect()
}
async fn app(id: &str, p: &'static Program, pays: Pays, group: &str, budget: usize, models: Vec<(String, String, Arc<dyn Model>)>) -> Connection {
    let here = installed(p.command);
    let trouble = if here { models[0].2.trouble().await } else { Some(Trouble::Missing(p)) };
    Connection { id: id.into(), name: p.name.into(), kind: Kind::App, pays, trouble, models: choices(group, budget, if here { models } else { vec![] }) }
}
/// The models of a service that write text and take a schema, as far as it says so. The newest come first if it tells their age.
pub async fn list(s: &'static Service, key: &str) -> Result<Vec<(String, String, Arc<dyn Model>)>, Trouble> {
    let off = || Trouble::Unreachable(s.url.into());
    let r = reqwest::Client::new().get(format!("{}/models{}", s.url, s.ask)).bearer_auth(key).timeout(Duration::from_secs(8)).send().await.map_err(|_| off())?;
    if [400, 401, 403].contains(&r.status().as_u16()) { return Err(Trouble::Refused(s.url.into())); }
    let all: Value = r.error_for_status().map_err(|_| off())?.json().await.map_err(|_| off())?;
    let mut all: Vec<&Value> = all["data"].as_array().ok_or_else(off)?.iter().filter(|m| {
        let id = m["id"].as_str().unwrap_or("").to_lowercase();
        !id.is_empty() && !OTHER.iter().any(|x| id.contains(x)) && (m["type"].is_null() || m["type"] == "language" || m["type"] == "base") && m["capabilities"]["completion_chat"] != false
            && m["supported_parameters"].as_array().is_none_or(|x| x.iter().any(|p| p == "structured_outputs" || p == "response_format"))
    }).collect();
    if s.ask.is_empty() { all.sort_by_key(|m| std::cmp::Reverse(m["created"].as_u64().unwrap_or(0))); }
    Ok(all.into_iter().map(|m| {
        let id = m["id"].as_str().unwrap_or("").to_string();
        let efforts = [&m["reasoning"]["supported_efforts"], &m["capabilities"]["reasoning_effort"], &m["reasoning_efforts"]].into_iter().find_map(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
        let known = ["none", "minimal", "low", "medium", "high", "xhigh", "max"]; // in this order on the screen
        let mut efforts: Vec<String> = efforts.filter(|e| known.contains(e)).map(str::to_string).collect();
        efforts.sort_by_key(|e| known.iter().position(|k| k == e));
        (id.clone(), id.strip_prefix("models/").unwrap_or(&id).to_string(), Arc::new(OpenAi { url: s.url.into(), model: id, key: Some(key.into()), efforts, service: true }) as Arc<dyn Model>)
    }).collect())
}
/// Servers on this computer, by the port they use unless told otherwise. The first two are named even when they aren't running.
pub async fn locals(budget: usize) -> Vec<Connection> {
    const LOCAL: [(&str, &str); 6] = [("http://127.0.0.1:11434/v1", "Ollama"), ("http://127.0.0.1:1234/v1", "LM Studio"), ("http://127.0.0.1:9931/v1", "llama.cpp"), ("http://127.0.0.1:8080/v1", "127.0.0.1:8080"), ("http://127.0.0.1:8000/v1", "127.0.0.1:8000"), ("http://127.0.0.1:5001/v1", "KoboldCpp")];
    let ask = async |url: &'static str| { let r = reqwest::Client::new().get(format!("{url}/models")).timeout(Duration::from_millis(700)).send().await.ok()?; r.json::<Value>().await.ok().filter(|x| x["data"].is_array()) }; // other programs use these ports too
    LOCAL.iter().zip(join_all(LOCAL.map(|x| ask(x.0))).await).enumerate().filter(|(n, (_, r))| *n < 2 || r.is_some()).map(|(_, ((url, name), r))| {
        let all = r.unwrap_or_default();
        let name = match all["data"][0]["owned_by"].as_str() { Some("llamacpp") => "llama.cpp", Some("vllm") => "vLLM", _ => name };
        let models: Vec<_> = all["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str()).filter(|m| !m.to_lowercase().contains("embed")).map(|m| (m.to_string(), m.to_string(), Arc::new(OpenAi { url: (*url).into(), model: m.into(), key: None, efforts: vec![], service: false }) as Arc<dyn Model>)).collect();
        Connection { id: name.to_lowercase().replace([' ', '.', ':'], "-"), name: name.into(), kind: Kind::Local, pays: Pays::Free, trouble: all.is_null().then(|| Trouble::Unreachable((*url).into())), models: choices(name, budget, models) }
    }).collect()
}

/// Keys kept by `storyajar connect`, one `NAME=key` per line. It is in the home folder and not beside the stories, so no zip, commit or new version takes it along or leaves it behind.
fn file() -> Option<PathBuf> { env("KEYS").map(PathBuf::from).or_else(|| std::env::home_dir().map(|h| h.join(".storyajar").join("keys"))) }
fn kept() -> Vec<(String, String)> {
    file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default().lines().filter_map(|x| x.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect()
}
/// Read each time, so that a key saved while the server runs is found.
pub fn secret(name: &str) -> Option<String> { kept().into_iter().find(|(k, _)| k == name).map(|x| x.1).filter(|x| !x.is_empty()) }
/// Replaces the file in one step. Only its owner can read it, from the moment it exists.
fn keep(name: &str, key: &str) -> Result<PathBuf> {
    let file = file().context("There is no home folder. Point KEYS at a file.")?;
    let dir = file.parent().filter(|x| !x.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
    std::fs::create_dir_all(dir)?;
    let mut all = kept();
    all.retain(|(k, _)| k != name);
    if !key.is_empty() { all.push((name.into(), key.into())); }
    let mut new = tempfile::NamedTempFile::new_in(dir)?; // 600 on a Mac and Linux. On Windows the home folder is closed to others
    new.write_all(all.iter().map(|(k, v)| format!("{k}={v}\n")).collect::<String>().as_bytes())?;
    new.persist(&file).map_err(|e| e.error)?;
    Ok(file)
}
/// One line from the keyboard without showing it, or from a pipe.
fn hidden() -> Result<String> {
    if !std::io::stdin().is_terminal() { let mut x = String::new(); std::io::stdin().read_line(&mut x)?; return Ok(x.trim().into()); }
    // the shell turns the echo back on also when it is interrupted
    let mut cmd = if cfg!(windows) { let mut c = std::process::Command::new("powershell"); c.args(["-NoProfile", "-Command", "[Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR((Read-Host -AsSecureString)))"]); c }
        else { let mut c = std::process::Command::new("sh"); c.args(["-c", "trap 'stty echo' EXIT; trap 'exit 1' INT TERM; stty -echo; IFS= read -r x; printf %s \"$x\""]); c };
    let out = cmd.stdin(Stdio::inherit()).stderr(Stdio::inherit()).output()?;
    println!();
    if !out.status.success() { bail!("Nothing was saved."); }
    Ok(String::from_utf8(out.stdout)?.trim().into())
}
/// `storyajar connect`: says what there is, or takes a key for one service.
pub async fn connect(name: Option<&str>) -> Result<()> {
    let from = |k: &str| if std::env::var(k).is_ok_and(|x| !x.is_empty()) { "from the environment" } else if secret(k).is_some() { "saved" } else { "no key" };
    let known: Vec<(&str, &str, &str, &str)> = SERVICES.iter().map(|s| (s.id, s.name, s.key, s.page)).chain(DRAW).collect();
    let Some(name) = name else {
        println!("storyajar connect <name> saves a key, without showing it while you type.\n");
        for (id, what, key, _) in known { println!("  {id:<12}{what:<28}{}", from(key)); }
        println!("\nThe name of an environment variable, like MY_KEY for key_env in chat.toml, works too.\nProducts like Claude Code or OpenCode need no key here. Sign in to them in their own way.");
        return Ok(());
    };
    let (what, key, page) = match known.iter().find(|x| x.0 == name.to_lowercase()) {
        Some((_, what, key, page)) => (*what, *key, *page),
        None if name.starts_with(|c: char| c.is_ascii_uppercase()) && name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') => (name, name, ""),
        None => bail!("There is nothing called {name}. Run `storyajar connect` to see the names."), // a key given here by mistake would already be in the history of the shell
    };
    if !page.is_empty() { println!("Get a key for {what} at {page}"); }
    println!("Paste the key and press Enter. It doesn't show. Enter alone removes the saved one.");
    std::io::stdout().flush()?;
    let new = hidden()?;
    if new.chars().any(|c| c.is_whitespace() || c.is_control()) { bail!("That isn't one key. Nothing was saved."); }
    if let Some(s) = SERVICES.iter().find(|s| s.key == key && !new.is_empty()) {
        match list(s, &new).await { Ok(all) => println!("{what} takes it. Models that can play: {}", all.len()), Err(Trouble::Refused(_)) => bail!("{what} refuses this key. Nothing was saved."), Err(_) => println!("{what} couldn't be reached, so the key wasn't checked.") }
    }
    let file = keep(key, &new)?;
    println!("{} {}", if new.is_empty() { "Removed from" } else { "Saved in" }, file.display());
    if from(key) == "from the environment" { println!("{key} is also set in the environment, and that one is used first."); }
    if !new.is_empty() { println!("Nothing is sent or paid until you choose it. If StoryAjar is running, press Check again on its page of connections."); }
    Ok(())
}
