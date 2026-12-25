"""A text model as a command. Here it is Claude Code; replace ask() with anything that answers.

chat.toml:   [text]
             command = "python3 examples/adapter.py"
Then check:  character-chat doctor
"""
import json, subprocess, sys, tempfile

call = json.load(sys.stdin)  # { v, role, system, prompt, effort, schema }


def ask(call):
    args = ["claude", "-p", "--safe-mode", "--tools", "", "--system-prompt", call["system"], "--output-format", "json", "--effort", call["effort"]]
    if call["schema"]:
        args += ["--json-schema", json.dumps(call["schema"])]
    done = subprocess.run(args, input=call["prompt"], capture_output=True, text=True, cwd=tempfile.gettempdir())
    if done.returncode:
        sys.exit(done.stderr or "claude failed")  # shown on screen, so never print a key
    answer = json.loads(done.stdout)
    return json.dumps(answer["structured_output"]) if call["schema"] else answer["result"]


print(ask(call), end="")
