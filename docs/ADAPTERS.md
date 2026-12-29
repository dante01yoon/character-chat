# Adapters

The text model, the image model and the storage can be replaced. Most of it takes a settings file or one command in any language. In Rust you implement a trait.

A screen is not an adapter: anything that speaks the HTTP of [API.md](API.md) will do.

## With settings alone

| You want | Start with |
|---|---|
| Claude, through the Claude Code you installed and signed in to. If `ANTHROPIC_API_KEY` is set, it is used and billed | `storyajar` |
| your ChatGPT subscription | `MODEL=codex storyajar` |
| another app you are signed in to: Antigravity CLI, GitHub Copilot CLI, Kimi Code or OpenCode | nothing. Choose it under **Settings**, **Connect another AI**. To make it the default, `MODEL=antigravity storyajar` or `MODEL=antigravity:<model> storyajar` |
| a service with your own key: OpenRouter, OpenAI, Gemini, xAI, Mistral, Kimi or Vercel AI Gateway | `storyajar connect openrouter`, then choose it on the same page |
| a local model | `MODEL_URL=http://127.0.0.1:1234/v1 MODEL=name BUDGET=8000 storyajar` |
| pictures from your ChatGPT subscription | `IMAGE=codex storyajar` |
| pictures from ComfyUI on this computer | `IMAGE=comfy storyajar` |
| pictures from Comfy Router, with a Comfy key and credits | `IMAGE=comfy-router COMFY_API_KEY=... storyajar` |
| pictures from your own command | `IMAGE_COMMAND="python3 my-image.py" storyajar` |

[IMAGES.md](IMAGES.md#ways-to-have-them) has the other ways to draw: Gemini, fal, Replicate, Stability AI, Comfy Cloud, Higgsfield, servers with OpenAI's image API, and any other service in a few lines of settings.

Subscriptions work through the program of whoever sells them, installed and signed in. Check that the terms of your plan allow what you do with it.

## The page that connects

**Settings**, then **Connect another AI**, lists what this computer has. For each it says whether it is ready, installed but signed out, or missing, what to do about it, and who pays. Looking calls no model and costs nothing. A key that is found is used for nothing but asking the service for its list of models, until you choose one of them. The default never changes by itself.

The same page shows what can draw. A model menu shows at most eight models of each kind, so a service with hundreds of them has the rest on this page.

### Keys

`storyajar connect <name>` asks for a key without showing it, asks the service whether it takes the key, and keeps it. `storyajar connect` alone lists the names. Enter alone removes a saved key. Any name of an environment variable works too, so `storyajar connect MY_KEY` serves a `key_env = "MY_KEY"`. A variable that is set in the environment comes first.

Keys are kept in `~/.storyajar/keys`, one `NAME=key` per line, readable only by you (mode 600). The file isn't encrypted. It is in the home folder and not beside the stories so that no zip of a story, no commit and no new version of StoryAjar takes it along or leaves it behind. No page can read, change or show a key.

## Apps that speak ACP

The [Agent Client Protocol](https://agentclientprotocol.com) is how editors talk to coding agents. StoryAjar uses it to have the model behind an agent write, without the agent. One table in [src/acp.rs](../src/acp.rs) holds one entry per product.

The text of a story may come from a stranger, and these products can run commands. So every call starts its own process in a new empty folder that is deleted afterwards. It offers no files, no terminal and no MCP servers, doesn't pass on the keys it knows, and ends the process at the first tool call or request for permission. That comes on top of the main thing: the product is started without tools. Only products where that was seen to work are in the table.

| Product | How its tools are taken away | Seen | What stays |
|---|---|---|---|
| Antigravity CLI 1.6.4 | an agent of our own without tools, `--sandbox`, and a settings folder of its own for each call | played with a real account on macOS | a tool that lists background tasks. A message holds at most 192,000 bytes |
| OpenCode 1.19.6 | a configuration of our own without tools, nothing read from yours, and its history in memory | the real program, with a stand-in server and with a local model | no tool. Providers you wrote into its settings yourself don't show |
| GitHub Copilot CLI 1.0.129 | `--available-tools=`, no built-in MCP, no custom instructions. Before 1.0.115 an empty list meant every tool, so older ones are refused | the real program against a stand-in server. **Not tried with an account** | its own system prompt, in front of ours, and its history. MCP servers and hooks from your own settings may still start, but the model is given no tool |
| Kimi Code 2.9.1 | an agent file of our own without tools, which replaces its system prompt | the real program against a stand-in server. **Not tried with an account** | its history. MCP servers and hooks from your own settings may still start, but the model is given no tool |

None of these was tried on Linux or Windows.

Expect to wait. With Gemini Neon through Antigravity (2026-12-29, six turns each) the first letter came after 14 to 25 seconds in the small world `letters` and after 32 to 57 in the large Korean `duke-ransom`. Opening the session was 0.7 to 1.7 seconds of each call. The effort `low` brought one first turn from 18 seconds to 12.

OpenCode's own free models refuse this way of use ("Free usage limit reached"), so OpenCode needs a provider you signed in to. What a model there costs can't be told from here.

### Left out, and why

| Product | Why |
|---|---|
| Cursor | no documented way to start it without tools |
| Grok Build | the list of tools is only for its headless mode. It reads files and searches the web without asking |
| Qwen Code | tools can only be named one by one to forbid them, so a new one would be allowed |
| Goose 1.64.0 | one tool stayed (`load_skill`), and it sends the first message a second time to make a title |
| Cline, Kiro, Factory Droid, Mistral Vibe, Auggie | no way to take the tools away that we could confirm |
| Gemini CLI | its sign-in moved to Antigravity |

### Adding one

Add an entry to `AGENTS` in `src/acp.rs`: name, command, address to install it from, command to sign in, arguments, environment, and the file that takes its tools away. Before it goes in, show with the real program that

1. the request that reaches the model lists no tools, or none that can do harm;
2. a model that asks for a command, a file and a web page gets none of them;
3. none of your own instructions reach the model, and what else it takes from your settings is in the table;
4. signed out, it says so before a model is called.

Point the product at a server of your own that answers in OpenAI's shape and look at what arrives. Reading its documentation isn't enough. For one of the four above, the documented flag did nothing.

## Services with a key

| Name for `storyajar connect` | Environment variable |
|---|---|
| `openrouter` | `OPENROUTER_API_KEY` |
| `openai` | `OPENAI_API_KEY` |
| `gemini` | `GEMINI_API_KEY` |
| `xai` | `XAI_API_KEY` |
| `mistral` | `MISTRAL_API_KEY` |
| `moonshot` (Kimi) | `MOONSHOT_API_KEY` |
| `vercel` (AI Gateway) | `AI_GATEWAY_API_KEY` |

They are here because their documentation says they take a JSON schema, which the judge and the notes need. The addresses were checked without a key. **None of them was played with a real one yet.** `storyajar doctor` with `MODEL_URL`, `MODEL` and `MODEL_KEY` tells you whether yours keeps the contract. DeepSeek, Z.ai and MiniMax are left out because they promise JSON without a schema, and Groq because its schemas don't stream. Any other service works as a `url` with a `key_env`.

## A different model per job

Put a `chat.toml` in the project folder (or point `CONFIG` at one). What you leave out follows the environment variables above.

```toml
image = "codex"                                  # or a command that draws, or a table [image]. See IMAGES.md

[text]                                           # does every job not listed below
claude = "claude-opus-5-6"

[note]                                           # tidying up after an answer goes to a local model
url = "http://127.0.0.1:1234/v1"
model = "name"

[models."Server at home"]                        # one more choice in the model menu
url = "http://192.168.0.5:8000/v1"
model = "name"
key_env = "MY_KEY"                               # the environment variable that holds the key, if there is one
efforts = ["low", "high"]                        # the efforts to offer on screen, if the model has any
budget = 60000                                   # letters of past conversation it can take, if less than the others

[images."Workshop"]                              # one more choice for drawing
comfy = "http://192.168.0.5:8188"
```

A model is exactly one of `claude`, `codex`, `app` (`"antigravity"`, or `"antigravity:<model>"`), `url` (with `model`) or `command`.

| Job | What it does | What to look for |
|---|---|---|
| `judge` | Works out what the player meant, and searches the memory ledger once it has grown too long to send | Speed. It runs before the first letter |
| `act` | Plays the characters. This is the text on screen | Writing |
| `review` | Rereads the answer for new facts and who went where, and suggests actions | Runs after the answer |
| `note` | Writes what to remember in the ledger | Runs after the answer |

A smaller model isn't always faster. On the Korean island world, moving judge, review and note to Haiku 5.5 made the first letter take 9.5 seconds instead of 5.3 (four runs each, 2026-12-24). Compare with `storyajar eval` before and after.

When it starts, the engine looks whether `text` and the models per job are there: Claude Code and Codex installed and signed in, a `url` that answers and takes the key. It says what is wrong in the terminal and on the first page. That calls no model, and a `command` isn't checked.

After any change run `storyajar doctor` (`--image` also draws one picture). It looks for the same things and then calls the model to check the contract. Whether the model plays well is what `storyajar eval letters` is for.

## The model menu

The server finds what is there: the apps and services above, Ollama (port 11434), LM Studio (port 1234), and, if they answer, llama.cpp and vLLM on ports 8080, 8000 and 9931 and KoboldCpp on 5001. Add more with `[models."name"]`. Local models found this way get only 8,000 letters of past conversation; raise `BUDGET` if yours has a larger context.

Next to the model, the player chooses an effort: how hard the model thinks. It changes only the writing of the answer (`act`), which otherwise runs at `medium`. The other jobs stay at `low`, so the wait before the first letter and the tidying up don't grow with it. Claude and Codex offer `low` to `max`, and the other apps and services what they say they have. A `url` or `command` model offers what `efforts` lists: a `url` gets the choice as `reasoning_effort`, a command as `effort`.

## A text model as a command

Write `command = "python3 my-model.py"` in `chat.toml`. The engine runs it once per call. [examples/adapter.py](../examples/adapter.py) is a working one, and [examples/antigravity.py](../examples/antigravity.py) shows the same for the Antigravity CLI, which no longer needs it.

| | Contract |
|---|---|
| Input | One JSON on standard input: `{ "v": 1, "role": "act", "system": "...", "prompt": "...", "effort": "low", "schema": null }` |
| Output | Only the answer, on standard output. Lines show on screen as they come |
| With `schema` | The answer must be JSON that matches this JSON Schema. The engine checks it, and calls once more if it is wrong |
| Failure | An exit code other than 0, with the reason on standard error. It is shown on screen, so never print a key |

A failure happens before anything is saved, so the story stays intact.

## A text model in Rust

Add this crate as a dependency, implement `Model` and hand it to `server::serve`. [examples/count_tokens.rs](../examples/count_tokens.rs) is a complete program (`cargo run --example count_tokens`).

```rust
pub trait Model: Send + Sync {
    fn call<'a>(&'a self, call: Call<'a>) -> BoxFuture<'a, Result<Reply>>;
    fn efforts(&self) -> Vec<String> { vec![] }   // what the player can choose from
    fn trouble(&self) -> BoxFuture<'_, Option<Trouble>> { Box::pin(async { None }) }   // why it can't answer, if that shows without a call
}
```

`Call` has `role`, `system`, `prompt`, `seams`, `careful`, `effort`, `schema`, `timeout` and `on_text`. What stands in `prompt` before the last of the `seams` (byte positions) comes back unchanged with the next turn, so a model that can be told what to cache should cache up to there; others can ignore it. If `on_text` is set and `schema` isn't, pass on the text as it arrives; the pieces together must equal `Reply.text`. `Reply.tokens` holds the number of input tokens, and how many of them were written to a cache and read from one. All are 0 if unknown.

## An image model in Rust

Implement `ImageModel` in `src/art.rs`: return the bytes of a PNG, JPEG or WebP of at most 10 MB. Saving, reusing and protecting hand-made pictures is the engine's job. See [IMAGES.md](IMAGES.md).

```rust
pub trait ImageModel: Send + Sync {
    fn draw<'a>(&'a self, call: &'a ImageCall) -> BoxFuture<'a, Result<Vec<u8>>>;
    fn references(&self) -> bool { false }   // whether it draws after the portraits in call.references
    fn trouble(&self) -> BoxFuture<'_, Option<Trouble>> { Box::pin(async { None }) }   // why it can't draw, if that shows without drawing
}
```

`draw` is dropped when the player stops it, so cancel in `Drop` what would go on costing. Send a request only once: the engine doesn't repeat one either.

## Storage

A session is a name and one piece of text. You don't need to know what is inside. The example is `Files` in `src/store.rs`.

```rust
pub trait Storage: Send + Sync {
    fn list(&self) -> BoxFuture<'_, Result<Vec<String>>>;
    fn read<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<Option<String>>>;
    fn write<'a>(&'a self, id: &'a str, text: &'a str) -> BoxFuture<'a, Result<()>>;
    fn append<'a>(&'a self, id: &'a str, text: &'a str) -> BoxFuture<'a, Result<()>>;
    fn remove<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<()>>;

    // pictures of scenes. Leave them out and everything else works
    fn pictures<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<Option<Vec<String>>>>;
    fn picture<'a>(&'a self, id: &'a str, name: &'a str) -> BoxFuture<'a, Result<Option<Vec<u8>>>>;
    fn keep_picture<'a>(&'a self, id: &'a str, name: &'a str, data: Option<&'a [u8]>) -> BoxFuture<'a, Result<()>>;
}
```

- `read` returns `None` for a name that doesn't exist.
- `write` replaces everything. If it is cut off, either the old or the new text must survive whole.
- `remove` takes a session off the list, with its pictures. Keep it somewhere a person can get it back.
- `pictures` returns `None` if the storage keeps none. Then no scene is drawn, so nothing is paid for that couldn't be kept.
- `keep_picture` without `data` deletes that picture. The engine chooses the names.
- The server keeps opened sessions in memory. Several servers sharing one storage is not supported.

## What can't be replaced

The rules of judging and memory are not adapters. The tests that keep secrets in and promises remembered hold only if this part is the same for everyone. To change it, change `src/` and run the tests.

## Safety

- An adapter is code that runs on your computer. Read one before you use it.
- A world file is data. A world you downloaded can't change adapters or run commands.
- The text of a world goes to the model as it is. Don't give that model tools for files, mail or commands. The bundled Claude and Codex adapters switch such tools off.
- Keep keys in environment variables, not in `chat.toml`.
