# Character Chat

An engine and server for stories you talk your way through. You run it on your own computer, with a local model or an AI account of your own. The screen, the model, the storage, the pictures, the worlds and the languages can all be replaced.

Three things set it apart from sending a long prompt to a model:

- **The rules are code.** A model judges what you meant, but code decides whether a belief falls, whether a blow lands and how much money is left. Eloquent nonsense doesn't win an argument.
- **Secrets stay secret.** A character's prompt holds only what that character has seen and heard. Something you whispered to one person is never sent to the call that plays another.
- **Nothing is thrown away.** The whole conversation stays on disk. When it no longer fits in the prompt, a ledger of what happened stays, and the lines that matter now are put in front of the character who heard them.

## Start

You need [Rust](https://rustup.rs) and one text model.

```sh
cargo build --release
./target/release/character-chat        # http://127.0.0.1:4317
```

By default it runs the [Claude Code](https://code.claude.com/docs) installed on this computer, unmodified and signed in by you. If `ANTHROPIC_API_KEY` is set, Claude Code uses that key and you pay per use. Other choices:

```sh
MODEL=codex ./target/release/character-chat                                             # the Codex installed here, signed in by you
MODEL_URL=http://127.0.0.1:1234/v1 MODEL=name BUDGET=8000 ./target/release/character-chat   # LM Studio, Ollama, llama.cpp, vLLM
```

Then `./target/release/character-chat doctor` tells you whether the model keeps the contract.

Each person signs in with their own account. This project never sees a login or a key, and nobody may use it to serve other people from one subscription: [Anthropic's terms](https://code.claude.com/docs/en/legal-and-compliance) ask for API keys there. It is not made or endorsed by Anthropic, OpenAI or Google.

The server has no login. Don't open it to the internet as it is: strangers would play on your account.

## The worlds in this repository

| World | Kind |
|---|---|
| `letters` | A small island where letters arrive with no sender. People hold beliefs, lie, and change their minds only for a reason |
| `harbor` | An adventure in a port under falling ash. Dice, wounds, coins and belongings are counted by code, and what is close to impossible stays hard however strong you get |
| `coliseum` | An adventure where you write your own power, however silly, and it is true |
| `duke-ransom` | In Korean. You wake up as a serf on a lost battlefield, and the rebel grand duke pinned under his horse surrenders to you. 62 main characters, most of whom come in later with plots of their own, more than fifty other named locals, no fixed job, and a second continent later on |

You can enter as yourself, as one of the characters, or call characters to a place of your choosing.

While you play you can choose how long the answers are, rewind, and save a story with its world as one file to share.

More Korean worlds are in `examples/ko`. Play them with `ROOT=examples/ko UI=ui ./target/release/character-chat`.

## Extending it

| You want to | You write | Read |
|---|---|---|
| make your own screen | anything that speaks HTTP; the smallest one is [examples/mini-ui](examples/mini-ui/index.html) | [API.md](docs/API.md) |
| use another model, or a different one per job | a few lines of `chat.toml`, or a command in any language like [examples/adapter.py](examples/adapter.py) | [ADAPTERS.md](docs/ADAPTERS.md) |
| draw portraits | a command that turns JSON into an image | [IMAGES.md](docs/IMAGES.md) |
| store sessions elsewhere | the Rust trait `Storage` | [ADAPTERS.md](docs/ADAPTERS.md) |
| make a world | a text file and `character-chat make`, or JSON by hand | [WORLDS.md](docs/WORLDS.md) |
| make a genre | `rules.play` in the world: pace, choices, what can fail, what counts, whether events wait. Write only what differs | [WORLDS.md](docs/WORLDS.md#making-your-own-genre) |
| share a world, or play someone else's | one zip with the world and its pictures: `character-chat export` and `import`, or the buttons on the screen | [WORLDS.md](docs/WORLDS.md#sharing-templates) |
| add a language | a copy of the folder `src/prompts/en` | [WORLDS.md](docs/WORLDS.md#languages) |

[DESIGN.md](docs/DESIGN.md) explains how a turn works, why, and what hasn't been measured.

## Tests

```sh
cargo test                                          # the rules, no model involved
./target/release/character-chat eval letters        # a real model plays the world and is graded
```

## Taking part

[CONTRIBUTING.md](CONTRIBUTING.md) says how to send a change, [SECURITY.md](SECURITY.md) how to report a hole.

## Status

Early. Single player only. Error messages are English only. No license has been chosen yet, so for now all rights are reserved.
