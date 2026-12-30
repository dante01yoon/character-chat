"""The rules that keep a stranger's issue from reaching further than it may. Calls no model and no network: python3 -m unittest discover factory"""
import json, os, pathlib, subprocess, sys, tempfile, unittest
from unittest import mock

TEMP = tempfile.TemporaryDirectory()
os.environ["FACTORY_HOME"] = TEMP.name
sys.path.insert(0, str(pathlib.Path(__file__).parent))
import factory as f


def issue(*events, labels=(f.APPROVED,), edited=None):
    kinds = {"label": lambda at, who, name=f.APPROVED: {"__typename": "LabeledEvent", "createdAt": at, "actor": who and {"login": who}, "label": {"name": name}}, "rename": lambda at: {"__typename": "RenamedTitleEvent", "createdAt": at}}
    return {"number": 7, "title": "T", "body": "B", "lastEditedAt": edited, "labels": {"nodes": [{"name": x} for x in labels]}, "timelineItems": {"nodes": [kinds[k](*rest) for k, *rest in events]}}


class Approval(unittest.TestCase):
    def test_only_the_owners_label_on_the_text_as_it_stands_counts(self):
        given = ("label", "2026-01-02T00:00:00Z", "owner")
        for want, x in [
            ("2026-01-02T00:00:00Z", issue(given)),
            ("2026-01-02T00:00:00Z", issue(("rename", "2026-01-01T00:00:00Z"), given, edited="2026-01-01T00:00:00Z")),
            ("2026-01-03T00:00:00Z", issue(given, ("label", "2026-01-03T00:00:00Z", "owner"), edited="2026-01-02T12:00:00Z")),
            (None, issue(given, labels=())),
            (None, issue()),
            (None, issue(("label", "2026-01-02T00:00:00Z", "owner", "bug"))),
            (None, issue(("label", "2026-01-02T00:00:00Z", "somebody"))),
            (None, issue(("label", "2026-01-02T00:00:00Z", None))),
            (None, issue(given, ("label", "2026-01-03T00:00:00Z", "somebody"))),
            (None, issue(given, edited="2026-01-02T00:00:00Z")),
            (None, issue(given, edited="2026-01-01T23:55:00Z")),
            (None, issue(given, edited="2026-01-05T00:00:00Z")),
            (None, issue(given, ("rename", "2026-01-05T00:00:00Z"))),
        ]: self.assertEqual(f.approval(x, "owner"), want, x)


class Changes(unittest.TestCase):
    def setUp(self):
        self.box = tempfile.TemporaryDirectory()
        self.at = pathlib.Path(self.box.name) / "src"
        (self.at / "src").mkdir(parents=True)
        subprocess.run(["git", "init", "-q", "--bare", f.HOME / "repo.git"], check=True)
        os.environ.update({f"GIT_{r}_{k}": "x" for r in ("AUTHOR", "COMMITTER") for k in ("NAME", "EMAIL")})
        first = f.git("commit-tree", f.git("mktree", input=b"").decode().strip(), input="first").decode().strip()
        self.base = f.commit(first, {"src/a.rs": b"one\n", "tests/old.rs": b"old\n", "src/gone.rs": b"x\n"}, "base")
        for x in ("src/a.rs", "tests/old.rs", "src/gone.rs"):
            (self.at / x).parent.mkdir(exist_ok=True)
            (self.at / x).write_bytes(f.git("show", f"{self.base}:{x}"))
        self.addCleanup(self.box.cleanup)

    def found(self): return f.changed(self.at, f.tree(self.base))

    def test_a_commit_holds_exactly_what_changed(self):
        self.assertEqual(self.found(), {})
        (self.at / "src/a.rs").write_text("two\n")
        (self.at / "src/b.rs").write_text("new\n")
        (self.at / "src/gone.rs").unlink()
        self.assertEqual(self.found(), {"src/a.rs": b"two\n", "src/b.rs": b"new\n", "src/gone.rs": None})
        made = f.commit(self.base, self.found(), "x")
        self.assertEqual(f.changed(self.at, f.tree(made)), {})
        self.assertEqual(f.changed_between(self.base, made), self.found())
        self.assertEqual(f.problems(self.found(), f.diff(self.base, made)), [])

    def test_links_programs_and_files_outside_the_code_need_a_person(self):
        os.symlink("/etc", self.at / "src/dir")
        os.symlink("/etc/hosts", self.at / "src/link.rs")
        os.mkfifo(self.at / "src/pipe")
        (self.at / "src/a.rs").chmod(0o755)
        (self.at / "tests/old.rs").write_text("weaker\n")
        for x in (".github/workflows", "factory", "scripts", "src/nested/.git"): (self.at / x).mkdir(parents=True)
        for x in (".github/workflows/test.yml", "factory/factory.py", "scripts/package.sh", "Cargo.toml", "build.rs", ".gitignore", "src/.gitattributes"): (self.at / x).write_text("x\n")
        found = self.found()
        for x in ("src/dir", "src/link.rs", "src/pipe", "src/a.rs"): self.assertEqual(found[x], "", x)
        said = " ".join(f.problems(found, ""))
        for x in ("tests/old.rs", ".github/workflows/test.yml", "factory/factory.py", "scripts/package.sh", "Cargo.toml", "build.rs", ".gitignore", "src/.gitattributes"): self.assertIn(f"it touches {x}", said)

    def test_a_link_in_place_of_the_folder_leads_nowhere(self):
        secret = pathlib.Path(self.box.name) / "secret"
        secret.mkdir()
        (secret / "key").write_text("k")
        os.rename(self.at, self.at.with_name("moved"))
        os.symlink(secret, self.at)
        with self.assertRaises(f.Stop): self.found()

    def test_what_a_reader_could_miss_needs_a_person(self):
        ok = {"src/a.rs": b"x"}
        self.assertEqual(f.problems(ok, "+++ b/src/a.rs\n+fine\n-old\n"), [])
        for data, diff in [(ok, "+a\u202eb"), (ok, "+a\u200bb"), (ok, "+a\x1b[8mb"), (ok, "+a\u2028b"), (ok, "+++ /home/me"), (ok, "+/Users/me/x"), (ok, "+x\n" * (f.MAX_LINES + 1)), ({"src/a.rs": b"\0"}, ""), ({f"src/{i}.rs": b"x" for i in range(f.MAX_FILES + 1)}, ""), ({"src/../.github/x": b"x"}, "")]:
            self.assertEqual(len(f.problems(data, diff)), 1, diff[:20])


class Running(unittest.TestCase):
    def test_a_command_that_hangs_or_floods_is_an_error_and_input_arrives(self):
        self.assertEqual(f.run(["cat"], 5, input="x" * 200_000), (0, b"x" * 200_000))
        for cmd in (["sleep", "9"], ["sh", "-c", "exec >&- 2>&-; sleep 9"]):
            with self.assertRaisesRegex(RuntimeError, "longer than"): f.run(cmd, 1, check=False)
        with self.assertRaisesRegex(RuntimeError, "too much"): f.run(["yes"], 30)


class Line(unittest.TestCase):
    def test_a_model_cannot_mention_link_or_close_from_a_pull_request(self):
        said = f.clean("Hi @octocat, closes #12 and GH-3 ![x](https://a.test/p.png) <img src=x> a\u202eb\x1b[0m\n\n## Tests\n[y]: x")
        self.assertEqual(f.clean("## Tests"), "Tests")
        for x in ("\n", "[", "@", "#1", "GH-3", "https:", "<", "](", "\u202e", "\x1b"): self.assertNotIn(x, said)

    def test_no_secret_of_this_computer_goes_to_a_model(self):
        with mock.patch.dict(os.environ, {"GH_TOKEN": "x", "ANTHROPIC_BASE_URL": "x", "BB_CLI": "x"}): self.assertLessEqual(set(f.plain_env()), {"HOME", "PATH", "USER", "LANG"})

    def run_line(self, s, line, tick=10_000):
        with mock.patch.object(f, "LINE", line), mock.patch.object(f, "tools", dict), mock.patch.object(f, "TICK", tick), mock.patch("builtins.print"): f.advance(s)
        return f.load(s["name"])

    def test_a_stage_that_was_cut_off_runs_again_and_a_done_one_does_not(self):
        ran, s = [], f.load("cut")
        f.begin(s, 1, "T", "B", "at")
        def once(name, then, fails=0):
            def stage(s, t):
                ran.append(name)
                if ran.count(name) <= fails: raise RuntimeError("cut off")
                return then
            return stage
        line = {"start": once("start", "fix"), "fix": once("fix", "done", fails=1)}
        self.assertEqual(self.run_line(s, line)["stage"], "fix")
        self.assertEqual(self.run_line(f.load("cut"), line)["stage"], "done")
        self.run_line(f.load("cut"), line)
        self.assertEqual(ran, ["start", "fix", "fix"])

    def test_a_stage_that_always_breaks_ends_with_a_person(self):
        def broken(s, t): raise RuntimeError("no answer")
        f.begin(f.load("bad"), 1, "T", "B", "at")
        for _ in range(f.TRIES + 1): s = self.run_line(f.load("bad"), {"start": broken})
        self.assertEqual(s["stage"], "human")

    def test_a_stage_does_not_start_without_time_for_it(self):
        f.begin(f.load("late"), 1, "T", "B", "at")
        self.assertEqual(self.run_line(f.load("late"), {"start": None}, tick=0)["stage"], "start")

    def merge(self, conclusions, state="OPEN", head=None, main_moves=None):
        """What `merge` answers and what it pushed, on a repository of its own."""
        subprocess.run(["git", "init", "-q", "--bare", f.HOME / "repo.git"], check=True)
        who = {f"GIT_{r}_{k}": "x" for r in ("AUTHOR", "COMMITTER") for k in ("NAME", "EMAIL")}
        with mock.patch.dict(os.environ, who):
            first = f.git("commit-tree", f.git("mktree", input=b"").decode().strip(), input="first").decode().strip()
            base = f.commit(first, {"src/a.rs": b"one\n"}, "base")
            made = f.commit(base, {"src/a.rs": b"two\n"}, "Fix it")
            f.git("update-ref", "refs/heads/main", f.commit(base, main_moves, "other work") if main_moves else base)
        s, pushed, tested = {"number": 7, "approved": "at", "pr": "url", "base": base, "commit": made, "opened": f.time.time()}, [], []
        pr = {"number": 9, "state": state, "headRefOid": head or made, "statusCheckRollup": [{"name": k, "conclusion": v} for k, v in conclusions.items()]}
        with mock.patch.object(f, "slug", lambda: "owner/x"), mock.patch.object(f, "gh", lambda *a, **k: json.dumps(pr)), mock.patch.object(f, "still_approved"), mock.patch.object(f, "fetch"), mock.patch.object(f, "signed", lambda: who), \
                mock.patch.object(f, "job"), mock.patch.object(f, "sandboxed", lambda *a: tested.append(1) or (0, "")), mock.patch.object(f, "push", lambda repo, sha, branch: pushed.append((sha, branch))):
            try: said = f.merge(s, {})
            except f.Stop: said = "human"
        for sha, branch in pushed: self.assertEqual((branch, f.git("log", "-1", "--format=%P", sha).decode().split()[1], f.git("show", f"{sha}:src/a.rs")), ("main", made, b"two\n"))
        return said, len(pushed), len(tested)

    def test_it_merges_only_what_passed_every_check(self):
        green = dict.fromkeys(f.CHECKS, "SUCCESS")
        for want, given in [
            (("done", 1, 0), dict(conclusions=green)),
            (("done", 1, 1), dict(conclusions=green, main_moves={"src/b.rs": b"new\n"})),  # tested again together with it
            (("human", 0, 0), dict(conclusions=green, main_moves={"src/a.rs": b"three\n"})),
            (("merge", 0, 0), dict(conclusions={})),
            (("merge", 0, 0), dict(conclusions={"factory": "SUCCESS"})),
            (("merge", 0, 0), dict(conclusions={**green, "test (macos-latest)": ""})),
            (("merge", 0, 0), dict(conclusions={**green, "another": ""})),
            (("human", 0, 0), dict(conclusions={**green, "test (macos-latest)": "FAILURE"})),
            (("human", 0, 0), dict(conclusions={**green, "another": "CANCELLED"})),
            (("human", 0, 0), dict(conclusions=green, head="0" * 40)),
            (("human", 0, 0), dict(conclusions=green, state="CLOSED")),
            (("done", 0, 0), dict(conclusions={}, state="MERGED")),
        ]: self.assertEqual(self.merge(**given), want, given)

    def test_waiting_for_github_asks_once_a_tick_and_says_nothing(self):
        asked, s = [], f.load("wait")
        f.begin(s, 1, "T", "B", "at")
        s["stage"] = "merge"
        s = self.run_line(s, {"merge": lambda s, t: asked.append(1) or "merge"})
        with mock.patch("builtins.print") as said: f.report(s)
        self.assertEqual((len(asked), s["stage"], said.call_count), (1, "merge", 0))

    def tick(self, issues, triage=None):
        calls, moved = [], []
        def move(s): moved.append(s["number"]); s["stage"] = "done"; f.save(s)
        def answer(*a, **k): calls.append(a[1]); return triage or {"class": "fix", "reason": "r", "reply_draft": "d"}
        with mock.patch.object(f, "slug", lambda: "owner/x"), mock.patch.object(f, "look", lambda repo: {x["number"]: x for x in issues}), mock.patch.object(f, "gh") as gh, mock.patch.object(f, "claude", answer), mock.patch.object(f, "fetch"), mock.patch.object(f, "advance", move), mock.patch("builtins.print") as said: f.tick()
        return calls, moved, [x.args for x in gh.call_args_list], said.call_count

    def test_an_issue_is_sorted_once_and_worked_on_only_after_approval(self):
        x = {**issue(labels=()), "number": 70}
        calls, moved, gh, _ = self.tick([x])
        self.assertEqual((calls, moved, gh), (["triage"], [], [("issue", "edit", "70", "-R", "owner/x", "--add-label", "factory:fix")]))
        self.assertEqual(self.tick([x]), ([], [], [], 0))
        x = {**issue(("label", "2026-01-02T00:00:00Z", "owner")), "number": 70}
        self.assertEqual(self.tick([x])[1], [70])
        self.assertEqual(self.tick([x]), ([], [], [], 0))
        again = {**issue(("label", "2026-01-02T00:00:00Z", "owner"), ("label", "2026-01-04T00:00:00Z", "owner")), "number": 70}
        self.assertEqual(self.tick([again])[1], [70])

    def test_an_approval_is_refused_after_an_edit_and_said_once(self):
        x = {**issue(("label", "2026-01-02T00:00:00Z", "owner"), edited="2026-01-03T00:00:00Z"), "number": 71}
        self.assertEqual((self.tick([x])[1], self.tick([x])), ([], ([], [], [], 0)))

    def test_no_code_puts_on_the_label_of_a_person(self):
        source = pathlib.Path(f.__file__).read_text()
        self.assertNotIn(f.APPROVED, f.SORTED.values())
        self.assertEqual([x for x in source.splitlines() if "--add-label" in x and ("APPROVED" in x or f.APPROVED in x)], [])


if __name__ == "__main__": unittest.main()
