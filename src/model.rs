//! Every model call goes through here. To add a model, implement Model or use the command adapter.
use std::{collections::HashMap, io::Write, path::Path, process::Stdio, sync::{Arc, OnceLock, atomic::{AtomicUsize, Ordering::SeqCst}}, time::Duration};

use anyhow::{Context, Result, bail};
use futures::{StreamExt, future::BoxFuture};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use crate::{connect::Service, lang::Lang};
use tokio::{io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader}, process::Command};

/// What a call is for. Used to pick a different model per job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role { Judge, Act, Review, Note, Write }

pub type OnText<'a> = &'a (dyn Fn(&str) + Send + Sync);
#[derive(Clone)]
pub struct Call<'a> {
    pub role: Role,
    pub system: String,
    pub prompt: String,
    /// Places in `prompt`, in bytes and from front to back. What stands before the last of them comes back unchanged with the next turn, so a model with a cache can keep it.
    pub seams: Vec<usize>,
    /// If true, think a little longer.
    pub careful: bool,
    /// How hard the player asked the model to think, one of its `efforts`. It replaces the usual level of a careful call.
    pub effort: Option<String>,
    /// If set, the answer is JSON text of this shape.
    pub schema: Option<Value>,
    pub timeout: Duration,
    pub on_text: Option<OnText<'a>>,
}
impl Call<'_> {
    pub fn new(role: Role, system: impl Into<String>, prompt: impl Into<String>) -> Self {
        Call { role, system: system.into(), prompt: prompt.into(), seams: vec![], careful: false, effort: None, schema: None, timeout: Duration::from_secs(120), on_text: None }
    }
    pub fn json(mut self, schema: Value) -> Self {
        self.schema = Some(schema);
        self
    }
    pub fn effort(&self) -> &str {
        if self.careful { self.effort.as_deref().unwrap_or("medium") } else { "low" }
    }
    /// The instructions, with the shape in words for a model that can't be given a schema.
    pub(crate) fn instructions(&self) -> String {
        match &self.schema { Some(s) => format!("{}\n\n{}\n{s}", self.system, Lang::of(&self.system).word("json_only")), None => self.system.clone() }
    }
    pub(crate) fn piece(&self, text: &str) {
        if self.schema.is_none() && let Some(f) = self.on_text { f(text); }
    }
}
/// What a call read, in tokens. A model that keeps no cache, or doesn't say, has only the total. What is in neither part of the cache was read afresh.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tokens {
    #[serde(rename = "tokens")]
    pub total: u64,
    /// Read afresh and put in the cache, which costs more than a plain read.
    #[serde(default, rename = "cacheWrite", skip_serializing_if = "none")]
    pub write: u64,
    /// Taken from the cache, which costs a small part of a plain read.
    #[serde(default, rename = "cacheRead", skip_serializing_if = "none")]
    pub read: u64,
}
fn none(n: &u64) -> bool { *n == 0 }
impl From<u64> for Tokens { fn from(total: u64) -> Self { Tokens { total, ..Default::default() } } }
impl std::ops::AddAssign for Tokens { fn add_assign(&mut self, x: Self) { self.total += x.total; self.write += x.write; self.read += x.read; } }
#[derive(Clone, Debug, PartialEq)]
pub struct Reply { pub text: String, pub tokens: Tokens }

pub trait Model: Send + Sync {
    fn call<'a>(&'a self, call: Call<'a>) -> BoxFuture<'a, Result<Reply>>;
    /// The levels of thinking the player can choose from. Empty if there is nothing to choose.
    fn efforts(&self) -> Vec<String> { vec![] }
    /// Why it can't answer, found out without asking a model anything. What can't be told that way shows with the first answer.
    fn trouble(&self) -> BoxFuture<'_, Option<Trouble>> { Box::pin(async { None }) }
}
/// A program that brings a subscription.
#[derive(Debug, PartialEq)]
pub struct Program { pub command: &'static str, pub name: &'static str, pub page: &'static str, pub login: &'static str }
pub const CLAUDE: Program = Program { command: "claude", name: "Claude Code", page: "https://code.claude.com/docs/en/setup", login: "claude auth login" };
pub const CODEX: Program = Program { command: "codex", name: "Codex", page: "https://learn.chatgpt.com/docs/codex/cli", login: "codex login" };
pub const HIGGSFIELD: Program = Program { command: "higgsfield", name: "Higgsfield CLI", page: "https://github.com/higgsfield-ai/cli", login: "higgsfield auth login" };
#[derive(Debug, PartialEq)]
pub enum Trouble { Missing(&'static Program), SignedOut(&'static Program), /// The first version that will do.
    Old(&'static Program, String), Odd(&'static Program), Unreachable(String), Refused(String), NoKey(&'static Service) }
impl Trouble {
    /// One word for a screen.
    pub fn kind(&self) -> &'static str {
        match self { Trouble::Missing(_) => "missing", Trouble::SignedOut(_) => "signed_out", Trouble::Old(..) => "old", Trouble::Odd(_) => "odd", Trouble::Unreachable(_) => "unreachable", Trouble::Refused(_) => "refused", Trouble::NoKey(_) => "no_key" }
    }
    /// What is wrong and how to put it right.
    pub fn say(&self, l: &Lang) -> String {
        match self {
            Trouble::Missing(p) => l.say("model_missing", &[("name", &p.name), ("page", &p.page), ("login", &p.login)]),
            Trouble::SignedOut(p) => l.say("model_signed_out", &[("name", &p.name), ("login", &p.login)]),
            Trouble::Old(p, since) => l.say("model_old", &[("name", &p.name), ("since", since), ("page", &p.page)]),
            Trouble::Odd(p) => l.say("model_odd", &[("name", &p.name), ("login", &p.login)]),
            Trouble::NoKey(s) => l.say("model_no_key", &[("name", &s.name), ("page", &s.page), ("command", &format!("storyajar connect {}", s.id)), ("key", &s.key)]),
            Trouble::Unreachable(url) => l.say("model_unreachable", &[("url", url)]),
            Trouble::Refused(url) => l.say("model_refused", &[("url", url)]),
        }
    }
}
pub fn levels() -> Vec<String> { ["low", "medium", "high", "xhigh", "max"].map(str::to_string).into() }

/// The model with the effort the player chose. Only writing the answer changes. The jobs around it stay quick.
pub struct Tuned<'m> { pub model: &'m dyn Model, pub effort: Option<String> }
impl Model for Tuned<'_> {
    fn call<'a>(&'a self, mut call: Call<'a>) -> BoxFuture<'a, Result<Reply>> {
        if self.effort.is_some() { (call.effort, call.timeout) = (self.effort.clone(), Duration::from_secs(600)); }
        self.model.call(call)
    }
}

/// Reads a JSON answer. Asks once more if the shape is wrong.
pub async fn parsed<T: DeserializeOwned>(model: &dyn Model, call: Call<'_>) -> Result<(T, Tokens)> {
    let once = async || -> Result<(T, Tokens)> { let r = model.call(call.clone()).await?; Ok((serde_json::from_str(&r.text).context("the model sent an answer of the wrong shape")?, r.tokens)) };
    match once().await { Ok(x) => Ok(x), Err(_) => once().await }
}

/// A different model per job. `rest` takes the jobs that aren't listed.
pub struct ByRole { pub own: HashMap<Role, Arc<dyn Model>>, pub rest: Arc<dyn Model> }
impl Model for ByRole {
    fn call<'a>(&'a self, call: Call<'a>) -> BoxFuture<'a, Result<Reply>> {
        self.own.get(&call.role).unwrap_or(&self.rest).call(call)
    }
    fn efforts(&self) -> Vec<String> { self.own.get(&Role::Act).unwrap_or(&self.rest).efforts() }
    fn trouble(&self) -> BoxFuture<'_, Option<Trouble>> {
        let rest = [Role::Judge, Role::Act, Role::Review, Role::Note].iter().any(|r| !self.own.contains_key(r)).then_some(&self.rest);
        Box::pin(async move { futures::future::join_all(self.own.values().chain(rest).map(|m| m.trouble())).await.into_iter().flatten().next() })
    }
}

/// Runs a command and hands over its output line by line. Dropping it ends the command.
async fn run(mut cmd: Command, input: &str, timeout: Duration, mut line: impl FnMut(&str)) -> Result<(bool, String)> {
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true).spawn().with_context(|| format!("Could not start `{}`. Is it installed and on your PATH? The README lists the other models you can use.", cmd.as_std().get_program().to_string_lossy()))?;
    let (mut stdin, stdout, mut stderr) = (child.stdin.take().context("stdin")?, child.stdout.take().context("stdout")?, child.stderr.take().context("stderr")?);
    let work = async {
        let write = async { let _ = stdin.write_all(input.as_bytes()).await; drop(stdin); };
        let read = async { let mut rows = BufReader::new(stdout).lines(); while let Some(x) = rows.next_line().await? { line(&x); } anyhow::Ok(()) };
        let mut why = Vec::new();
        let (_, r, _) = tokio::join!(write, read, stderr.read_to_end(&mut why));
        r?;
        anyhow::Ok((child.wait().await?.success(), String::from_utf8_lossy(&why).trim().to_string()))
    };
    tokio::time::timeout(timeout, work).await.context("the model didn't answer in time")?
}
/// Asks an installed program whether it is signed in. `no` is what it says, without spaces, when it isn't.
pub async fn signed_in(p: &'static Program, args: [&str; 2], no: &[&str]) -> Option<Trouble> {
    let mut cmd = Command::new(p.command);
    cmd.args(args).current_dir(empty().ok()?);
    let mut said = String::new();
    match run(cmd, "", Duration::from_secs(10), |x| said += x).await {
        Err(e) if e.downcast_ref::<std::io::Error>().is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) => Some(Trouble::Missing(p)),
        Ok((false, why)) if { let said = (said + &why).replace(' ', ""); no.iter().any(|x| said.contains(x)) } => Some(Trouble::SignedOut(p)),
        _ => None,
    }
}
/// A folder with nothing in it, so that a program started there finds no settings of a project.
fn empty() -> Result<&'static Path> {
    static EMPTY: OnceLock<tempfile::TempDir> = OnceLock::new();
    let dir = match EMPTY.get() { Some(x) => x, None => { let d = tempfile::Builder::new().prefix("storyajar-").tempdir()?; EMPTY.get_or_init(|| d) } }.path();
    std::fs::create_dir_all(dir)?; // systems clean their temporary folder, and then nothing could be started in it
    Ok(dir)
}
/// An address without a password or key that may be in it.
fn shown(url: &str) -> String {
    let Ok(mut u) = reqwest::Url::parse(url) else { return "MODEL_URL".into() };
    let _ = (u.set_username(""), u.set_password(None));
    u.set_query(None);
    u.to_string()
}
pub(crate) fn head(x: &str, n: usize) -> String {
    x.chars().take(n).collect()
}

/// The JSON in an answer that may have words or a fence around it.
pub(crate) fn object(x: &str) -> String { match (x.find('{'), x.rfind('}')) { (Some(a), Some(b)) if a < b => x[a..=b].into(), _ => String::new() } }

/// How long Claude keeps the record: as long as Claude Code keeps the rest, or it refuses the call. That is an hour with a subscription and five minutes with a key.
/// Which one it takes shows only when it refuses. The last is no mark at all.
fn marks() -> [Value; 3] { [json!({ "type": "ephemeral", "ttl": "1h" }), json!({ "type": "ephemeral" }), Value::Null] }
static MARK: AtomicUsize = AtomicUsize::new(0);
/// The prompt cut at its seams, marked at the last one. Claude Code itself marks only the very end, which is different every turn.
pub fn marked(call: &Call, mark: &Value) -> Value {
    let mut from = 0;
    let mut content: Vec<Value> = call.seams.iter().copied().chain([call.prompt.len()]).map(|at| { let text = &call.prompt[from..at]; from = at; json!({ "type": "text", "text": text }) }).collect();
    if let Some(last) = call.seams.len().checked_sub(1) && !mark.is_null() { content[last]["cache_control"] = mark.clone(); }
    json!({ "type": "user", "message": { "role": "user", "content": content } })
}
/// Claude through the installed Claude Code, signed in however its owner signed in: an API key if ANTHROPIC_API_KEY is set, the login otherwise. No tools, in an empty folder.
pub struct Claude(pub String);
impl Model for Claude {
    fn efforts(&self) -> Vec<String> { levels() }
    fn trouble(&self) -> BoxFuture<'_, Option<Trouble>> { Box::pin(signed_in(&CLAUDE, ["auth", "status"], &["\"loggedIn\":false"])) }
    fn call<'a>(&'a self, call: Call<'a>) -> BoxFuture<'a, Result<Reply>> {
        Box::pin(async move {
            // a file, because a world is longer than Windows lets a command be
            let mut system = tempfile::Builder::new().prefix("storyajar-").tempfile()?;
            system.write_all(call.system.as_bytes())?;
            loop {
                let mut cmd = Command::new(CLAUDE.command);
                cmd.args(["-p", "--safe-mode", "--setting-sources", "", "--strict-mcp-config", "--tools", "", "--no-session-persistence", "--model", &self.0, "--effort", call.effort(), "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--system-prompt-file"]).arg(system.path())
                    .current_dir(empty()?);
                if let Some(s) = &call.schema { cmd.args(["--json-schema", &s.to_string()]); }
                let (mut done, mark) = (Value::Null, MARK.load(SeqCst));
                let (_, why) = run(cmd, &marked(&call, &marks()[mark]).to_string(), call.timeout, |x| {
                    let Ok(m) = serde_json::from_str::<Value>(x) else { return };
                    if m["type"] == "result" { done = m; } else if m["type"] == "stream_event" && m["event"]["delta"]["type"] == "text_delta" && let Some(t) = m["event"]["delta"]["text"].as_str() { call.piece(t); }
                }).await?;
                if done.is_null() || done["is_error"] == true {
                    let why = done["result"].as_str().or(done["subtype"].as_str()).map_or_else(|| head(&why, 300), str::to_string);
                    if why.contains("cache_control") && mark + 1 < marks().len() { MARK.store(mark + 1, SeqCst); continue; }
                    bail!("Claude couldn't answer. {why}");
                }
                let count = |k: &str| done["usage"][k].as_u64().unwrap_or(0);
                let (write, read) = (count("cache_creation_input_tokens"), count("cache_read_input_tokens"));
                let tokens = Tokens { total: count("input_tokens") + write + read, write, read };
                return Ok(Reply { text: if call.schema.is_some() { done["structured_output"].to_string() } else { done["result"].as_str().unwrap_or("").into() }, tokens });
            }
        })
    }
}

/// Text from other people's worlds goes into Codex, so connected apps (mail and so on), plugins, the browser and memory are all switched off.
pub fn codex_safe() -> Vec<&'static str> {
    let mut xs = vec!["exec", "--skip-git-repo-check", "--ephemeral", "--ignore-user-config", "--ignore-rules"];
    for x in ["apps", "plugins", "hooks", "memories", "browser_use", "browser_use_external", "in_app_browser", "multi_agent"] { xs.extend(["--disable", x]); }
    xs
}
/// Your own ChatGPT subscription. Calls the installed Codex in an empty folder with commands, web search and connected apps off. The text arrives in one piece.
pub struct Codex(pub Option<String>);
impl Model for Codex {
    fn efforts(&self) -> Vec<String> { levels() }
    fn trouble(&self) -> BoxFuture<'_, Option<Trouble>> {
        // with a key in CODEX_API_KEY it answers without being signed in
        Box::pin(async { signed_in(&CODEX, ["login", "status"], &["Notloggedin"]).await.filter(|t| !matches!(t, Trouble::SignedOut(_)) || std::env::var_os("CODEX_API_KEY").is_none()) })
    }
    fn call<'a>(&'a self, call: Call<'a>) -> BoxFuture<'a, Result<Reply>> {
        Box::pin(async move {
            let dir = tempfile::Builder::new().prefix("storyajar-").tempdir()?;
            let (system, schema) = (dir.path().join("system.md"), dir.path().join("schema.json"));
            tokio::fs::write(&system, &call.system).await?;
            let mut cmd = Command::new(CODEX.command);
            cmd.args(codex_safe()).args(["--disable", "shell_tool", "--disable", "unified_exec", "--disable", "image_generation", "--json", "-s", "read-only", "-C"]).arg(dir.path())
                .args(["-c", &format!("model_instructions_file={}", json!(system)), "-c", "web_search=\"disabled\"", "-c", &format!("model_reasoning_effort=\"{}\"", call.effort())]).env_remove("OPENAI_API_KEY");
            if let Some(m) = &self.0 { cmd.args(["-m", m]); }
            if let Some(s) = &call.schema { tokio::fs::write(&schema, s.to_string()).await?; cmd.arg("--output-schema").arg(&schema); }
            cmd.arg("-");
            let (mut text, mut tokens, mut why) = (String::new(), Tokens::default(), String::new());
            let (_, errors) = run(cmd, &call.prompt, call.timeout, |x| {
                let Ok(m) = serde_json::from_str::<Value>(x) else { return };
                match m["type"].as_str() {
                    Some("item.completed") if m["item"]["type"] == "agent_message" => text = m["item"]["text"].as_str().unwrap_or("").into(),
                    Some("turn.completed") => tokens = Tokens { total: m["usage"]["input_tokens"].as_u64().unwrap_or(0), read: m["usage"]["cached_input_tokens"].as_u64().unwrap_or(0), write: 0 },
                    Some("error" | "turn.failed") => why = m["message"].as_str().or(m["error"]["message"].as_str()).unwrap_or("").into(),
                    _ => {}
                }
            }).await?;
            if text.trim().is_empty() { bail!("Codex couldn't answer. {}", if why.is_empty() { errors.chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect() } else { why }); }
            call.piece(&text);
            Ok(Reply { text, tokens })
        })
    }
}

/// Whether a server is there and takes the key.
pub async fn answers(url: &str, path: &str, key: Option<&str>) -> Option<Trouble> {
    let mut req = reqwest::Client::new().get(format!("{}/{path}", url.trim_end_matches('/'))).timeout(Duration::from_secs(5));
    if let Some(k) = key { req = req.bearer_auth(k); }
    match req.send().await { Err(_) => Some(Trouble::Unreachable(shown(url))),
        Ok(r) if r.status() == 401 || r.status() == 400 && key.is_some() => Some(Trouble::Refused(shown(url))), // Gemini and xAI say 400 to a wrong key. 403 can be a good one that may not list models
        _ => None,
    }
}
/// Any model behind an OpenAI-style address: LM Studio, Ollama, llama.cpp, vLLM, mlx_lm.
pub struct OpenAi { pub url: String, pub model: String, pub key: Option<String>, pub efforts: Vec<String>, /// One of the services in `connect.rs`. They get only the fields that all of them know, and each job says how hard to think.
    pub service: bool }
impl Model for OpenAi {
    fn efforts(&self) -> Vec<String> { self.efforts.clone() }
    fn trouble(&self) -> BoxFuture<'_, Option<Trouble>> {
        Box::pin(answers(&self.url, "models", self.key.as_deref()))
    }
    fn call<'a>(&'a self, call: Call<'a>) -> BoxFuture<'a, Result<Reply>> {
        Box::pin(async move {
            let mut body = json!({ "model": self.model, "stream": true, "stream_options": { "include_usage": true }, "max_tokens": 2000, "chat_template_kwargs": { "enable_thinking": false },
                "messages": [{ "role": "system", "content": call.instructions() }, { "role": "user", "content": call.prompt }] });
            if self.service {
                if let Some(b) = body.as_object_mut() { for k in ["chat_template_kwargs", "max_tokens", "stream_options"] { b.remove(k); } }
                if self.efforts.iter().any(|e| e == call.effort()) { body["reasoning_effort"] = json!(call.effort()); }
            }
            if call.role == Role::Write && let Some(b) = body.as_object_mut() { b.remove("max_tokens"); } // a whole world is ten times as long
            if let Some(s) = &call.schema { body["response_format"] = json!({ "type": "json_schema", "json_schema": { "name": "result", "strict": true, "schema": s } }); }
            if call.careful && let Some(e) = &call.effort { // thinking counts towards the length, so both limits go
                body["reasoning_effort"] = json!(e);
                if let Some(b) = body.as_object_mut() { b.remove("chat_template_kwargs"); b.remove("max_tokens"); }
            }
            let mut req = reqwest::Client::new().post(format!("{}/chat/completions", self.url.trim_end_matches('/'))).timeout(call.timeout).json(&body);
            if let Some(k) = &self.key { req = req.bearer_auth(k); }
            let res = req.send().await.context("could not reach the model server")?;
            if res.status() == 401 { bail!("The model server refuses the key."); } // some repeat a part of it
            if !res.status().is_success() {
                let (s, mut why) = (res.status().as_u16(), res.text().await.unwrap_or_default());
                if let Some(k) = &self.key { why = why.replace(k.as_str(), "***"); }
                bail!("The model server answered with {s}. {}", head(&why, 300));
            }
            let (mut text, mut tokens, mut cut, mut rest, mut body) = (String::new(), Tokens::default(), false, Vec::new(), res.bytes_stream());
            let mut read = |row: &[u8]| {
                let Some(m) = std::str::from_utf8(row).ok().and_then(|x| x.trim().strip_prefix("data:")).and_then(|x| serde_json::from_str::<Value>(x.trim()).ok()) else { return };
                if let Some(t) = m["choices"][0]["delta"]["content"].as_str().filter(|t| !t.is_empty()) { text.push_str(t); call.piece(t); }
                cut |= m["choices"][0]["finish_reason"] == "length";
                if let Some(total) = m["usage"]["prompt_tokens"].as_u64() { tokens = Tokens { total, read: m["usage"]["prompt_tokens_details"]["cached_tokens"].as_u64().unwrap_or(0), write: 0 }; }
            };
            while let Some(chunk) = body.next().await {
                rest.extend_from_slice(&chunk?);
                while let Some(at) = rest.iter().position(|b| *b == b'\n') { let row: Vec<u8> = rest.drain(..=at).collect(); read(&row); }
            }
            read(&rest);
            // half a story answer can still be read, half a JSON can't
            if cut && (call.schema.is_some() || text.trim().is_empty()) { bail!("The answer was cut off at the length limit before it was finished. If the model server has a limit of its own, raise it: often it is called the context length. Or use another model."); }
            if call.schema.is_some() { text = object(&text); }
            if text.trim().is_empty() { bail!("The model server sent an empty answer."); }
            Ok(Reply { text, tokens })
        })
    }
}

/// A command of your own. It gets one call as JSON on standard input and writes the answer to standard output. Any language will do.
pub struct Script { pub line: String, pub efforts: Vec<String> }
impl Model for Script {
    fn efforts(&self) -> Vec<String> { self.efforts.clone() }
    fn call<'a>(&'a self, call: Call<'a>) -> BoxFuture<'a, Result<Reply>> {
        Box::pin(async move {
            let input = json!({ "v": 1, "role": call.role, "system": call.system, "prompt": call.prompt, "effort": call.effort(), "schema": call.schema }).to_string();
            let mut rows: Vec<String> = Vec::new();
            let (ok, why) = run(shell(&self.line), &input, call.timeout, |x| { call.piece(&if rows.is_empty() { x.to_string() } else { format!("\n{x}") }); rows.push(x.into()); }).await?;
            if !ok { bail!("The text command failed. {}", head(&why, 300)); }
            Ok(Reply { text: rows.join("\n"), tokens: 0.into() })
        })
    }
}
pub fn shell(line: &str) -> Command {
    #[cfg(windows)]
    let cmd = {
        let mut cmd = Command::new("cmd");
        cmd.raw_arg(format!("/s /c \"{line}\"")); // cmd has quoting rules of its own, so the line goes in as it is written
        cmd
    };
    #[cfg(not(windows))]
    let cmd = {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", line]);
        cmd
    };
    cmd
}
