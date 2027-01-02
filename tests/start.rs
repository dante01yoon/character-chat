//! The program as a new player meets it: unpacked in a folder, started from another one, perhaps without a model.
use std::{io::{BufRead, BufReader, Read}, path::{Path, PathBuf}, process::{Child, Command, Stdio}};

use serde_json::{Value, json};

/// On Linux a file still open for writing can't be started, and a program started at that moment by another test holds it open.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
struct Started { at: String, child: Child, _dir: tempfile::TempDir }
impl Drop for Started { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }
/// `path` is all the program finds when it looks for claude. A ComfyUI that runs on this computer stays out of it.
fn start(path: &Path, more: &[(&str, &str)]) -> Started {
    let dir = tempfile::tempdir().unwrap();
    let (home, away) = (dir.path().join("storyajar"), dir.path().join("away"));
    for d in ["worlds/letters", "ui"] { std::fs::create_dir_all(home.join(d)).unwrap(); }
    std::fs::create_dir(&away).unwrap();
    for f in ["worlds/letters/world.json", "ui/index.html"] { std::fs::copy(f, home.join(f)).unwrap(); }
    let built = PathBuf::from(env!("CARGO_BIN_EXE_storyajar"));
    let program = home.join(built.file_name().unwrap());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    std::fs::copy(&built, &program).unwrap();
    let mut cmd = Command::new(program);
    for k in ["ROOT", "UI", "CONFIG", "MODEL", "MODEL_URL", "MODEL_KEY", "IMAGE", "IMAGE_COMMAND", "IMAGE_URL", "IMAGE_KEY", "COMFY_URL", "COMFY_API_KEY", "FAL_KEY", "REPLICATE_API_TOKEN", "STABILITY_API_KEY", "LC_ALL", "LC_MESSAGES", "BUDGET", "ANTHROPIC_API_KEY"] { cmd.env_remove(k); }
    for s in storyajar::connect::SERVICES { cmd.env_remove(s.key); }
    let mut child = cmd.current_dir(&away).env("HOME", &away).env("USERPROFILE", &away).env("PATH", path).env("PORT", "0").env("LANG", "en_US.UTF-8").env("COMFY_URL", "http://127.0.0.1:1").envs(more.iter().copied()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut at = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut at).unwrap();
    Started { at: at.trim().into(), child, _dir: dir }
}
async fn get(s: &Started, path: &str) -> Value { reqwest::get(format!("{}{path}", s.at)).await.unwrap().json().await.unwrap() }
/// What the terminal has said by the time the program is stopped.
fn said(mut s: Started) -> String {
    let mut out = String::new();
    s.child.kill().unwrap();
    s.child.stderr.take().unwrap().read_to_string(&mut out).unwrap();
    out
}

#[tokio::test]
async fn without_a_model_it_says_so_at_once_in_the_players_language_and_still_shows_the_stories() {
    let nothing = tempfile::tempdir().unwrap();
    let s = start(nothing.path(), &[("LANG", "ko_KR.UTF-8")]);
    for (lang, part) in [("en", "isn't on this computer"), ("ko", "새 터미널을 열어"), ("zh", "打开新的终端"), ("ja", "新しいターミナル")] {
        let x = get(&s, &format!("/api/ready?lang={lang}")).await;
        let problem = x["problem"].as_str().unwrap();
        assert!(problem.contains(part) && problem.contains("Claude Code") && problem.contains("claude auth login"), "{problem}");
    }
    assert_eq!(get(&s, "/api/worlds").await[0]["id"], "letters");
    let other = reqwest::Client::new().get(format!("{}/api/ready", s.at)).header("sec-fetch-site", "cross-site").send().await.unwrap();
    assert_eq!(other.status(), 403); // each question starts a program
    let out = said(s);
    assert!(out.contains("새 터미널을 열어") && out.contains("https://storyajar.com/ko/docs/models/"), "{out}");
}
#[tokio::test]
async fn a_model_server_is_asked_whether_it_is_there_and_takes_the_key() {
    let nothing = tempfile::tempdir().unwrap();
    let closed = { let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); l.local_addr().unwrap() };
    let (closed, with_key) = (format!("http://{closed}/v1"), format!("http://me:secret@{closed}/v1?key=secret"));
    let s = start(nothing.path(), &[("MODEL_URL", &with_key), ("MODEL", "x")]);
    let problem = get(&s, "/api/ready").await["problem"].as_str().unwrap().to_string();
    assert!(problem.contains(&format!("Nothing answers at {closed}")) && !problem.contains("secret"), "{problem}");
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", l.local_addr().unwrap());
    let app = axum::Router::new().route("/v1/models", axum::routing::get(|h: axum::http::HeaderMap| async move { if h.get("authorization").is_some_and(|x| x == "Bearer right") { axum::http::StatusCode::OK } else { axum::http::StatusCode::UNAUTHORIZED } }));
    tokio::spawn(async move { axum::serve(l, app).await });
    for (key, bad) in [("right", false), ("wrong", true)] {
        let s = start(nothing.path(), &[("MODEL_URL", &url), ("MODEL", "x"), ("MODEL_KEY", key)]);
        assert_eq!(get(&s, "/api/ready").await["problem"].as_str().is_some_and(|x| x.contains("refuses the key")), bad, "{key}");
    }
}
/// The stand-in for claude is a shell script.
#[cfg(unix)]
#[tokio::test]
async fn claude_is_asked_only_whether_it_is_signed_in_and_a_long_world_does_not_go_on_the_command_line() {
    use std::os::unix::fs::PermissionsExt;
    let bin = tempfile::tempdir().unwrap();
    let (file, log) = (bin.path().join("claude"), bin.path().join("log"));
    let claude = |status: &str| {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::write(&file, format!("#!/bin/sh\necho \"$*\" >> '{}'\nif [ \"$1 $2\" = 'auth status' ]; then {status}; fi\nexit 1\n", log.display())).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    claude("echo '{'; echo '  \"loggedIn\": false'; echo '}'; exit 1");
    let s = start(bin.path(), &[]);
    let x = get(&s, "/api/ready").await;
    assert!(x["problem"].as_str().unwrap().contains("you aren't signed in"), "{x}");
    claude("echo '{ \"loggedIn\": true }'; exit 0");
    assert_eq!(get(&s, "/api/ready").await["problem"], Value::Null);
    claude("echo 'a version that says something else'; exit 1"); // no alarm about what can't be told
    assert_eq!(get(&s, "/api/ready").await["problem"], Value::Null);
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(calls.lines().all(|x| x == "auth status"), "{calls}");

    let http = reqwest::Client::new();
    let made: Value = http.post(format!("{}/api/sessions", s.at)).json(&json!({ "world": "letters" })).send().await.unwrap().json().await.unwrap();
    http.post(format!("{}/api/sessions/{}/say", s.at, made["id"].as_str().unwrap())).json(&json!({ "text": "Hello" })).send().await.unwrap().text().await.unwrap();
    let calls = std::fs::read_to_string(&log).unwrap();
    let asked = calls.lines().find(|x| x.starts_with("-p")).unwrap();
    assert!(asked.contains("--system-prompt-file") && !asked.contains("Moonsun"), "{asked}");
}
/// Codex and the Higgsfield CLI as shell scripts that note how they were called.
#[cfg(unix)]
#[tokio::test]
async fn an_installed_program_draws_with_the_portrait_and_gets_the_words_on_standard_input() {
    use std::os::unix::fs::PermissionsExt;
    let bin = tempfile::tempdir().unwrap();
    let log = bin.path().join("log");
    let program = |name: &str, body: &str| {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let file = bin.path().join(name);
        std::fs::write(&file, format!("#!/bin/sh\nif [ \"$2\" = status ]; then exit 0; fi\necho \"$0 $*\" >> '{0}'\nwhile read -r x; do echo \"in: $x\" >> '{0}'; done\n{body}\n", log.display())).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    program("codex", r#"while [ "$1" != -C ]; do shift; done; printf '\211PNG123' > "$2/out.png""#);
    program("higgsfield", r#"echo '[{"result_url": "http://127.0.0.1:1/x.png"}]'; echo 'Done: http://127.0.0.1:1/x.png'"#);
    let s = start(bin.path(), &[("IMAGE", "codex"), ("MODEL_URL", "http://127.0.0.1:1"), ("MODEL", "x")]);
    let all = get(&s, "/api/images?lang=ko").await;
    let of = |k: &str| all.as_array().unwrap().iter().map(|x| x[k].clone()).collect::<Vec<_>>();
    assert_eq!((of("id"), of("pays")), (vec![json!("default"), json!("higgsfield")], vec![json!("plan"), json!("credit")])); // the connected Codex isn't listed twice
    let http = reqwest::Client::new();
    let draw = async |body: Value| http.post(format!("{}/api/worlds/letters/art", s.at)).json(&body).send().await.unwrap().text().await.unwrap();
    let said = draw(json!({ "max": 1 })).await;
    assert!(said.contains(r#""ready":1"#), "{said}");
    let said = draw(json!({ "max": 1, "with": "higgsfield" })).await;
    assert!(said.contains("Higgsfield sent no image"), "{said}"); // only https is fetched
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(calls.contains("generate create z_image --aspect_ratio 1:1 --wait") && calls.contains("in: One portrait"), "{calls}");
    assert!(calls.lines().filter(|x| !x.starts_with("in: ")).all(|x| !x.contains("portrait")), "{calls}");
}

/// Nothing is sent to these services: a list of them asks nobody, and the keys are made up.
#[tokio::test]
async fn a_key_in_the_environment_puts_its_service_on_the_list_and_a_name_connects_it() {
    let nothing = tempfile::tempdir().unwrap();
    let list = async |more: &[(&str, &str)]| { let s = start(nothing.path(), more); (get(&s, "/api/images").await, said(s)) };
    let (all, out) = list(&[("GEMINI_API_KEY", "sk-hidden"), ("FAL_KEY", "sk-hidden")]).await;
    assert_eq!(all.as_array().unwrap().iter().map(|x| (x["id"].as_str().unwrap(), x["name"].as_str().unwrap(), x["pays"].as_str().unwrap())).collect::<Vec<_>>(), [("fal", "fal", "money"), ("gemini", "Google Gemini", "money")]);
    assert!(!all.to_string().contains("hidden") && !out.contains("hidden"));
    let (all, _) = list(&[("GEMINI_API_KEY", "sk-hidden"), ("IMAGE", "gemini:another-model")]).await;
    assert_eq!((&all[0]["id"], &all[0]["note"], &all[1]["id"]), (&json!("default"), &json!("generativelanguage.googleapis.com, another-model"), &json!("gemini")));
}

#[test]
fn claude_gets_the_whole_prompt_in_pieces_with_one_mark_at_the_end_of_the_record() {
    let mut call = storyajar::model::Call::new(storyajar::model::Role::Act, "", "one\n둘\nnow");
    let mark = serde_json::json!({ "type": "ephemeral" });
    let blocks = |call: &storyajar::model::Call, mark: &serde_json::Value| storyajar::model::marked(call, mark)["message"]["content"].as_array().unwrap().clone();
    assert_eq!(blocks(&call, &mark), [serde_json::json!({ "type": "text", "text": "one\n둘\nnow" })]);
    call.seams = vec![4, 8];
    let got = blocks(&call, &mark);
    assert_eq!(got.iter().map(|x| x["text"].as_str().unwrap()).collect::<String>(), call.prompt);
    assert_eq!(got.iter().map(|x| x["cache_control"].is_object()).collect::<Vec<_>>(), [false, true, false]);
    assert!(blocks(&call, &serde_json::Value::Null).iter().all(|x| x["cache_control"].is_null()));
}

/// A product that speaks the Agent Client Protocol, as a shell script. It writes down what it reads, and `prompt` is what it does when it is asked to write.
#[cfg(unix)]
fn product(bin: &Path, name: &str, version: &str, new: &str, prompt: &str) {
    use std::os::unix::fs::PermissionsExt;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (file, log) = (bin.join(name), bin.join(format!("{name}.log")));
    std::fs::write(&file, format!(r#"#!/bin/sh
echo "args $* key=$GEMINI_API_KEY in=$PWD" >> '{log}'
[ -f .agents/agents/storyajar.md ] && /bin/cat .agents/agents/storyajar.md >> '{log}'
[ -f system.md ] && /bin/cat system.md >> '{log}'
answer() {{ echo "{{\"jsonrpc\":\"2.0\",\"id\":$id,$1}}"; }}
say() {{ echo "{{\"jsonrpc\":\"2.0\",\"method\":\"session/update\",\"params\":{{\"sessionId\":\"s\",\"update\":$1}}}}"; }}
while IFS= read -r x; do
  echo "in $x" >> '{log}'
  id=${{x#*\"id\":}}; id=${{id%%,*}}
  case "$x" in
    *'"method":"initialize"'*) echo 'a line that is not JSON'; answer '"result":{{"agentInfo":{{"version":"{version}"}}}}';;
    *'"method":"session/new"'*) answer '{new}';;
    *'"method":"session/set_config_option"'*) answer '"result":{{}}';;
    *'"method":"session/prompt"'*) {prompt};;
  esac
done
"#, log = log.display())).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
}
#[cfg(unix)]
const OFFER: &str = r#""result":{"sessionId":"s","configOptions":[{"id":"m","category":"model","currentValue":"neon","options":[{"value":"carbon","name":"Carbon"},{"value":"neon","name":"Neon"}]},{"id":"t","category":"thought_level","currentValue":"high","options":[{"value":"low","name":"Low"},{"value":"medium","name":"Medium"},{"value":"high","name":"High"}]}]}"#;
#[cfg(unix)]
async fn played(s: &Started, body: Value) -> String {
    let http = reqwest::Client::new();
    let made: Value = http.post(format!("{}/api/sessions", s.at)).json(&json!({ "world": "letters" })).send().await.unwrap().json().await.unwrap();
    http.post(format!("{}/api/sessions/{}/say", s.at, made["id"].as_str().unwrap())).json(&body).send().await.unwrap().text().await.unwrap()
}

#[cfg(unix)]
#[tokio::test]
async fn the_page_of_connections_says_what_is_ready_what_is_missing_and_how_to_fix_it() {
    let bin = tempfile::tempdir().unwrap();
    product(bin.path(), "agy", "1.99.0", OFFER, "");
    product(bin.path(), "copilot", "1.0.200", r#""error":{"code":-32000,"message":"Authentication required"}"#, "");
    product(bin.path(), "kimi", "2.0.0", OFFER, "");
    product(bin.path(), "opencode", "1.99.0", r#""error":{"code":-32603,"message":"no"}"#, "");
    let s = start(bin.path(), &[]);
    let all = get(&s, "/api/connections?lang=ko").await;
    let of = |id: &str| all.as_array().unwrap().iter().find(|c| c["id"] == id).unwrap().clone();
    for (id, state, part) in [("claude", "missing", "claude auth login"), ("copilot", "signed_out", "copilot login"), ("kimi", "old", "2.9.1"), ("opencode", "odd", "opencode auth login"), ("openrouter", "no_key", "storyajar connect openrouter")] {
        let c = of(id);
        assert!(c["state"] == state && c["problem"].as_str().unwrap().contains(part) && c["models"] == json!([]), "{c}");
    }
    let c = of("antigravity");
    assert_eq!((&c["state"], &c["problem"], &c["pays"]), (&json!("ready"), &Value::Null, &json!("plan")));
    assert_eq!(c["models"], json!([{ "id": "Antigravity CLI:neon", "name": "Neon", "group": "Antigravity CLI", "efforts": ["low", "medium", "high"], "more": false }, { "id": "Antigravity CLI:carbon", "name": "Carbon", "group": "Antigravity CLI", "efforts": ["low", "medium", "high"], "more": false }]));
    assert!(get(&s, "/api/models").await.as_array().unwrap().iter().any(|m| m["id"] == "Antigravity CLI:carbon"));
    let calls = std::fs::read_to_string(bin.path().join("agy.log")).unwrap();
    assert!(!calls.contains("session/prompt"), "{calls}");
    let other = reqwest::Client::new().get(format!("{}/api/connections", s.at)).header("sec-fetch-site", "cross-site").send().await.unwrap();
    assert_eq!(other.status(), 403); // it starts programs and sends keys
}
#[cfg(unix)]
#[tokio::test]
async fn a_product_gets_the_story_without_tools_and_nothing_of_it_is_left_behind() {
    let bin = tempfile::tempdir().unwrap();
    // the judge wants JSON and gets it wrapped in words. A story that asks for text gets it in two pieces
    product(bin.path(), "agy", "1.99.0", OFFER, r#"say '{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Rain "}}'; say '{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"again."}}'; answer '"result":{"stopReason":"end_turn","usage":{"inputTokens":7}}'"#);
    let s = start(bin.path(), &[("GEMINI_API_KEY", "found"), ("MODEL", "antigravity:carbon")]);
    let _ = played(&s, json!({ "text": "/usage" })).await;
    let calls = std::fs::read_to_string(bin.path().join("agy.log")).unwrap();
    let args: Vec<&str> = calls.lines().filter(|x| x.starts_with("args ")).collect();
    assert!(args.iter().all(|x| x.starts_with("args acp --agent storyajar --sandbox --gemini-dir ") && x.contains(" key= ")), "{args:?}"); // a key lying around isn't used
    assert!(calls.contains("tools: []\nexcludeDefaultComponents: true\n---\n") && calls.contains("JSON Schema"), "{calls}");
    assert!(calls.contains(r#""clientCapabilities":{}"#) && calls.contains(r#""mcpServers":[]"#) && calls.contains(r#""configId":"m","value":"carbon""#) && calls.contains(r#""configId":"t","value":"low""#), "{calls}");
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    for x in args { let dir = x.split(" in=").nth(1).unwrap(); assert!(!Path::new(dir).exists(), "{dir}"); }
}
#[cfg(unix)]
#[tokio::test]
async fn a_product_that_reaches_for_a_tool_is_stopped_and_nothing_is_saved() {
    for (what, prompt) in [("use a tool", r#"say '{"sessionUpdate":"tool_call","title":"touch x"}'; echo went on >> "$0.on"; answer '"result":{"stopReason":"end_turn"}'"#), ("must not have", r#"echo '{"jsonrpc":"2.0","id":0,"method":"session/request_permission","params":{}}'; read -r x && echo allowed >> "$0.on""#)] {
        let bin = tempfile::tempdir().unwrap();
        product(bin.path(), "opencode", "1.99.0", OFFER, prompt);
        let s = start(bin.path(), &[("MODEL", "opencode")]);
        let said = played(&s, json!({ "text": "Hello" })).await;
        assert!(said.contains(r#""type":"error""#) && said.contains(what), "{said}");
        assert_eq!(get(&s, "/api/sessions").await[0]["turns"], 0);
        assert!(!std::fs::read_to_string(bin.path().join("opencode.on")).unwrap_or_default().contains("allowed"));
    }
}
#[cfg(unix)]
#[tokio::test]
async fn a_product_that_goes_on_trying_in_silence_says_why_at_once() {
    let bin = tempfile::tempdir().unwrap();
    product(bin.path(), "opencode", "1.99.0", OFFER, r#"echo 'level=ERROR error.error="Free usage limit reached."' >&2; read -r x"#);
    let s = start(bin.path(), &[("MODEL", "opencode")]);
    let said = tokio::time::timeout(std::time::Duration::from_secs(20), played(&s, json!({ "text": "Hello" }))).await.unwrap();
    assert!(said.contains("OpenCode couldn't answer. Free usage limit reached."), "{said}");
}

#[test]
fn a_key_is_saved_for_its_owner_only_and_never_shown_or_put_beside_the_stories() {
    use std::io::Write;
    let home = tempfile::tempdir().unwrap();
    let run = |args: &[&str], typed: &str| {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut c = Command::new(env!("CARGO_BIN_EXE_storyajar")).args(args).current_dir(home.path()).env("HOME", home.path()).env("USERPROFILE", home.path()).env_remove("COMFY_API_KEY").env_remove("MY_KEY").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        c.stdin.take().unwrap().write_all(typed.as_bytes()).unwrap();
        let out = c.wait_with_output().unwrap();
        (out.status.success(), String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap())
    };
    let file = home.path().join(".storyajar/keys");
    for (name, key) in [("comfy", "first-secret"), ("MY_KEY", "second-secret"), ("comfy", "third-secret")] {
        let (ok, said) = run(&["connect", name], &format!("{key}\n"));
        assert!(ok && !said.contains("secret"), "{said}");
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "MY_KEY=second-secret\nCOMFY_API_KEY=third-secret\n");
    #[cfg(unix)]
    assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&file).unwrap().permissions()) & 0o777, 0o600);
    let (_, said) = run(&["connect"], "");
    assert!(said.lines().any(|x| x.contains("Comfy, for pictures") && x.ends_with("saved")) && !said.contains("secret"), "{said}");
    let (ok, said) = run(&["connect", "sk-secret"], "");
    assert!(!ok && !said.contains("sk-secret"), "{said}"); // a key where the name goes is not saved as a name
    assert!(run(&["connect", "comfy"], "\n").0 && !std::fs::read_to_string(&file).unwrap().contains("COMFY"));
}
/// A key kept by `storyajar connect` opens Comfy Cloud and a server from chat.toml, as one in the environment does.
#[test]
fn an_empty_variable_is_no_key() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join("worlds")).unwrap();
    std::fs::write(home.path().join("chat.toml"), "[text]\nurl = \"http://127.0.0.1:1/v1\"\nkey_env = \"MY_KEY\"\n").unwrap();
    let doctor = || { let o = Command::new(env!("CARGO_BIN_EXE_storyajar")).arg("doctor").env("ROOT", home.path()).env_remove("CONFIG").env("HOME", home.path()).env("USERPROFILE", home.path()).env("MY_KEY", "").output().unwrap(); String::from_utf8_lossy(&o.stderr).into_owned() + &String::from_utf8_lossy(&o.stdout) };
    assert!(doctor().contains("MY_KEY is not set"));
    std::fs::create_dir(home.path().join(".storyajar")).unwrap();
    std::fs::write(home.path().join(".storyajar/keys"), "MY_KEY=saved\n").unwrap();
    assert!(!doctor().contains("MY_KEY is not set"));
}
#[tokio::test]
async fn a_saved_key_works_for_pictures_and_for_a_server_in_the_settings() {
    let dir = tempfile::tempdir().unwrap();
    let (keys, config) = (dir.path().join(".storyajar/keys"), dir.path().join("chat.toml"));
    std::fs::create_dir(keys.parent().unwrap()).unwrap();
    std::fs::write(&keys, "COMFY_API_KEY=third-secret\nMY_KEY=second-secret\n").unwrap();
    std::fs::write(&config, "[models.\"Mine\"]\nurl = \"http://127.0.0.1:1/v1\"\nkey_env = \"MY_KEY\"\n").unwrap();
    let s = start(dir.path(), &[("HOME", dir.path().to_str().unwrap()), ("USERPROFILE", dir.path().to_str().unwrap()), ("CONFIG", config.to_str().unwrap())]);
    assert!(get(&s, "/api/models").await.as_array().unwrap().iter().any(|m| m["id"] == "My models:Mine"));
    let images = reqwest::get(format!("{}/api/images", s.at)).await.unwrap().text().await.unwrap();
    assert!(images.contains("comfy-cloud") && !images.contains("secret"), "{images}");
}
#[test]
fn asking_a_command_for_help_only_shows_the_help() {
    let d = tempfile::tempdir().unwrap();
    for c in ["serve", "connect", "import", "export", "doctor"] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_storyajar")); // it stays where it was built, so nothing is open for writing
        let mut child = cmd.args([c, "--help"]).current_dir(d.path()).env("ROOT", d.path()).env("HOME", d.path()).env("PORT", "0").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let mut first = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut first).unwrap();
        let _ = child.kill();
        child.wait().unwrap();
        assert!(first.starts_with("Usage: storyajar"), "{c}: {first}");
    }
}
