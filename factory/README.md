# The factory

It takes a bug report to `main`: sort, reproduce, fix, review, test, open, merge. A person decides once: which issue it may work on. It never releases.

It runs on the maintainer's Mac with their own Codex and Claude Code logins. The repository holds no secret for it, and GitHub Actions only runs the usual tests.

## The line

| Stage | Who | What has to be true to go on |
|---|---|---|
| Sort | Claude, no tools | it answered in the given shape |
| **Approve** | **a person** | the owner put `factory:approved` on, and the text has not changed since |
| Reproduce | Codex, in a sandbox | one new file `tests/issue_<number>.rs` that compiles and fails on `main` |
| Fix | Codex, in a sandbox | only allowed files changed, and `cargo test --locked` passes on exactly the commit that will be sent |
| Review | Claude, no tools | nothing left that has to change |
| Open | the script | the approval still stands |
| Merge | the script | every check on GitHub passed on exactly this commit, and the approval still stands. If `main` has moved, all tests pass again together with it |

A model never decides that a stage is done. The script runs the tests itself, on a fresh copy, and reads the changed files itself.

## Labels

| Label | Put on by | Means |
|---|---|---|
| `factory:fix` | the script | a bug a test can show |
| `factory:spec` | the script | a person must first decide how it should work |
| `needs-info` | the script | steps, input or expected result are missing |
| `factory:approved` | **only the owner, by hand** | work on exactly this text |
| `needs-human` | the script | it stopped here |

A question, spam, a possible security hole or a text that tries to steer the model gets no label. The script tells the maintainer. It never comments on an issue: a draft of an answer waits on the Mac.

If the text changes after the approval, or changed in the ten minutes before it, the script doesn't start. Read it again, take the label off and put it back on. The same is how you let it try again. Your approval counts more than the sorting: a request sorted as `factory:spec` is worked on too once you approve it.

## When a person takes over

The script merges nothing, puts `needs-human` on and keeps the commit in its own folder when

- the change touches anything but `src/`, `ui/`, `docs/`, `examples/` and its own new test: workflows, releases, dependencies, the factory, an existing test;
- it is larger than 8 files or 250 lines, or adds a link, a program, an invisible character or a path of somebody's computer;
- the bug can't be shown by a test, or the right behavior is a decision;
- three fixes didn't hold, or the reviewer objected twice;
- a check on GitHub fails, or the change no longer fits on `main` (the pull request stays open);
- the sandbox let something through.

## What a stranger's text can reach

Anyone can write an issue, so every model that reads one is treated as if it took orders from it.

- **Sorting and reviewing** happen without tools, in an empty folder, with an answer of a fixed shape.
- **Codex** starts with a home of its own: no settings, skills, apps, connections or notes of its owner. Its commands and patches write only the copy of the source, and read only that, the compiler, and the system. They have no network.
- **`cargo test`** runs code that a model wrote, so it runs under [`sandbox.sb`](sandbox.sb) with the same limits. Tests may talk to each other on 200 local ports. Every other local service stays closed.
- **The GitHub login** is used by the script alone. No model and no test gets it.
- **The script** never runs git in a folder a model has written to, and makes text from a model harmless before it goes into a pull request.

Before every run the script tries to break out of both sandboxes: the home folder, logins, the keychain, other local services, the internet, other programs. If one way works, nothing runs.

What this doesn't cover: a hole in macOS or Codex itself, code that fills the disk or writes to the system log, a service that starts on one of the 200 ports in the middle of a test, and a clever change that the reviewer misses. After your approval nobody else has to look before it is on `main`, so approve only what you would let a stranger ask for, and read what was merged before a release. When a pull request opens, GitHub Actions runs the new code too, on a machine of its own with a token that can only read this public repository.

## Set it up

You need a Mac with Xcode, `rustup`, `gh`, `codex` and `claude`, all signed in, and Python 3.9 or later.

```sh
export FACTORY_HOME=/somewhere/outside/the/repository   # about 3 GB
python3 factory/factory.py labels   # once
python3 factory/factory.py probe    # both sandboxes hold?
python3 factory/factory.py tick     # look at GitHub once
```

Run `tick` every few minutes with any scheduler. Without a new or approved issue it asks GitHub one question, calls no model and prints nothing. It works on one issue at a time, stops itself before 15 minutes and goes on at the next tick. If it is cut off, the stage runs again from the last commit.

Limits: 20 issues sorted a day, 3 fixes and 2 reviews an issue, and a time limit on every call. `usage.jsonl` in `FACTORY_HOME` has the time and tokens of each one.

To try an issue that isn't on GitHub, put `{"title": "...", "body": "..."}` in a file and run `python3 factory/factory.py try file.json`.

## Change it

`python3 -m unittest discover factory` checks the rules above without a model. The prompts are in [`prompts`](prompts).
