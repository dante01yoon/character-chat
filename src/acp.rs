//! Agent products that are installed and signed in, as plain text models, over the Agent Client Protocol (https://agentclientprotocol.com).
//! A product is one row of AGENTS. docs/ADAPTERS.md says what a row must prove before it goes in.
use std::{process::Stdio, time::Duration};

use anyhow::{Context, Result, bail};
use futures::future::BoxFuture;
use serde_json::{Value, json};
use tokio::{io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines}, process::{Child, ChildStdin, ChildStdout, Command}, sync::watch};

use crate::{config::Pays, connect::{DRAW, SERVICES}, lang::Lang, model::{Call, Model, Program, Reply, Tokens, Trouble, head, levels, object}};

/// How to start a product so that the model behind it has no tools. `{dir}` is a new folder for each call, and it is gone afterwards.
#[derive(Debug)]
pub struct Agent {
    pub id: &'static str,
    pub program: Program,
    args: &'static [&'static str],
    env: &'static [(&'static str, &'static str)],
    /// The file in `{dir}` that takes the instructions, and what it begins with. Without one they go in front of the message.
    system: Option<(&'static str, &'static str)>,
    /// The first version that was seen to keep the tools away. An older one is refused, because it may ignore what it doesn't know.
    since: [u32; 3],
    /// The longest message in bytes. What is longer gets cut without a word.
    most: usize,
    /// How many letters of past conversation fit.
    pub budget: usize,
    /// What a line on standard error has in front of the reason when the product goes on trying in silence.
    fails: Option<&'static str>,
    pub pays: Pays,
}
pub const AGENTS: &[Agent] = &[
    Agent {
        id: "antigravity", program: Program { command: "agy", name: "Antigravity CLI", page: "https://antigravity.google/docs/cli", login: "agy login" },
        args: &["acp", "--agent", "storyajar", "--sandbox", "--gemini-dir", "{dir}/home"], env: &[],
        system: Some((".agents/agents/storyajar.md", "---\nname: storyajar\ndescription: Writes text only.\ntools: []\nexcludeDefaultComponents: true\n---\n")),
        since: [1, 6, 4], most: 190_000, budget: 55_000, fails: None, pays: Pays::Plan,
    },
    Agent {
        id: "copilot", program: Program { command: "copilot", name: "GitHub Copilot CLI", page: "https://docs.github.com/en/copilot/how-tos/copilot-cli/set-up-copilot-cli/install-copilot-cli", login: "copilot login" },
        args: &["--acp", "--stdio", "--available-tools=", "--disable-builtin-mcps", "--no-custom-instructions"], env: &[],
        system: None, since: [1, 0, 129], most: usize::MAX, budget: usize::MAX, fails: None, pays: Pays::Plan,
    },
    Agent {
        id: "kimi", program: Program { command: "kimi", name: "Kimi Code", page: "https://moonshotai.github.io/kimi-code/en/guides/getting-started", login: "kimi login" },
        args: &["acp"], env: &[], // --agent-file is ignored in front of acp, so the file takes the place of the main agent
        system: Some((".kimi-code/agents/agent.md", "---\nname: agent\ndescription: Writes text only.\noverride: true\ntools: []\nsubagents: []\n---\n")),
        since: [2, 9, 1], most: usize::MAX, budget: usize::MAX, fails: None, pays: Pays::Plan,
    },
    Agent {
        id: "opencode", program: Program { command: "opencode", name: "OpenCode", page: "https://opencode.ai/docs/", login: "opencode auth login" },
        args: &["acp", "--pure", "--print-logs", "--log-level", "ERROR"],
        // the title agent would send every message a second time, to a model nobody chose
        env: &[("OPENCODE_CONFIG_CONTENT", r#"{"default_agent":"storyajar","share":"disabled","autoupdate":false,"snapshot":false,"permission":{"*":"deny"},"agent":{"storyajar":{"mode":"primary","prompt":"{file:./system.md}","permission":{"*":"deny"}},"title":{"disable":true}}}"#),
            ("XDG_CONFIG_HOME", "{dir}/home"), ("OPENCODE_DB", ":memory:"), ("OPENCODE_DISABLE_PROJECT_CONFIG", "1"), ("OPENCODE_DISABLE_CLAUDE_CODE", "1"), ("OPENCODE_DISABLE_EXTERNAL_SKILLS", "1")],
        system: Some(("system.md", "")), since: [1, 19, 6], most: usize::MAX, budget: usize::MAX, fails: Some("error.error="), pays: Pays::Unknown,
    },
];

/// One product with the model chosen in it, or with its own choice.
pub struct Acp { pub agent: &'static Agent, pub model: Option<String>, pub efforts: Vec<String> }
/// `antigravity` or `antigravity:gemini-4-neon`.
pub fn named(x: &str) -> Option<Acp> {
    let (id, model) = x.split_once(':').map_or((x, None), |(a, b)| (a, Some(b.to_string())));
    AGENTS.iter().find(|a| a.id == id).map(|agent| Acp { agent, model, efforts: levels() })
}

enum Failed { Trouble(Trouble), Other(anyhow::Error) }
impl<E: Into<anyhow::Error>> From<E> for Failed { fn from(e: E) -> Self { Failed::Other(e.into()) } }

/// What a product lets one choose, by the category the protocol gives it: "model" or "thought_level".
fn choices<'a>(options: &'a Value, category: &str) -> Option<(&'a str, Vec<&'a Value>)> {
    let o = options.as_array()?.iter().find(|o| o["category"] == category)?;
    Some((o["id"].as_str()?, o["options"].as_array()?.iter().flat_map(|x| x["options"].as_array().map_or(vec![x], |xs| xs.iter().collect())).collect())) // they may come in groups
}

/// A running product with one session.
struct Talk { agent: &'static Agent, to: Option<ChildStdin>, from: Lines<BufReader<ChildStdout>>, why: watch::Receiver<String>, at: i64, session: String, options: Value, child: Option<Child>, dir: Option<tempfile::TempDir> }
impl Talk {
    /// Starts it and opens a session. That asks no model anything.
    async fn open(agent: &'static Agent, system: &str) -> Result<Talk, Failed> {
        let dir = tempfile::Builder::new().prefix("storyajar-").tempdir()?;
        let here = dir.path().to_str().context("the temporary folder has a name that isn't text")?.to_string();
        if let Some((file, front)) = agent.system {
            let file = dir.path().join(file);
            std::fs::create_dir_all(file.parent().context("folder")?)?;
            std::fs::write(file, format!("{front}{system}"))?;
        }
        let mut cmd = Command::new(agent.program.command);
        for k in SERVICES.iter().map(|s| s.key).chain(DRAW.map(|x| x.2)).chain(["MODEL_KEY", "IMAGE_KEY"]) { cmd.env_remove(k); } // it is here for its own sign-in, and a key lying around must not be billed
        cmd.args(agent.args.iter().map(|x| x.replace("{dir}", &here))).envs(agent.env.iter().map(|(k, v)| (k, v.replace("{dir}", &here)))).current_dir(&dir);
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true).spawn().map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { Failed::Trouble(Trouble::Missing(&agent.program)) } else { e.into() })?;
        let (to, from, err) = (child.stdin.take().context("stdin")?, child.stdout.take().context("stdout")?, child.stderr.take().context("stderr")?);
        let (tell, why) = watch::channel(String::new());
        tokio::spawn(async move {
            let mut rows = BufReader::new(err).lines();
            while let Ok(Some(x)) = rows.next_line().await { if let Some((_, why)) = agent.fails.and_then(|f| x.split_once(f)) { let _ = tell.send(head(why.trim_matches('"'), 300)); } }
        });
        let mut t = Talk { agent, to: Some(to), from: BufReader::new(from).lines(), why, at: 0, session: String::new(), options: Value::Null, child: Some(child), dir: Some(dir) };
        let hello = t.ask("initialize", json!({ "protocolVersion": 1, "clientCapabilities": {}, "clientInfo": { "name": "storyajar", "version": env!("CARGO_PKG_VERSION") } }), &mut |_| {}).await?;
        let version: Vec<u32> = hello["agentInfo"]["version"].as_str().unwrap_or("").split(['.', '-', '+']).map_while(|x| x.parse().ok()).collect();
        if version[..] < agent.since[..] { return Err(Failed::Trouble(Trouble::Old(&agent.program, agent.since.map(|n| n.to_string()).join(".")))); }
        let made = t.ask("session/new", json!({ "cwd": here, "mcpServers": [] }), &mut |_| {}).await?;
        t.session = made["sessionId"].as_str().context("it opened no session")?.into();
        t.options = made["configOptions"].clone();
        Ok(t)
    }
    /// Sends one request and reads up to its answer. It was started without tools, so a sign of one means that something got around that, and ends the call.
    async fn ask(&mut self, method: &str, params: Value, text: &mut (dyn FnMut(&str) + Send)) -> Result<Value, Failed> {
        self.at += 1;
        let to = self.to.as_mut().context("it is closed")?;
        to.write_all(format!("{}\n", json!({ "jsonrpc": "2.0", "id": self.at, "method": method, "params": params })).as_bytes()).await?;
        to.flush().await?;
        loop {
            let row = tokio::select! {
                row = self.from.next_line() => row?.context("it stopped without an answer")?,
                Ok(()) = self.why.changed() => return Err(anyhow::anyhow!("{}", *self.why.borrow()).into()),
            };
            let Ok(m) = serde_json::from_str::<Value>(&row) else { continue };
            if m["method"].is_null() {
                if m["id"] != self.at { continue; }
                if m["error"]["code"] == -32000 { return Err(Failed::Trouble(Trouble::SignedOut(&self.agent.program))); }
                if m["error"].is_object() { return Err(anyhow::anyhow!("{} {}", m["error"]["message"].as_str().unwrap_or(""), if m["error"]["data"].is_null() { String::new() } else { head(&m["error"]["data"].to_string(), 300) }).into()); }
                return Ok(m["result"].clone());
            }
            let u = &m["params"]["update"];
            match u["sessionUpdate"].as_str() {
                Some("agent_message_chunk") => if let Some(x) = u["content"]["text"].as_str() { text(x); },
                Some("tool_call" | "tool_call_update") => return self.stop("tried to use a tool", &u["title"]),
                _ if !m["id"].is_null() => return self.stop("asked for something it must not have", &m["method"]),
                _ => {}
            }
        }
    }
    /// False if it doesn't offer that.
    async fn choose(&mut self, category: &str, value: &str) -> Result<bool, Failed> {
        let Some((id, _)) = choices(&self.options, category).filter(|(_, xs)| xs.iter().any(|x| x["value"] == value)) else { return Ok(false) };
        let ask = json!({ "sessionId": self.session, "configId": id, "value": value });
        let mut now = self.ask("session/set_config_option", ask, &mut |_| {}).await?;
        if now["configOptions"].is_array() { self.options = now["configOptions"].take(); } // another model can have other efforts
        Ok(true)
    }
    fn stop(&mut self, what: &str, name: &Value) -> Result<Value, Failed> {
        if let Some(c) = &mut self.child { let _ = c.start_kill(); }
        Err(anyhow::anyhow!("It {what} ({}), so it was stopped.", head(name.as_str().unwrap_or("?"), 60)).into())
    }
}
/// However it ends, the product gets a moment to do so by itself, and its folder goes after it, when nothing writes there any more.
impl Drop for Talk {
    fn drop(&mut self) {
        self.to = None;
        let (Some(mut child), Some(dir), Ok(rt)) = (self.child.take(), self.dir.take(), tokio::runtime::Handle::try_current()) else { return };
        rt.spawn(async move { let _ = tokio::time::timeout(Duration::from_secs(1), child.wait()).await; let _ = child.kill().await; drop(dir); });
    }
}

/// What a product offers: its models as (id, name) with its own choice first, and the efforts. Calls no model.
pub async fn look(agent: &'static Agent) -> Result<(Vec<(String, String)>, Vec<String>), Trouble> {
    match tokio::time::timeout(Duration::from_secs(20), Talk::open(agent, "")).await {
        Err(_) | Ok(Err(Failed::Other(_))) => Err(Trouble::Odd(&agent.program)),
        Ok(Err(Failed::Trouble(t))) => Err(t),
        Ok(Ok(t)) => {
            let all = |category| choices(&t.options, category).map_or(vec![], |x| x.1).into_iter().filter_map(|x| Some((x["value"].as_str()?.to_string(), x["name"].as_str().or(x["value"].as_str())?.to_string()))).collect::<Vec<_>>();
            let (mut models, efforts) = (all("model"), all("thought_level").into_iter().map(|x| x.0).filter(|x| x != "default").collect());
            let own = t.options.as_array().into_iter().flatten().find(|o| o["category"] == "model").map(|o| o["currentValue"].clone()).unwrap_or_default();
            models.sort_by_key(|x| own != x.0.as_str());
            Ok((models, efforts))
        }
    }
}

impl Model for Acp {
    fn efforts(&self) -> Vec<String> { self.efforts.clone() }
    fn trouble(&self) -> BoxFuture<'_, Option<Trouble>> { Box::pin(async { look(self.agent).await.err() }) }
    fn call<'a>(&'a self, call: Call<'a>) -> BoxFuture<'a, Result<Reply>> {
        Box::pin(async move {
            let (a, name) = (self.agent, self.agent.program.name);
            let system = call.instructions();
            let prompt = if call.prompt.trim_start().starts_with('/') { format!("> {}", call.prompt) } else { call.prompt.clone() }; // or it would be a command of the product
            let prompt = if a.system.is_none() { format!("{system}\n\n{prompt}") } else { prompt };
            if prompt.len() > a.most { bail!("The story is longer than {name} can read at once. Set BUDGET to a smaller number, or use another model."); }
            let mut said = String::new();
            let work = async {
                let mut t = Talk::open(a, &system).await?;
                async {
                    if let Some(m) = &self.model && !t.choose("model", m).await? { return Err(anyhow::anyhow!("It doesn't offer {m} now. Choose another model.").into()); }
                    t.choose("thought_level", call.effort()).await?;
                    let ask = json!({ "sessionId": t.session, "prompt": [{ "type": "text", "text": prompt }] });
                    t.ask("session/prompt", ask, &mut |x| { said.push_str(x); call.piece(x); }).await
                }.await
            };
            let done = match tokio::time::timeout(call.timeout, work).await.context("the model didn't answer in time")? {
                Ok(x) => x,
                Err(Failed::Trouble(t)) => bail!("{}", t.say(Lang::of(&call.prompt))),
                Err(Failed::Other(e)) => bail!("{name} couldn't answer. {e}"),
            };
            if done["stopReason"] != "end_turn" && (call.schema.is_some() || said.trim().is_empty()) { bail!("{name} stopped before the answer was finished ({}).", done["stopReason"].as_str().unwrap_or("?")); }
            let text = if call.schema.is_some() { object(&said) } else { said };
            if text.trim().is_empty() { bail!("{name} sent an empty answer."); }
            let count = |k: &str| done["usage"][k].as_u64().unwrap_or(0);
            Ok(Reply { text, tokens: Tokens { total: count("inputTokens"), read: count("cachedReadTokens"), write: 0 } })
        })
    }
}
