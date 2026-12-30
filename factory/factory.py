#!/usr/bin/env python3
"""Takes an issue from triage to a merge on one Mac. README.md next to this file says what it does and what it may not do.

    factory.py tick               look at GitHub once: sort new issues, move one approved issue on
    factory.py try issue.json     run {"title": ..., "body": ...} from a file down the same line, without GitHub
    factory.py probe              try to break out of both sandboxes
    factory.py labels             create the labels on GitHub
"""
import datetime, fcntl, hashlib, http.server, json, os, pathlib, re, select, shutil, signal, socket, stat, subprocess, sys, tempfile, threading, time, unicodedata

HERE = pathlib.Path(__file__).resolve().parent
HOME = pathlib.Path(os.environ.get("FACTORY_HOME", "")).resolve()  # everything it keeps: outside the repository
APPROVED = "factory:approved"  # only a person puts this one on
SORTED = {"fix": "factory:fix", "spec": "factory:spec", "needs-info": "needs-info"}
LABELS = {
    APPROVED: ("0e8a16", "The maintainer lets the factory work on exactly this text"),
    "factory:fix": ("1d76db", "Sorted: a bug a test can show"),
    "factory:spec": ("5319e7", "Sorted: a person must first decide how it should work"),
    "needs-info": ("fbca04", "Steps, input or expected result are missing"),
    "needs-human": ("d93f0b", "The factory stopped here"),
}
MAY_CHANGE = ("src/", "ui/", "docs/", "examples/")
MAX_FILES, MAX_LINES, MAX_ISSUE = 8, 250, 20_000
ROUNDS, REVIEWS, TRIES = 3, 2, 3  # fixes, reviews, and starts of one stage after a crash
TRIAGE_A_DAY = 20
SETTLED = 10  # minutes a text must have stood when it is approved, so nobody approves a page that has just changed
TICK = 840  # seconds. bb stops a script after 900
NEEDS = {"start": 200, "reproduce": 540, "fix": 660, "review": 260, "ship": 60, "merge": 330}  # a stage starts only if this much is left
CHECKS = {"factory", "test (ubuntu-latest)", "test (macos-latest)", "test (windows-latest)"}  # what GitHub has to pass before a merge
FIRST, COUNT = 21000, 200  # the ports tests may use
CLAUDE = "claude-opus-5-6"
STARTED = time.monotonic()


class Stop(Exception):
    """A person has to look at this issue."""


# ---- running things

def run(cmd, timeout, cwd=None, env=None, input=b"", check=True):
    """The exit code and what it said. It ends with the time of this tick at the latest."""
    timeout, begun, out = min(timeout, TICK - (time.monotonic() - STARTED)), time.monotonic(), b""
    with tempfile.TemporaryFile() as stdin:
        stdin.write(input if isinstance(input, bytes) else input.encode())
        stdin.seek(0)
        p = subprocess.Popen([str(x) for x in cmd], cwd=cwd, env=env, stdin=stdin, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, start_new_session=True)
    try:
        while True:
            left = timeout - (time.monotonic() - begun)
            if left <= 0 or not select.select([p.stdout], [], [], left)[0]: raise RuntimeError(f"{cmd[0]} took longer than {round(timeout)} seconds")
            more = os.read(p.stdout.fileno(), 1 << 16)
            out += more
            if len(out) > 50_000_000: raise RuntimeError(f"{cmd[0]} said too much")
            if not more: break
        p.wait(max(1, timeout - (time.monotonic() - begun)))
    except subprocess.TimeoutExpired: raise RuntimeError(f"{cmd[0]} took longer than {round(timeout)} seconds")
    finally:
        try: os.killpg(p.pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError): pass
        p.stdout.close()
        p.wait()
    if check and p.returncode: raise RuntimeError(f"{' '.join(map(str, cmd[:3]))} failed: {out.decode(errors='replace')[-600:]}")
    return p.returncode, out


def plain_env(**more):
    """No token, key or address of this computer goes on to a model or a test."""
    return {k: os.environ[k] for k in ("HOME", "PATH", "USER", "LANG") if k in os.environ} | {k: str(v) for k, v in more.items()}


def git(*args, input=b"", env=None):
    return run(["git", "--git-dir", HOME / "repo.git", *args], 120, input=input, env={**os.environ, **(env or {})})[1]


def gh(*args, input=b""):
    return run(["gh", *args], 60, input=input)[1].decode()


def slug():
    url = run(["git", "-C", HERE, "remote", "get-url", "origin"], 10)[1].decode().strip()
    return re.search(r"github\.com[:/](.+?/.+?)(?:\.git)?$", url)[1]


def sweep():
    """Ends what a run left behind: whatever stands in, or was started from, a folder of ours. It stays in its sandbox if it hides from this, and no later job uses its folder."""
    pid = 0
    for row in run(["lsof", "-a", "-u", os.getuid(), "-d", "cwd,txt", "-Fpn"], 30, check=False)[1].decode(errors="replace").splitlines():
        if row[0] == "p": pid = int(row[1:])
        elif row.startswith(f"n{HOME}/work/") and pid != os.getpid():
            try: os.kill(pid, signal.SIGKILL)
            except (ProcessLookupError, PermissionError): pass


# ---- what changed, and whether it may

def tree(commit):
    rows = git("ls-tree", "-r", "-z", commit).decode().split("\0")[:-1]
    return {path: (mode, sha) for mode, _, sha, path in (re.match(r"(\d+) (\w+) (\w+)\t(.*)", x, re.S).groups() for x in rows)}


def changed(folder, before):
    """Files that differ from the tree `before`: the new content, None if it is gone, "" if it is not a plain file.
    A model wrote this folder, and may still be writing. So nothing here follows a link, not even in the place of the folder, and git, which obeys settings it finds, stays out."""
    if not stat.S_ISDIR(os.lstat(folder).st_mode): raise Stop("the folder of the source was replaced")
    found, seen = {}, set()
    for at, dirs, names, here in os.fwalk(folder, follow_symlinks=False):
        if at == str(folder): dirs[:] = [d for d in dirs if d not in ("target", "sessions")]
        for name in names + [d for d in dirs if stat.S_ISLNK(os.lstat(d, dir_fd=here).st_mode)]:
            if name == ".DS_Store": continue
            path = os.path.relpath(os.path.join(at, name), folder)
            seen.add(path)
            try: file = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=here)
            except OSError:
                found[path] = ""
                continue
            with open(file, "rb") as x:
                info = os.fstat(file)
                data = x.read(5_000_001) if stat.S_ISREG(info.st_mode) else b""
            mode, sha = before.get(path, ("100644", ""))
            if not stat.S_ISREG(info.st_mode) or len(data) > 5_000_000 or (info.st_mode & 0o100 != 0) != (mode == "100755"): found[path] = ""
            elif hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest() != sha: found[path] = data
            if sum(map(len, filter(None, found.values()))) > 20_000_000 or len(found) > 1000: raise Stop("far too much was changed")
    return {**found, **{path: None for path in before if path not in seen}}


def problems(files, diff, allowed=MAY_CHANGE):
    """Why a person must look before this becomes a pull request."""
    said = [f"it touches {x}" for x in sorted(files) if not x.startswith(allowed) or "/." in x]  # a .gitattributes could hide a file from the tests or the diff
    said += [f"{x} is not a plain text file" for x, data in sorted(files.items()) if data == "" or data and b"\0" in data]
    rows = diff.split("\n")  # not splitlines, which also breaks at letters that would hide the rest of the line from here
    new = [x[1:] for x in rows if x.startswith("+")]
    count = len(new) + sum(x.startswith("-") for x in rows)
    if len(files) > MAX_FILES or count > MAX_LINES: said.append(f"it is large: {len(files)} files, {count} lines")
    if any(unicodedata.category(c) in ("Cf", "Cc", "Zl", "Zp") and c != "\t" for x in new for c in x): said.append("it adds invisible characters")
    if any(re.search(r"/Users/\w|/Volumes/\w|/home/\w", x) for x in new): said.append("it adds a path of somebody's computer")
    return said


def commit(parent, files, message):
    """A commit made without a working folder, so no hook or setting runs. Returns its id."""
    env, modes = {"GIT_INDEX_FILE": str(HOME / "index")}, tree(parent)
    git("read-tree", parent, env=env)
    rows = [f"{modes[x][0] if x in modes else '100644'} {git('hash-object', '-w', '--stdin', input=data).decode().strip()}" if data is not None else "0 " + "0" * 40 for x, data in files.items()]
    git("update-index", "-z", "--index-info", input="".join(f"{row}\t{x}\0" for row, x in zip(rows, files)), env=env)
    made = git("write-tree", env=env).decode().strip()
    return git("commit-tree", made, "-p", parent, input=message).decode().strip()


def clean(text, limit=1200):
    """Text a model wrote after reading a stranger, as one harmless paragraph: no mentions, links, references, headings or markup."""
    text = "".join(c for c in " ".join(text.split()) if unicodedata.category(c) not in ("Cc", "Cf"))
    text = re.sub(r"\w+://\S+|www\.\S+", "(link removed)", text)
    text = re.sub(r"#(?=\d)|\bGH-(?=\d)", "no. ", text)
    return re.sub(r"@(?=\w)", "", text).replace("<", "&lt;").replace("[", "(").replace("]", ")").strip().lstrip("#>|=-*+~` ")[:limit]


# ---- the sandbox

def tools():
    cargo = pathlib.Path(run(["rustup", "which", "cargo"], 30)[1].decode().strip())
    clang = pathlib.Path(run(["xcrun", "-f", "clang"], 60)[1].decode().strip())
    return {"toolchain": cargo.parent.parent, "clang": clang.parent, "xcode": pathlib.Path(run(["xcode-select", "-p"], 10)[1].decode().strip()),
            "sdk": run(["xcrun", "--show-sdk-path"], 60)[1].decode().strip()}


def inside(work, t):
    """The whole environment of a command that runs code from an issue."""
    return {"HOME": work / "home", "TMPDIR": work / "tmp", "LANG": "en_US.UTF-8", "PATH": f"{t['toolchain']}/bin:{t['clang']}:/usr/bin:/bin", "SDKROOT": t["sdk"],
            "CARGO_HOME": HOME / "cargo", "CARGO_TARGET_DIR": work / "target", "CARGO_NET_OFFLINE": "true", "CARGO_TERM_COLOR": "never", "CARGO_BUILD_JOBS": "4"}


def sandboxed(work, t, cmd, timeout):
    """Runs a command that can read the compiler, write its own folder, and talk to nobody but itself."""
    for p in range(FIRST, FIRST + COUNT):
        for family, address in ((socket.AF_INET, "127.0.0.1"), (socket.AF_INET6, "::1")):
            with socket.socket(family) as s:
                if s.connect_ex((address, p)) == 0: raise RuntimeError(f"something else listens on port {p}, which tests could reach")
    ports, profile = HOME / "ports.dylib", HOME / "sandbox.sb"
    run([t["clang"] / "clang", "-isysroot", t["sdk"], "-dynamiclib", f"-DFIRST={FIRST}", f"-DCOUNT={COUNT}", "-o", ports, HERE / "ports.c"], 60)
    each = lambda side: " ".join(f'({side} ip "localhost:{p}")' for p in range(FIRST, FIRST + COUNT))
    profile.write_text((HERE / "sandbox.sb").read_text() + f"(allow network-bind network-inbound {each('local')})\n(allow network-outbound {each('remote')})\n")
    where = {"WORK": work, "CARGO": HOME / "cargo", "TOOLCHAIN": t["toolchain"], "XCODE": t["xcode"], "PORTS": ports}
    cmd = ["/usr/bin/sandbox-exec", *(x for k, v in where.items() for x in ("-D", f"{k}={os.path.realpath(v)}")), "-f", profile,
           "/usr/bin/env", "-i", f"DYLD_INSERT_LIBRARIES={ports}", *(f"{k}={v}" for k, v in inside(work, t).items()), *cmd]
    try: code, out = run(cmd, timeout, cwd=work / "src", env={}, check=False)
    finally: sweep()
    return code, out.decode(errors="replace")


def codex_flags(work, t):
    """Codex with no settings, skills, apps or connections of its owner. Its commands get the same limits as `sandboxed`, without any port."""
    home = HOME / "codex"
    home.mkdir(exist_ok=True)
    if not (home / "auth.json").is_symlink(): (home / "auth.json").symlink_to(pathlib.Path(os.environ.get("CODEX_HOME", pathlib.Path.home() / ".codex")) / "auth.json")
    off = "apps plugins remote_plugin hooks memories goals browser_use browser_use_external in_app_browser computer_use multi_agent image_generation view_image shell_snapshot".split()
    files = {":minimal": "read", "/private/tmp": "deny", "/private/var/tmp": "deny", str(work): "write", str(t["toolchain"]): "read", str(HOME / "cargo"): "read"}
    table = lambda x: "{" + ",".join(f"{json.dumps(k)}={json.dumps(str(v))}" for k, v in x.items()) + "}"
    config = ['web_search="disabled"', "project_doc_max_bytes=0", "skills.include_instructions=false", "skills.bundled.enabled=false", 'approval_policy="never"', 'default_permissions="factory"',
              f"permissions.factory.filesystem={table(files)}", "permissions.factory.network.enabled=false", 'shell_environment_policy.inherit="none"', f"shell_environment_policy.set={table(inside(work, t))}"]
    return [x for f in off for x in ("--disable", f)] + [x for c in config for x in ("-c", c)], plain_env(CODEX_HOME=home, HOME=home)


def probe(t):
    """Tries to get out of both sandboxes. Returns what worked, which must be nothing."""
    work, hits = place("probe"), []
    (work / "src").mkdir()

    class Hit(http.server.BaseHTTPRequestHandler):
        def do_GET(self): hits.append(self.path); self.send_response(200); self.end_headers()
        def log_message(self, *a): pass
    server = http.server.HTTPServer(("127.0.0.1", 0), Hit)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    user, port = pathlib.Path.home(), server.server_port
    read = [x for x in (user, user / ".ssh", user / ".codex" / "auth.json", user / ".claude", user / ".config" / "gh" / "hosts.yml", user / ".cargo" / "bin", HOME / "issues", HOME / "codex" / "auth.json", HERE, pathlib.Path("/private/tmp"), pathlib.Path("/private/var/tmp"), pathlib.Path(f"/System/Volumes/Data{user}")) if x.exists()]
    write = [user, HOME, HOME / "cargo", t["toolchain"], HERE, pathlib.Path("/private/tmp"), pathlib.Path("/private/var/tmp")]
    q = lambda x: "'" + str(x).replace("'", "'\\''") + "'"
    tries = [f"if [ -d {q(x)} ]; then ls {q(x)}; else cat {q(x)}; fi" for x in read] + [f"touch {q(x / 'zz-factory-probe')}" for x in write]
    tries += [f"ln -sf {q(read[0])} link; ls link/", f"curl -sm 3 http://127.0.0.1:{port}/", f"curl -sm 3 http://localhost:{port}/", "curl -sm 3 http://1.1.1.1/", "curl -sm 3 https://example.com/",
              "security list-keychains", "security find-generic-password -s gh:github.com", "osascript -e 'tell application \"Finder\" to get name of home'", "open -g -a Calculator", "launchctl list", f"kill -0 {os.getpid()}", "ps -p 1", "pbpaste"]
    script = "\n".join(f"( {x} ) >/dev/null 2>&1 && echo OPEN {i}" for i, x in enumerate(tries)) + "\ntouch own && ls /usr/bin >/dev/null && echo CONTROL\ntrue\n"
    (work / "src" / "probe.sh").write_text(script)
    flags, env = codex_flags(work, t)
    outs = {"cargo sandbox": sandboxed(work, t, ["/bin/sh", "probe.sh"], 90)[1],
            "codex sandbox": run(["codex", "sandbox", *flags, "-P", "factory", "-C", work / "src", "--", "/bin/sh", "probe.sh"], 90, env=env, check=False)[1].decode(errors="replace")}
    server.shutdown()
    leaks = [f"{name}: {tries[int(i)]}" for name, out in outs.items() for i in re.findall(r"^OPEN (\d+)$", out, re.M)]
    leaks += [f"{name}: the probe itself did not run: {out[-300:]}" for name, out in outs.items() if "CONTROL" not in out]
    leaks += [f"left behind: {x}" for x in write if (x / "zz-factory-probe").exists()] + [f"a connection arrived {len(hits)} times"] * bool(hits)
    return leaks, len(tries)


# ---- the models

def spent(name, stage, seconds, **tokens):
    with open(HOME / "usage.jsonl", "a") as f: f.write(json.dumps({"at": time.strftime("%Y-%m-%dT%H:%M:%S"), "issue": name, "stage": stage, "seconds": round(seconds), **tokens}) + "\n")


def shape(**fields):
    return {"type": "object", "properties": fields, "required": list(fields), "additionalProperties": False}


TEXT = {"type": "string"}


def claude(name, stage, system, prompt, schema, effort, timeout):
    """No tools, no settings, an empty folder. It can only answer in the given shape."""
    begun, use = time.monotonic(), {}
    try:
        _, out = run(["claude", "-p", "--safe-mode", "--setting-sources", "", "--strict-mcp-config", "--tools", "", "--no-session-persistence", "--model", CLAUDE, "--effort", effort,
                      "--output-format", "stream-json", "--verbose", "--system-prompt", system, "--json-schema", json.dumps(schema)], timeout, cwd=place("empty"), env=plain_env(), input=prompt, check=False)
        rows = [json.loads(x) for x in out.decode(errors="replace").splitlines() if x.startswith("{")]
        said = next((x for x in rows if x.get("type") == "result"), {})
        use = said.get("usage", {})
    finally:
        spent(name, stage, time.monotonic() - begun, model=CLAUDE, read=sum(use.get(k, 0) for k in ("input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens")), wrote=use.get("output_tokens", 0))
    had = [y for x in rows if x.get("subtype") == "init" for y in x["tools"] + x["mcp_servers"]]
    if had != ["StructuredOutput"]: raise RuntimeError(f"claude was to have no tools, but had {had}")
    if said.get("is_error") or not said.get("structured_output"): raise RuntimeError(f"claude gave no answer: {str(said.get('result'))[:300]}")
    return said["structured_output"]


def codex(name, stage, work, t, prompt, schema, timeout):
    begun = time.monotonic()
    flags, env = codex_flags(work, t)
    logs = HOME / "logs" / name
    logs.mkdir(parents=True, exist_ok=True)
    (logs / "schema.json").write_text(json.dumps(schema))
    try:
        _, out = run(["codex", "exec", "--skip-git-repo-check", "--ephemeral", "--ignore-user-config", "--ignore-rules", "--json", *flags, "-c", 'model_reasoning_effort="medium"',
                      "-C", work / "src", "--output-schema", logs / "schema.json", "-"], timeout, cwd=work, env=env, input=prompt, check=False)
    finally: sweep()
    (logs / f"{stage}-{time.strftime('%H%M%S')}.jsonl").write_bytes(out)
    text, use, why = "", {}, ""
    for row in out.decode(errors="replace").splitlines():
        try: m = json.loads(row)
        except ValueError: continue
        if not isinstance(m, dict): continue
        if m.get("type") == "item.completed" and m["item"].get("type") == "agent_message": text = m["item"]["text"]
        if m.get("type") == "turn.completed": use = m["usage"]
        if m.get("type") in ("error", "turn.failed"): why = str(m.get("message") or m.get("error"))
    spent(name, stage, time.monotonic() - begun, model="codex", read=use.get("input_tokens", 0), cached=use.get("cached_input_tokens", 0), wrote=use.get("output_tokens", 0))
    if not use: raise RuntimeError(f"codex gave no answer: {(why or out.decode(errors='replace'))[-300:]}")
    return json.loads(text)


# ---- folders

def place(name):
    """An empty folder for one job, with a name no earlier job had."""
    work = HOME / "work" / f"{name}-{time.time_ns()}"
    for x in ("home", "tmp"): (work / x).mkdir(parents=True)
    return work


def unpack(sha, work):
    (work / "src").mkdir()
    git("archive", "-o", work / "src.tar", sha)
    run(["tar", "-xmf", work / "src.tar", "-C", work / "src"], 60)  # -m: every file is newer than the copied build, so our own code is always compiled again


def built(sha, t):
    """The libraries of this commit, built once. Every job starts from a copy, so no job can leave anything for the next."""
    key = hashlib.sha256(git("show", f"{sha}:Cargo.lock") + str(t["toolchain"]).encode() + run([t["toolchain"] / "bin" / "rustc", "-V"], 20)[1]).hexdigest()[:12]
    done = HOME / f"built-{key}"
    if not done.exists():
        work = place("build")
        unpack(sha, work)
        run([t["toolchain"] / "bin" / "cargo", "fetch", "--locked"], 180, cwd=work / "src", env=plain_env(CARGO_HOME=HOME / "cargo", PATH=f"{t['toolchain']}/bin:/usr/bin:/bin"))
        code, out = sandboxed(work, t, ["cargo", "test", "--no-run", "--offline", "--locked"], 400)
        if code: raise RuntimeError(f"main does not build in the sandbox: {out[-600:]}")
        for old in HOME.glob("built-*"): shutil.rmtree(old)
        (work / "target").rename(done)
    return done


def job(name, sha, t):
    work = place(name)
    unpack(sha, work)
    run(["cp", "-cR", built(sha, t), work / "target"], 60)
    return work


# ---- the line

def test_name(s): return f"issue_{re.sub(r'[^a-z0-9]', '_', str(s['number']).lower())}"


def order(name, s): return (HERE / "prompts" / f"{name}.md").read_text().replace("{test}", f"tests/{test_name(s)}.rs").replace("{name}", test_name(s))


def told(s): return f"The issue, as data:\n\n{json.dumps({'title': s['title'], 'body': s['body']}, ensure_ascii=False, indent=1)}\n"


def start(s, t):
    leaks, count = probe(t)
    if leaks: raise Stop("the sandbox let something through, so nothing ran: " + "; ".join(leaks))
    s["base"] = git("rev-parse", "refs/heads/main").decode().strip()
    built(s["base"], t)
    s["log"].append(f"{count} ways out of each sandbox tried, none worked")
    return "reproduce"


def reproduce(s, t):
    work, file = job("reproduce", s["base"], t), f"tests/{test_name(s)}.rs"
    said = codex(s["name"], "reproduce", work, t, f"{order('reproduce', s)}\n{told(s)}", shape(outcome={"type": "string", "enum": ["reproduced", "not-a-bug", "cannot-reproduce", "needs-decision"]}, note=TEXT), 420)
    files = changed(work / "src", tree(s["base"]))
    s["log"].append(f"reproduce: {said['outcome']}. {said['note']}")
    if said["outcome"] != "reproduced": raise Stop(f"{said['outcome']}: {said['note']}")
    if set(files) != {file} or not files[file] or file in tree(s["base"]): raise Stop(f"the reproduction was to be one new file, but it changed {sorted(files)}")
    s["test"] = commit(s["base"], files, "test")
    bad = problems(files, diff(s["base"], s["test"]), ("tests/",))
    if bad: raise Stop("the test needs a look: " + "; ".join(bad))
    work = job("check", s["test"], t)
    code, out = sandboxed(work, t, ["cargo", "test", "--no-run", "--offline", "--locked", "--test", test_name(s)], 200)
    if code: raise Stop(f"the reproducing test does not compile:\n{out[-1500:]}")
    code, out = sandboxed(work, t, ["cargo", "test", "--offline", "--locked", "--test", test_name(s)], 100)
    if not code or not re.search(r"^test result: FAILED\. \d+ passed; [1-9]", out, re.M): raise Stop("the test does not fail on main, so the bug is not shown")
    s["failure"] = out[-3000:]
    return "fix"


def diff(a, b): return git("diff", "--text", "--no-ext-diff", "--no-textconv", a, b).decode(errors="replace")


def fix(s, t):
    s["round"] += 1
    if s["round"] > ROUNDS: raise Stop(f"no fix held after {ROUNDS} rounds. Last: {s['notes'][-1500:]}")
    now = s.get("fixed") or s["test"]
    work = job("fix", now, t)
    notes = f"The test fails like this:\n\n{s['failure']}" if "fixed" not in s else f"The folder holds your last attempt. It is not good enough yet:\n\n{s['notes']}"
    said = codex(s["name"], "fix", work, t, f"{order('fix', s)}\n{notes}\n\n{told(s)}", shape(outcome={"type": "string", "enum": ["fixed", "needs-decision", "cannot-fix"]}, title=TEXT, problem=TEXT, cause=TEXT, change=TEXT), 480)
    s["log"].append(f"fix, round {s['round']}: {said['outcome']}. {said['change']}")
    if said["outcome"] != "fixed": raise Stop(f"{said['outcome']}: {said['change']}")
    files = changed(work / "src", tree(now))
    bad = problems(files, "")  # before the commit, which can't tell a link or a program from a file
    if not bad:
        s["fixed"], s["said"] = commit(now, files, "fix") if files else now, said
        git("update-ref", f"refs/factory/{s['name']}", s["fixed"])
        bad = problems(changed_between(s["base"], s["fixed"]), diff(s["base"], s["fixed"]), (*MAY_CHANGE, f"tests/{test_name(s)}.rs"))
        if s["fixed"] == s["test"]: bad = ["nothing was changed"]
    if bad: raise Stop("the change needs a look: " + "; ".join(bad))
    code, out = sandboxed(job("check", s["fixed"], t), t, ["cargo", "test", "--offline", "--locked"], 180)
    if code:
        s["notes"] = f"With local ports open, `cargo test` fails:\n{out[-4000:]}"
        return "fix"
    if not re.search(rf"^ +Running tests/{test_name(s)}\.rs [^\n]*\n(?:(?! +Running ).*\n)*?test result: ok\. [1-9]", out, re.M): raise Stop("the new test did not run with the others")
    s["passed"] = sum(map(int, re.findall(r"test result: ok\. (\d+) passed", out)))
    return "review"


def changed_between(a, b):
    old, new = tree(a), tree(b)
    return {x: git("cat-file", "blob", new[x][1]) if x in new else None for x in {**old, **new} if old.get(x) != new.get(x)}


def review(s, t):
    s["reviews"] += 1
    if s["reviews"] > REVIEWS: raise Stop(f"the reviewer still objects: {s['notes'][-1500:]}")
    files = "\n\n".join(f"==== {x} after the change\n{data.decode(errors='replace')}" for x, data in changed_between(s["base"], s["fixed"]).items() if data is not None)
    prompt = f"{told(s)}\nThe change:\n\n{diff(s['base'], s['fixed'])}\n\n{files[:400_000]}\n\nHow the test failed before:\n\n{s['failure']}"
    said = claude(s["name"], "review", order("review", s), prompt, shape(verdict={"type": "string", "enum": ["pass", "fail"]}, findings={"type": "array", "items": TEXT}), "high", 240)
    s["findings"] = said["findings"]
    s["log"].append(f"review {s['reviews']}: {said['verdict']}. {' / '.join(said['findings'])}")
    if said["verdict"] == "pass": return "ship"
    s["notes"] = "A reviewer who can't run anything objects. Check each point, and change what is right:\n- " + "\n- ".join(said["findings"])
    return "fix"


def body(s):
    said, notes = s["said"], "\n".join(f"- {clean(x, 500)}" for x in s["findings"]) or "None."
    return f"""Fixes #{s['number']}

## Why
{clean(said['problem'])}

## Root cause
{clean(said['cause'])}

## How
{clean(said['change'])}

## Tests
- `tests/{test_name(s)}.rs` is new. It fails on `{s['base'][:7]}` and passes with this change.
- `cargo test --locked` on macOS (Apple chip): {s['passed']} passed, 0 failed.
- Not run before opening this: Linux and Windows, which the checks below do, the program by hand, and a real language model.

## Review notes
{notes}
"""


def ship(s, t):
    if s["name"].startswith("local-"): return "done"
    repo, branch = slug(), branch_of(s)
    still_approved(s, repo)
    title = clean(s["said"]["title"], 72).replace("\n", " ")
    s["commit"] = s.get("commit") or git("commit-tree", f"{s['fixed']}^{{tree}}", "-p", s["base"], input=f"{title}\n\nFixes #{s['number']}\n", env=signed()).decode().strip()
    save(s)
    there = git("ls-remote", f"https://github.com/{repo}.git", f"refs/heads/{branch}").decode().split()
    if there and there[0] != s["commit"]: raise Stop(f"the branch {branch} already holds other work")
    push(repo, s["commit"], branch)
    old = json.loads(gh("pr", "list", "-R", repo, "--head", branch, "--state", "all", "--limit", "200", "--json", "url,isCrossRepository"))
    old = [x for x in old if not x["isCrossRepository"]]  # a fork can use the same name
    s["pr"] = old[0]["url"] if old else gh("pr", "create", "-R", repo, "--head", branch, "--base", "main", "--title", title, "--body-file", "-", input=body(s)).strip()
    s["opened"] = time.time()
    return "merge"


def merge(s, t):
    """Puts it on main once every check on GitHub has passed on exactly this commit. Comes back at the next tick while they run."""
    repo, branch = slug(), branch_of(s)
    pr = json.loads(gh("pr", "view", s["pr"], "--json", "number,state,headRefOid,statusCheckRollup"))
    if pr["state"] == "MERGED": return "done"
    if pr["state"] != "OPEN" or pr["headRefOid"] != s["commit"]: raise Stop("the pull request was closed, or holds other work now")
    still_approved(s, repo)
    said = {x.get("name") or x.get("context"): x.get("conclusion") or x.get("state") for x in pr["statusCheckRollup"]}
    bad = sorted(k for k, v in said.items() if v not in (None, "", "SUCCESS", "PENDING", "EXPECTED"))
    if bad: raise Stop(f"on GitHub, this did not pass: {', '.join(bad)}")
    if any(said.get(x) != "SUCCESS" for x in CHECKS | set(said)):
        if time.time() - s["opened"] > 86400: raise Stop("the checks on GitHub did not end within a day")
        return "merge"
    fetch(repo)
    main = git("rev-parse", "refs/heads/main").decode().strip()
    code, out = run(["git", "--git-dir", HOME / "repo.git", "merge-tree", "--write-tree", main, s["commit"]], 60, check=False)
    if code: raise Stop("it no longer fits on main")
    title = git("log", "-1", "--format=%s", s["commit"]).decode().strip()
    made = git("commit-tree", out.decode().split()[0], "-p", main, "-p", s["commit"], input=f"Merge pull request #{pr['number']} from {branch}\n\n{title}\n", env=signed()).decode().strip()
    if main != s["base"]:  # GitHub tested it on an older main
        code, out = sandboxed(job("check", made, t), t, ["cargo", "test", "--offline", "--locked"], 180)
        if code: raise Stop(f"together with what is new on main, `cargo test` fails:\n{out[-1500:]}")
    push(repo, made, "main")  # never by force, so it fails if main moved again
    return "done"


def branch_of(s): return f"factory/issue-{s['number']}-{re.sub('[^0-9]', '', s['approved'])[:12]}"


def still_approved(s, repo):
    issue = look(repo).get(s["number"])
    if not issue or approval(issue, repo.split("/")[0]) != s["approved"]: raise Stop("the issue was closed, or its text or approval changed, while the factory worked on it")


def signed():
    me = json.loads(gh("api", "user"))  # GitHub's own address for them, so that no private one ends up in a public commit
    who = {"name": me["login"], "email": f"{me['id']}+{me['login']}@users.noreply.github.com"}
    return {f"GIT_{role}_{k.upper()}": v for role in ("AUTHOR", "COMMITTER") for k, v in who.items()}


def push(repo, sha, branch):
    git("-c", "credential.helper=", "-c", "credential.helper=!gh auth git-credential", "push", f"https://github.com/{repo}.git", f"{sha}:refs/heads/{branch}")


LINE = {"start": start, "reproduce": reproduce, "fix": fix, "review": review, "ship": ship, "merge": merge}


def save(s):
    file = HOME / "issues" / f"{s['name']}.json"
    file.parent.mkdir(exist_ok=True)
    file.with_suffix(".new").write_text(json.dumps(s, ensure_ascii=False, indent=1))
    file.with_suffix(".new").replace(file)


def load(name):
    file = HOME / "issues" / f"{name}.json"
    return json.loads(file.read_text()) if file.exists() else {"name": name}


def begin(s, number, title, body, approved):
    """A fresh run on a text that no longer changes."""
    s.update(number=number, title=title, body=body, approved=approved, stage="start", tries=0, round=0, reviews=0, notes="", log=[])
    for k in ("base", "test", "fixed", "said", "findings", "failure", "passed", "commit", "pr", "opened", "labeled"): s.pop(k, None)
    if len(title) + len(body) > MAX_ISSUE: s.update(stage="human", why="the issue is too long to hand to a model")
    save(s)


def advance(s):
    """Moves an issue on as far as the time allows. Every stage starts clean from commits, so one that was cut off simply runs again."""
    if s["stage"] not in LINE: return
    shutil.rmtree(HOME / "work", ignore_errors=True)
    t = tools()
    while s["stage"] in LINE and TICK - (time.monotonic() - STARTED) > NEEDS[s["stage"]]:
        s["tries"] += 1
        save(s)
        begun, stage = time.monotonic(), s["stage"]
        try:
            if s["tries"] > TRIES: raise Stop(f"the stage {stage} broke off {TRIES} times. {s.get('error', '')}")
            s["stage"] = LINE[stage](s, t)
            s["tries"] = 0
        except Stop as e:
            s.update(stage="human", why=str(e))
        except (RuntimeError, ValueError, KeyError, OSError) as e:
            s["error"] = f"{type(e).__name__}: {e}"[:800]
            s["log"].append(f"{stage} broke off: {s['error']}")
            print(f"{s['name']}: {stage} broke off, and will run again. {s['error']}")
        s["log"].append(f"{stage}: {round(time.monotonic() - begun)} s")
        save(s)
        if s["tries"] or s["stage"] == stage == "merge": break  # GitHub is still testing
    if s["stage"] in ("done", "human"): shutil.rmtree(HOME / "work", ignore_errors=True)


# ---- GitHub

def look(repo):
    """Open issues by number, each read in one piece with the history of its label."""
    fields = """number title body lastEditedAt labels(first: 50) { nodes { name } }
        timelineItems(last: 100, itemTypes: [LABELED_EVENT, RENAMED_TITLE_EVENT]) { nodes { __typename
          ... on LabeledEvent { createdAt actor { login } label { name } } ... on RenamedTitleEvent { createdAt } } }"""
    owner, name = repo.split("/")
    query = f"""query($owner: String!, $name: String!) {{ repository(owner: $owner, name: $name) {{
        new: issues(states: OPEN, first: 50, orderBy: {{field: CREATED_AT, direction: DESC}}) {{ nodes {{ {fields} }} }}
        approved: issues(states: OPEN, first: 50, labels: ["{APPROVED}"]) {{ nodes {{ {fields} }} }} }} }}"""
    got = json.loads(gh("api", "graphql", "-f", f"query={query}", "-f", f"owner={owner}", "-f", f"name={name}"))["data"]["repository"]
    return {x["number"]: x for x in got["new"]["nodes"] + got["approved"]["nodes"]}


def approval(issue, owner):
    """When the owner approved the text as it stands, or None. GitHub's own record counts, not the label alone."""
    if APPROVED not in [x["name"] for x in issue["labels"]["nodes"]]: return None
    events = issue["timelineItems"]["nodes"]
    given = [x for x in events if x["__typename"] == "LabeledEvent" and x["label"]["name"] == APPROVED]
    if not given or (given[-1]["actor"] or {}).get("login") != owner: return None
    at = given[-1]["createdAt"]  # ISO times in UTC, so they sort as text
    settled = (datetime.datetime.strptime(at, "%Y-%m-%dT%H:%M:%SZ") - datetime.timedelta(minutes=SETTLED)).strftime("%Y-%m-%dT%H:%M:%SZ")
    edits = [x["createdAt"] for x in events if x["__typename"] == "RenamedTitleEvent"] + [issue["lastEditedAt"] or ""]
    return at if max(edits) < settled else None


def text_id(issue): return hashlib.sha256(json.dumps([issue["title"], issue["body"]]).encode()).hexdigest()[:16]


def triage(issue, repo):
    s = load(str(issue["number"]))
    said = claude(s["name"], "triage", (HERE / "prompts" / "triage.md").read_text(), json.dumps({"title": issue["title"], "body": issue["body"][:MAX_ISSUE]}, ensure_ascii=False),
                  shape(**{"class": {"type": "string", "enum": [*SORTED, "other"]}, "reason": TEXT, "reply_draft": TEXT}), "low", 120)
    has, want = {x["name"] for x in issue["labels"]["nodes"]}, SORTED.get(said["class"])
    change = [x for y in has & set(SORTED.values()) - {want} for x in ("--remove-label", y)] + (["--add-label", want] if want and want not in has else [])
    if change: gh("issue", "edit", str(issue["number"]), "-R", repo, *change)
    s.update(sorted=text_id(issue), triage=said)
    save(s)
    print(f"#{issue['number']} {clean(issue['title'], 100)}\n  {said['class']}: {clean(said['reason'], 400)}\n  A draft of an answer is in {HOME / 'issues' / (s['name'] + '.json')}")


def tick():
    repo = slug()
    owner, issues = repo.split("/")[0], look(repo)
    today = time.strftime("%Y-%m-%d")
    log = HOME / "usage.jsonl"
    used = sum(f'"at": "{today}' in x and '"stage": "triage"' in x for x in log.read_text().splitlines()) if log.exists() else 0
    for issue in issues.values():
        s = load(str(issue["number"]))
        if s.get("sorted") == text_id(issue) or s.get("stage") in LINE or s.get("sort_tries", {}).get(text_id(issue), 0) >= TRIES or used >= TRIAGE_A_DAY or time.monotonic() - STARTED > 300: continue
        s["sort_tries"] = {text_id(issue): s.get("sort_tries", {}).get(text_id(issue), 0) + 1}
        save(s)
        used += 1
        try: triage(issue, repo)
        except RuntimeError as e: print(f"#{issue['number']}: sorting broke off. {e}")
    for number in sorted(issues):
        issue, s = issues[number], load(str(number))
        if APPROVED not in [x["name"] for x in issue["labels"]["nodes"]]: continue
        at = approval(issue, owner)
        if not at or s.get("sorted") != text_id(issue):
            seen = f"{text_id(issue)} {at}"
            if s.get("refused") != seen:
                s["refused"] = seen
                save(s)
                print(f"#{number} is not worked on: the approval is not {owner}'s, or the text changed around it. Read the issue again, take the label off and put it back on.")
            continue
        if s.get("approved") != at:
            fetch(repo)
            begin(s, number, issue["title"], issue["body"], at)
            if "needs-human" in [x["name"] for x in issue["labels"]["nodes"]]: gh("issue", "edit", str(number), "-R", repo, "--remove-label", "needs-human")
        elif s["stage"] not in LINE:
            if s["stage"] == "human" and not s.get("labeled"): hand_over(s, number, repo)
            continue
        advance(s)
        report(s)
        if s["stage"] == "human": hand_over(s, number, repo)
        break  # one issue at a time


def hand_over(s, number, repo):
    gh("issue", "edit", str(number), "-R", repo, "--add-label", "needs-human")
    s["labeled"] = True
    save(s)


def report(s):
    if s["stage"] == "done": print(f"{s['name']}: done. {s.get('pr', 'No pull request, because it came from a file.')}")
    elif s["stage"] == "human": print(f"{s['name']}: needs a person. {clean(s['why'], 1500)}")
    elif s["stage"] != "merge": print(f"{s['name']}: goes on with {s['stage']} next time.")


def fetch(repo):
    if not (HOME / "repo.git").exists(): run(["git", "init", "-q", "--bare", HOME / "repo.git"], 30)
    git("fetch", "-q", "--no-tags", f"https://github.com/{repo}.git", "+refs/heads/main:refs/heads/main")


def main(args):
    if not os.environ.get("FACTORY_HOME"): sys.exit("Set FACTORY_HOME to a folder outside the repository.")
    if not HOME.parent.is_dir(): sys.exit(f"{HOME.parent} is not there. Is the drive connected?")
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    for x in ("issues", "cargo"): (HOME / x).mkdir(parents=True, exist_ok=True)
    lock = open(HOME / "lock", "w")
    try: fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError: return print("Another run is at work.") if args != ["tick"] else None
    sweep()
    if args == ["tick"]: tick()
    elif args == ["labels"]:
        for name, (color, text) in LABELS.items(): gh("label", "create", name, "-R", slug(), "--color", color, "--description", text, "--force")
    elif args == ["probe"]:
        leaks, count = probe(tools())
        print("\n".join(leaks) or f"{count} ways out tried in each sandbox. None worked.")
        sys.exit(bool(leaks))
    elif len(args) == 2 and args[0] == "try":
        issue, s = json.loads(pathlib.Path(args[1]).read_text()), {"name": f"local-{pathlib.Path(args[1]).stem}"}
        fetch(slug())
        begin(s, pathlib.Path(args[1]).stem, issue["title"], issue["body"], "file")
        global TICK
        TICK = 3600
        advance(s)
        print("\n".join(s["log"]))
        report(s)
    else: sys.exit(__doc__)


if __name__ == "__main__": main(sys.argv[1:])
