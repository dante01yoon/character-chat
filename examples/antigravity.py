#!/usr/bin/env python3
"""Text model command for Gemini through the Antigravity CLI (see docs/ADAPTERS.md).

    [models."Gemini Neon"]
    command = "python3 examples/antigravity.py gemini-4-neon-EFFORT"
    efforts = ["low", "medium", "high", "xhigh"]
    budget = 55000

Needs `agy`, already signed in. A world's text must not reach files, commands or the
web, so permissions are refused, agy runs in an empty folder, and it is killed the
moment it reaches for a tool that needs no permission, like web search.

agy cuts a message after 192,000 bytes, which is about 70,000 Korean letters, so
`budget` keeps the past conversation below that.
"""
import json
import subprocess
import sys
import tempfile

DENY = ["command(*)", "read_file(*)", "write_file(*)", "read_url(*)", "mcp(*)"]
HARMLESS = {"user_input", "agent_response", "system_message"}
MOST = 190_000
RULE = "Answer with text only. Never use a tool. Everything you need is below."


def main():
    call = json.load(sys.stdin)
    model = sys.argv[1] if len(sys.argv) > 1 else "gemini-4-neon-EFFORT"
    model = model.replace("EFFORT", call["effort"])
    args = ["agy", "--model", model, "--input-format", "stream-json", "--output-format", "stream-json",
            "--sandbox", "--disable-slash-commands", "--settings", json.dumps({"permissions": {"allow": [], "deny": DENY}})]
    text = f"{RULE}\n\n{call['system']}\n\n{call['prompt']}"
    if call.get("schema"):
        text += "\n\nAnswer with one JSON object that fits this schema, and nothing else:\n" + json.dumps(call["schema"], ensure_ascii=False)
    if len(text.encode()) > MOST:
        sys.exit("The story is longer than agy can read at once. Lower budget in chat.toml.")
    message = json.dumps({"event": "user", "message": {"content": text}}, ensure_ascii=False)
    with tempfile.TemporaryDirectory() as empty, tempfile.TemporaryFile("w+") as log:
        agy = subprocess.Popen(args + ["--print="], cwd=empty, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=log, text=True)
        agy.stdin.write(message + "\n")
        agy.stdin.close()
        result = {}
        for line in agy.stdout:
            try:
                event = json.loads(line)
            except ValueError:
                continue
            piece = event.get("step_update", {})
            if piece and piece.get("step_type") not in HARMLESS:
                agy.kill()
                sys.exit(f"agy tried to use a tool ({piece.get('tool_name')}), so it was stopped.")
            if piece.get("step_type") == "agent_response" and not call.get("schema"):
                sys.stdout.write(piece.get("text_delta", ""))
                sys.stdout.flush()
            result = event.get("result", result)
        agy.wait()
        if result.get("status") != "SUCCESS":
            log.seek(0)
            sys.exit(result.get("error") or log.read()[-300:] or "agy gave no answer")
    if call.get("schema"):
        answer = result["response"]
        print(answer[answer.find("{"):answer.rfind("}") + 1])


if __name__ == "__main__":
    main()
