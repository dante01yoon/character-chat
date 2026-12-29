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
    for k in ["ROOT", "UI", "CONFIG", "MODEL", "MODEL_URL", "MODEL_KEY", "IMAGE", "IMAGE_COMMAND", "IMAGE_URL", "IMAGE_KEY", "COMFY_URL", "COMFY_API_KEY", "GEMINI_API_KEY", "FAL_KEY", "REPLICATE_API_TOKEN", "STABILITY_API_KEY", "LC_ALL", "LC_MESSAGES"] { cmd.env_remove(k); }
    let mut child = cmd.current_dir(away).env("PATH", path).env("PORT", "0").env("LANG", "en_US.UTF-8").env("COMFY_URL", "http://127.0.0.1:1").envs(more.iter().copied()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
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
