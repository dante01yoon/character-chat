<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/logo-dark.svg">
  <img src="docs/media/logo-light.svg" width="56" alt="StoryAjar logo: a door opening between two quotation brackets">
</picture>

# StoryAjar

**An open source story engine where the AI writes the scene, and code keeps the dice, the money and the secrets.**

<img src="docs/media/turn.webp" width="350" alt="Animation: the player claims the captive in front of the riders, and the answer appears line by line with portraits, a result and a new ability score">

</div>

On a Mac with an Apple chip, with [Claude Code](https://code.claude.com/docs/en/setup) installed and signed in:

```sh
curl -fsSL https://github.com/dante01yoon/storyajar/releases/latest/download/storyajar-macos-arm64.tar.gz | tar xz
cd storyajar-*
./storyajar
```

Then open <http://127.0.0.1:4317>. [Windows, Linux, Intel Macs](#start-playing) · [Other models](#choose-your-model) · [What a turn costs](#what-a-turn-costs) · [Change the screen](#change-the-screen) · [Docs](https://storyajar.com/docs/)

<sub>The animation is one real turn. The 22-second wait before the first words is cut to about one second, and the rest plays at twice the speed.</sub>

A knight is pinned under his dead horse. He throws you his glove and says he is the Grand Duke, and now your captive. Your own captain wants his throat cut. Torches are coming across the field.

What do you do? There is no list of right answers. Write what you say or do, and the story goes on from there.

## Start playing

You need one text model. By default that is Claude through [Claude Code](https://code.claude.com/docs/en/setup), installed on this computer and signed in by you. You can also use [another one](#choose-your-model).

**1. Get StoryAjar.** One file holds the program, the screen and the stories.

| Your computer | File |
|---|---|
| Mac with an Apple chip | [storyajar-macos-arm64.tar.gz](https://github.com/dante01yoon/storyajar/releases/latest/download/storyajar-macos-arm64.tar.gz) |
| Mac with an Intel chip | [storyajar-macos-intel.tar.gz](https://github.com/dante01yoon/storyajar/releases/latest/download/storyajar-macos-intel.tar.gz) |
| Linux, x64 | [storyajar-linux-x64.tar.gz](https://github.com/dante01yoon/storyajar/releases/latest/download/storyajar-linux-x64.tar.gz) |
| Windows, x64 | [storyajar-windows-x64.zip](https://github.com/dante01yoon/storyajar/releases/latest/download/storyajar-windows-x64.zip) |

On a Mac or Linux, the three commands at the top of this page do it all. Put the name of your file in the first one. On Windows, in PowerShell:

```powershell
curl.exe -fLO https://github.com/dante01yoon/storyajar/releases/latest/download/storyajar-windows-x64.zip
tar -xf storyajar-windows-x64.zip
cd storyajar-*
.\storyajar.exe
```

**2. Play.** Open <http://127.0.0.1:4317>, choose a story, and press **Start**, then **Begin**. Write what you say. Put actions in brackets: `(I pick up the glove) Whose is this?`

If the model is missing or signed out, the terminal and the first page say so and tell you what to do. You can look at the stories either way.

<img src="docs/media/stories.webp" width="100%" alt="The first screen: a large picture of the featured story, and below it the covers of stories in the box">

You can enter as yourself, as one of the characters, or call characters to a place of your choosing. While you play you can rewind, change how long the answers are, and switch models between turns. The language is under **Settings**.

### If your computer won't open it

The files aren't signed yet, so your computer can't tell who made them. `SHA256SUMS` on the [release page](https://github.com/dante01yoon/storyajar/releases/latest) lets you check that a file arrived whole.

- **Mac.** A file you got with `curl` opens without a question. One you got with a browser shows "“storyajar” Not Opened. Apple could not verify “storyajar” is free of malware". Press **Done**, not **Move to Trash**, and run `xattr -d com.apple.quarantine storyajar` in its folder. Or open **System Settings**, **Privacy & Security**, and press **Open Anyway**, [as Apple describes](https://support.apple.com/en-us/102445).
- **Windows.** Microsoft says [SmartScreen](https://learn.microsoft.com/en-us/windows/security/operating-system-security/virus-and-threat-protection/microsoft-defender-smartscreen/) warns about files that few people have downloaded. Nobody has tried this file on a Windows desktop yet, so [tell us what you see](https://github.com/dante01yoon/storyajar/issues/new/choose).

### Get a new version

Your saved stories are in the `sessions` folder next to the program. No download contains a folder of that name. Stop StoryAjar, unpack the new version next to the old one, and copy your saved stories over, with your own folder names:

```sh
cp -R storyajar-OLD/sessions storyajar-NEW/
```

If you made a settings file, copy `chat.toml` the same way. If you played the Korean worlds in `examples/ko`, those saves are in `examples/ko/sessions`: copy that folder into the new `examples/ko`.

With two versions side by side, write the new folder's full name after `cd`.

Stories you added or made are folders in `worlds`. Copy those too. Delete the old folder only after you have seen your stories in the new one.

### Build it yourself

With [Rust](https://rustup.rs):

```sh
git clone https://github.com/dante01yoon/storyajar.git
cd storyajar
cargo build --release
./target/release/storyajar
```

Wherever this page says `./storyajar`, use `./target/release/storyajar`. To update, run `git pull` and build again. Git leaves `sessions` alone.

## What a turn costs

One message from you is not one call to the model. A judge reads it, one or more writers answer, and up to three helpers reread the answer, take notes and suggest what to do next. In a long story it also searches the notes on old turns, which is a call or more. Four turns we counted took 5, 5, 5 and 6 calls.

- **How much it reads.** In a long adventure in Korean, a turn read about 50,000 tokens at the start and 350,000 from turn 85 on, where it stopped growing. That leaves out the reread after the answer. It was measured with Claude Opus 5.6 and the default settings. Other stories and languages differ, and [DESIGN.md](docs/DESIGN.md#what-has-been-measured) has the details.
- **Who pays.** With a Claude or ChatGPT subscription, playing uses up the same limits as your other work there. With an API key you pay for every token.
- **How to spend less.** `BUDGET` is how many letters of the past conversation are sent, 120,000 unless you change it:

  ```sh
  BUDGET=20000 ./storyajar
  ```

  With that number, 4 of 4 questions about the early turns of one 40-turn adventure were still answered right. It doesn't shrink the first turns, which are mostly the story's own people and rules. A smaller **Model** in the menu costs less too.

## The same scene in English, Chinese and Korean

<img src="docs/media/play-phones.webp" width="100%" alt="Three phone screens of the same moment in English, Chinese and Korean. A soldier who was playing dead opens his eyes in fright and complains, each time in different words">

The screen, the storyteller and the first five stories in the box also come in Japanese. These are real games, one played in each language with Claude Opus 5.6. The soldier who was playing dead has just been noticed. His face changes with his mood, and he answers what each player really wrote.

<img src="docs/media/play-en.webp" width="100%" alt="The game in English on a computer. A frightened Bastien speaks, three possible actions wait below, and a panel lists health, money, wounds, goals and what each person thinks of you">

<table>
<tr>
<td width="50%"><a href="docs/media/play-zh.webp"><img src="docs/media/play-zh.webp" width="100%" alt="The same scene played in Chinese on a computer"></a></td>
<td width="50%"><a href="docs/media/play-ko.webp"><img src="docs/media/play-ko.webp" width="100%" alt="The same scene played in Korean on a computer"></a></td>
</tr>
<tr>
<td align="center">中文</td>
<td align="center">한국어</td>
</tr>
</table>

## Any story you like

<img src="docs/media/banner.webp" width="100%" alt="A person speaks, and the words flow out into a fantasy valley, a study full of books, a rainy detective street and a distant planet">

<table>
<tr>
<td width="50%"><img src="docs/media/genre-fantasy-game.webp" width="100%" alt="Three adventurers look at a castle with a dragon coiled around it"><br><b>A game.</b> Dice, wounds, money and skills, all counted by code.</td>
<td width="50%"><img src="docs/media/genre-novel.webp" width="100%" alt="Two people meet on a railway platform by the sea"><br><b>A novel.</b> No numbers. Two people, a platform and what they don't say.</td>
</tr>
<tr>
<td width="50%"><img src="docs/media/genre-sci-fi.webp" width="100%" alt="An astronaut stands at the window of a ship, with a ringed planet outside"><br><b>A science fiction film.</b> The last person awake on the ship is you.</td>
<td width="50%"><img src="docs/media/genre-mystery.webp" width="100%" alt="A detective with a lantern studies an overturned chair while four guests watch"><br><b>A mystery.</b> Four guests, and one of them has a lie ready.</td>
</tr>
</table>

These four pictures are ideas for stories, not stories in the box. The [stories you can play now](#stories-in-the-box) are further down. To make your own, describe it in a text file and run `storyajar make`, or write the JSON by hand. The world decides its own pace, what can fail and whether numbers exist at all. [WORLDS.md](docs/WORLDS.md) shows how.

## What makes it different from a long prompt

- **The rules are code.** A model judges what you meant. Code decides whether a belief falls, whether a blow lands and how much money is left. Eloquent nonsense doesn't win an argument.
- **Secrets stay secret.** A character who speaks in a call of their own gets only what that character knows, has seen and has heard. In an adventure one narrator plays everyone else. It reads all you did, but the hidden facts of the story are never sent to it.
- **Nothing is thrown away.** The whole conversation stays on disk unless you rewind it. When it no longer fits in the prompt, a ledger of what happened stays, and the engine looks for the old turns that matter now and puts back what fits.

<p align="center"><a href="docs/HOW.md"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/how/turn-dark.svg">
  <img src="docs/media/how/turn-light.svg" width="400" alt="One turn from top to bottom. You write, a model judges, code applies the rules and picks what the speaker may know, a model writes the words, code saves the turn, and more model calls reread it and take notes">
</picture></a></p>

[HOW.md](docs/HOW.md) explains it in pictures: a turn, the memory, the secrets, rewinding, and how this compares to RAG and ontologies. [DESIGN.md](docs/DESIGN.md) says what has been measured and what hasn't.

## Choose your model

| You have | Start with |
|---|---|
| a Claude subscription, through Claude Code | `./storyajar` |
| an Anthropic API key | the same, with `ANTHROPIC_API_KEY` set. You pay per use |
| a ChatGPT subscription, through Codex | `MODEL=codex ./storyajar` |
| Antigravity CLI, GitHub Copilot CLI, Kimi Code or OpenCode, signed in | nothing. Pick it under **Settings**, **Connect another AI** |
| OpenRouter, OpenAI, Gemini, xAI, Mistral, Kimi or Vercel AI Gateway, with your key | `./storyajar connect openrouter`, then pick it in the same place |
| a local model in LM Studio, Ollama, llama.cpp or vLLM | `MODEL_URL=http://127.0.0.1:1234/v1 MODEL=name BUDGET=8000 ./storyajar` |
| another service that speaks the OpenAI API | the same, with its address in `MODEL_URL` and its key in `MODEL_KEY` |

On Windows, set them first: `$env:MODEL = "codex"; .\storyajar.exe`. There StoryAjar needs `claude.exe` or `codex.exe` on the `PATH`. The `.cmd` file that npm installs won't do.

Then `./storyajar doctor` tells you whether the model keeps the contract. That is a check of the format. How well a model writes is for you to judge: the quality of local models over a whole story hasn't been measured. You can also give each job a different model. See [ADAPTERS.md](docs/ADAPTERS.md).

Each person signs in with their own account. This project never sees your login, and a key you set goes only to the service you set it for. Nobody may use the project to serve other people from one subscription: [Anthropic's terms](https://code.claude.com/docs/en/legal-and-compliance) ask for API keys there. It is not made or endorsed by Anthropic, OpenAI or Google.

> [!WARNING]
> The server has no login. Don't open it to the internet as it is: strangers would play on your account.

## Change the screen

**The look and the controls are yours to change.** The engine keeps the story and speaks plain HTTP. A screen is only a web page, so you can replace all of it: the layout, the lettering, how a turn is read and how you answer. Here is one moment of one saved story in three of the screens that come with the project:

<table>
<tr>
<td width="33%"><a href="docs/media/screen-default.webp"><img src="docs/media/screen-default.webp" width="100%" alt="The bundled screen: dark, with a color portrait of a shouting soldier and his words set like a novel"></a></td>
<td width="33%"><a href="docs/media/screen-visual-novel.webp"><img src="docs/media/screen-visual-novel.webp" width="100%" alt="The visual novel screen: the same soldier fills the window, with the same words in a dialogue box"></a></td>
<td width="33%"><a href="docs/media/screen-manga.webp"><img src="docs/media/screen-manga.webp" width="100%" alt="The manga screen: white paper with black panels, where the same soldier shouts the same words in a speech bubble"></a></td>
</tr>
<tr>
<td align="center"><b>The bundled screen</b><br>reads like a novel</td>
<td align="center"><b>Visual novel</b><br>one line at a time</td>
<td align="center"><b>Manga</b><br>one turn, one page</td>
</tr>
</table>

In the manga screen each turn becomes a page of a comic. The length of the words decides the panels, sounds turn into lettering, and a filter turns the color pictures of any story into ink and screentone:

<p align="center"><img src="docs/media/manga.webp" width="760" alt="The upper part of a manga page: the player grabs a halberd, the soldier looks aside, a panel with the sound CRUNCH, and two men shouting in speech bubbles"></p>

Play them:

```sh
UI=examples/manga ./storyajar
UI=examples/visual-novel ./storyajar
```

You can switch in the middle of a story, because the engine saves it and not the screen. Stop the engine and start it with another `UI`. The bundled screen and the manga list your saved stories. For the visual novel, add `#` and the id of the story to the address.

Each screen is one HTML file with no libraries: [the manga](examples/manga/index.html) is about 400 lines, [the visual novel](examples/visual-novel/index.html) about 140, and the smallest, [examples/mini-ui](examples/mini-ui/index.html), 37. Copy one, or build your own with React, Vue or anything else that makes a web page. [API.md](docs/API.md) has every address, and the bundled screen uses nothing beyond it.

## Stories in the box

<table>
<tr>
<td width="50%" valign="top"><img src="worlds/duke-ransom/art/~cover.webp" width="100%" alt="A serf looks down at a duke pinned under a horse at sunset, while riders with torches approach"><br><b>My Captive Was the Grand Duke</b><br>English, 中文, 한국어, 日本語<br>You wake up as a serf, and a rebel duke surrenders to you. Where it happens and what follows change every time you start: twelve openings, seven big stories, 64 main characters, no fixed job.</td>
<td width="50%" valign="top"><img src="worlds/only-my-ai/art/~cover.webp" width="100%" alt="A small glowing green creature waves from a laptop at a young developer, while five people crowd around the desk at night"><br><b>The Rookie with the Only AI</b><br>English, 中文, 한국어, 日本語<br>AI exists only in films, until one walks out of the screen on your first day as a developer, and only you can see it. Where you start and what shakes the world that year change with every new story.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="worlds/five-proposals/art/~cover.webp" width="100%" alt="A figure in a black mourning veil holds a white egg while five hands reach in with a key, a flower, a card and two letters"><br><b>Five Proposals at My Husband's Funeral</b><br>English, 中文, 한국어, 日本語<br>Your husband is dead, you never saw his face, and five people propose before the coffin is shut. Every one of them wants something. Sign the register, or take the carriage and live your own life.</td>
<td width="50%" valign="top"><img src="worlds/paper-director/art/~cover.webp" width="100%" alt="A rain-soaked woman and a smiling lawyer lean over a desk with papers just before midnight, and your hand holds the pen"><br><b>The $19-an-Hour Director</b><br>English, 中文, 한국어, 日本語<br>You sold your signature forty times to make rent, and now you sit on the boards of forty companies. It's 11:12 on Friday night, and a $600 million building needs your name before midnight.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="worlds/wrong-umbrella/art/~cover.webp" width="100%" alt="In the rain, a grinning giant throws a bandaged fist at you while you hold a red umbrella with a duck-head handle, and a store clerk works out the damage on a calculator"><br><b>I Grabbed the Wrong Umbrella and Now Everyone Wants to Fight Me</b><br>English, 中文, 한국어, 日本語<br>In this rainy port city, rumors come true at night, and the biggest one is stuck to the umbrella you took by mistake. Read the wording to win, make a friend instead, or catch the first train out. Drawn like a Japanese TV anime.</td>
<td width="50%" valign="top"><img src="worlds/letters/art/~cover.webp" width="100%" alt="Two women read letters by lamplight in a small post office while it rains"><br><b>Letters from No One</b><br>English<br>A small island where letters arrive with no sender. People hold beliefs, lie, and change their minds only for a reason.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="worlds/harbor/art/~cover.webp" width="100%" alt="Two people with a lantern on stone steps under falling ash"><br><b>Ashmouth</b><br>English<br>Survive in a port under falling ash. What is close to impossible stays hard, however strong you get.</td>
<td width="50%" valign="top"><img src="worlds/coliseum/art/~cover.webp" width="100%" alt="An old master leans into the registration booth of a tournament"><br><b>The Cloud Gate Tournament</b><br>English<br>A martial arts tournament where you write your own power, however silly, and it is true.</td>
</tr>
</table>

Each story opens with a page about its people and its first scene:

<img src="docs/media/story.webp" width="100%" alt="The introduction page of My Captive Was the Grand Duke, with its cover, tags, a Start button, a summary and tips on how to enjoy it">

Six more worlds in Korean are in `examples/ko`. Play them with `ROOT=examples/ko UI=ui ./storyajar`.

## The goal: one platform for stories

One platform where people publish stories and other people play them. The platform provides the stories. You bring the engine, the model you like and the screen you like.

**It is open at [storyajar.com](https://storyajar.com).** This repository is the engine it stands on.

- **Find a story.** [Browse](https://storyajar.com/stories) by language or tag, and sort by new, likes or stars. The pages have no spoilers.
- **Add it.** The story's page opens your running engine, which shows what the story is and asks before it adds anything. You don't need an account. Or use its address:

  ```sh
  ./storyajar import https://storyajar.com/stories/<id>
  ```

- **Publish your own.** Export it and [upload the zip](https://storyajar.com/publish):

  ```sh
  ./storyajar export letters
  ```

- **Star and like.** A star keeps a story on your own shelf. A like says you enjoyed it.

You can still hand someone the zip yourself, and `import letters.zip` adds it. The stories in the box come with this repository. Every story you add or make goes into `worlds/` too, where git ignores it, so it never ends up in a commit by accident. A world file holds its secrets, so whoever opens the zip can read them.

Still to build: screens you can share the way you share a story. The guides are at [storyajar.com/docs](https://storyajar.com/docs/).

## Extend it

| You want to | You write | Read |
|---|---|---|
| make your own screen | anything that speaks HTTP | [API.md](docs/API.md) |
| show how people see the player, turn by turn | one file, [relation-graph.js](examples/relationships/relation-graph.js), and one HTML tag you hand the session to | [examples/relationships](examples/relationships/README.md) |
| use another model, or a different one per job | a few lines of `chat.toml`, or a command in any language like [examples/adapter.py](examples/adapter.py) | [ADAPTERS.md](docs/ADAPTERS.md) |
| draw portraits, places and scenes | nothing for Codex, Higgsfield or a running ComfyUI, a key for Comfy Router, Gemini, fal, Replicate or Stability AI, a few lines of `chat.toml` for others, or a command that turns JSON into an image like [examples/comfyui.py](examples/comfyui.py) | [IMAGES.md](docs/IMAGES.md) |
| store sessions elsewhere | the Rust trait `Storage` | [ADAPTERS.md](docs/ADAPTERS.md) |
| make a world | a text file and `storyajar make`, or JSON by hand | [WORLDS.md](docs/WORLDS.md) |
| make a genre | `rules.play` in the world: pace, choices, what can fail, what counts, whether events wait. Write only what differs | [WORLDS.md](docs/WORLDS.md#making-your-own-genre) |
| translate a story | `world.<language>.json` next to the original | [WORLDS.md](docs/WORLDS.md#one-story-in-several-languages) |
| add a language | a copy of the folder `src/prompts/en` | [WORLDS.md](docs/WORLDS.md#languages) |

## Test it

```sh
cargo test
./storyajar eval letters
```

The first checks the rules and calls no model. In the second, a real model plays the world and is graded.

[CONTRIBUTING.md](CONTRIBUTING.md) says how to send a change, [SECURITY.md](SECURITY.md) how to report a hole.

## Status

Early. Single player only. Most error messages are English only.

## Made with AI

The code and the stories were written with Claude, and the pictures were drawn by image models.
One person decides what it should be and what goes in.

## License

[AGPL-3.0](LICENSE), for the code, the stories and the pictures in this repository. You may use, change and share them, also for money. If you share a changed version, or let people use one over a network, give them its source under the same license.
