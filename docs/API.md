# Server API

The bundled screen in `ui/` uses only what is on this page, so a screen of your own can do everything it does. The guides for players and makers are at <https://storyajar.com/docs/>.

## Starting the server

```sh
./storyajar
```

It answers at `http://127.0.0.1:4317`.

[The README](../README.md#start-playing) says how to get it. Below, `storyajar` means this program. It uses the folder it is in if that holds `worlds`, and otherwise the folder you run it in. `ROOT` names another.

| Variable | Meaning | Default |
|---|---|---|
| `MODEL` | Model name. `codex` or `codex:name` uses your ChatGPT subscription, and `antigravity`, `copilot`, `kimi` or `opencode`, with or without `:name`, that app | `claude-opus-5-6` |
| `MODEL_URL` | An OpenAI-style address. If set, it is used instead of Claude | none |
| `MODEL_KEY` | The key for that address | none |
| `BUDGET` | How many letters of past conversation to send. Lower it for small models | `120000` |
| `IMAGE` | What draws: `codex`, `comfy`, `higgsfield:<model>`, a service (`comfy-router`, `gemini`, `fal`, `replicate`, `stability`) or a command. See [IMAGES.md](IMAGES.md) | none |
| `IMAGE_COMMAND` | A command that draws, before `IMAGE` | none |
| `IMAGE_URL`, `IMAGE_MODEL`, `IMAGE_KEY` | A server with OpenAI's image API, its model and key | none |
| `COMFY_URL` | Where ComfyUI is | `http://127.0.0.1:8188` |
| `COMFY_WORKFLOW`, `COMFY_EDIT` | Exported workflows, the second for scenes with known faces | Z-Image Turbo, none |
| `COMFY_API_KEY` | The key for Comfy. With it, Comfy Router and Comfy Cloud are among the choices on screen | none |
| `GEMINI_API_KEY`, `FAL_KEY`, `REPLICATE_API_TOKEN`, `STABILITY_API_KEY` | The keys of other services that draw. Each puts its service among the choices on screen | none |
| `CONFIG` | The file that lists models. See [ADAPTERS.md](ADAPTERS.md) | `chat.toml` if it exists |
| `ROOT` | The folder with `worlds`, `sessions` and `ui` | the program's own folder, or the current one |
| `PORT` | Port | `4317` |
| `UI` | The folder of your own screen | `ROOT/ui` |
| `ORIGINS` | Other origins allowed to call the server, separated by commas | none |
| `HOSTS` | Other host names that point at this server, separated by commas | none |
| `STORIES` | Where shared stories come from. Another host must use `https://`; only this computer may use `http://` | `https://storyajar.com` |

## Plugging in your own screen

- **The easy way.** Make a folder with an `index.html` and start with `UI=folder storyajar`. Try it: `UI=examples/mini-ui storyajar`.
- **To start from.** `examples/mini-ui` is the smallest screen, `examples/visual-novel` shows one line at a time, and `examples/manga` lays each turn out as a page of a comic, with a form for a new story and a page for `sheet`.
- **With a framework.** React, Vue, Svelte and the like work once built: `UI=my-app/dist storyajar`. Folders inside are served too. File names may hold only English letters, digits, `.`, `_` and `-`.
- **With a separate dev server.** Start with `ORIGINS=http://localhost:5173 storyajar`.

```js
const post = (path, body) => fetch("/api/" + path, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
const session = await (await post("sessions", { world: "letters", as: "jay" })).json();
const res = await post(`sessions/${session.id}/say`, { text: "Morning, Moonsun. Anything for me?" });
let rest = "";
for await (const piece of res.body.pipeThrough(new TextDecoderStream())) {
  const rows = (rest + piece).split("\n");
  rest = rows.pop();
  for (const row of rows) console.log(JSON.parse(row));
}
```

Only the engine's own pages and those in `ORIGINS` may show a screen in a frame. A screen served by the engine can load only its own files, so put fonts and libraries in the folder instead of linking to other sites. The engine keeps everything that has to last, so a screen can be reloaded or swapped in the middle of a story: ask for the session again, and if it has `answering`, read `live`.

To draw how people see the player, turn by turn, use the component in [examples/relationships](../examples/relationships/README.md).

Put text from models and worlds on the page with `textContent`, never as HTML. The world may come from a stranger.

## Addresses

| Request | What it does |
|---|---|
| `GET /api/worlds` | The worlds. With `?lang=zh`, each one in that language if it has such an edition, otherwise the original. `lang` says which language you got. `places` has their ids and names. A broken one says why in `errors`. `art` counts its pictures |
| `GET /api/worlds/:id/template` | The world and its pictures as one zip. **Spoilers** |
| `POST /api/worlds` | Adds a template. The body is the zip, with `content-type: application/zip`. Returns `{ id, title, session }`. `session` is the id of the story that came with it, or `null` |
| `GET /api/stories/:from` | What a shared story is, before you add it: `{ id, title, about, author: { name }, license, size }`, with `size` in bytes. `:from` is its id, or its whole address passed through `encodeURIComponent`. Adds nothing |
| `POST /api/worlds` with `{ "from": "https://storyajar.com/stories/<id>" }` | Gets that story and adds it. Returns the same as the zip does |
| `GET /api/sessions/:id/template` | The same zip with this story in it, conversation and all |
| `GET /api/worlds/:id/art/:character` | A portrait, or 404 |
| `GET /api/images` | What can draw, and who pays. See [IMAGES.md](IMAGES.md#addresses) for this and the next three |
| `POST` and `DELETE /api/worlds/:id/art` | Draws missing portraits and places, streaming one JSON per line, and stops |
| `GET`, `POST` and `DELETE /api/sessions/:id/art` | The pictures of scenes: which there are, draw one, stop |
| `POST /api/sessions/:id/fill` | Draws what is missing on the way |
| `GET /api/sessions/:id/live` | The answer being made, from its beginning and then as it comes, in the same rows as `say`. 404 if there is none. Use it after a reload: `GET /api/sessions/:id` has `answering` (`{ text, after, key }`) while one is being made |
| `GET /api/ready` | Whether a model could answer: `{ problem, models }`. `problem` is a sentence that says what is missing and how to fix it, in the language of `?lang=ko`, or `null` if nothing is known to be wrong. `models` is the page about other models. `?model=` takes an id from `GET /api/models`. It calls no model |
| `GET /api/models` | Text models to choose from now, `{ id, name, group, efforts, more }`. The first is the default. `more` is true for those beyond the first eight of a group, which a short menu can leave out |
| `GET /api/connections` | Everything that could write here, ready or not: `{ id, name, kind, pays, state, problem, models }`. `kind` is `app`, `key` or `local`, and `pays` is as in `GET /api/images`. `state` is `ready`, `missing`, `signed_out`, `no_key`, `refused`, `unreachable`, `old` or `odd`. `problem` says what to do, in the language of `?lang=ko`, or is `null`. `?again=1` looks again instead of answering from memory. It calls no model and never holds a key. Another website can't ask |
| `GET /api/sessions` | Saved stories. `world` is the id of the world each one began in |
| `POST /api/sessions` | A new story. Returns the session |
| `GET /api/sessions/:id` | A session |
| `DELETE /api/sessions/:id` | Takes a story off the list. 409 while it is being answered. The file and its pictures are moved to `sessions/removed`; move them back to play it again |
| `POST /api/sessions/:id/say` | Say or do something. Streams one JSON per line |
| `GET /api/sessions/:id/curtain` | Behind the curtain. **Spoilers** |

A failure returns `{ "error": "reason" }`. Apart from a template, the body of every `POST` must be `application/json`.

### A shared story

`/#get=<id>` opens the bundled screen on what a story is, with a button that adds it. If your screen handles the same address, the links on storyajar.com work with it too. Ask before you add: anyone can make such a link.

The engine takes only the id from the address you send and calls `STORIES` itself. It follows no redirects, stops at the published size (300 MB at most), and adds nothing unless the SHA-256 matches. Then the zip goes through the same checks as a file.

| Status | Why |
|---|---|
| 400 | It isn't the address of a story on `STORIES`, or the zip isn't a sound template |
| 404 | There is no such story |
| 502 | `STORIES` couldn't be reached, or what it sent isn't what was published |

### A new story

| To | Send |
|---|---|
| enter as yourself | `{ "world": "letters" }` |
| enter as a character | `{ "world": "letters", "as": "jay" }` |
| call characters to you | `{ "world": "letters", "with": ["moonsun"], "scene": "My kitchen. Two in the morning." }` |

Character ids are in `GET /api/worlds`. `as` and `with` can be combined. Add `"lang": "zh"` to any of these to play the edition in that language. Without one, the story opens in the original language. Ids are the same in every edition, except those of stats, which are words on the screen.

A world with adventure rules has a `rules` that isn't `null`, and takes two more fields:

| Field | When | Send |
|---|---|---|
| `points` | `rules.points` is above 0 | Points to spread over the stats, `{ "quickness": 4, "nerve": 2 }`. More than `rules.points` in total is a 400 |
| `me` | `rules.hero` is set | Who you are and what you can do, up to 1,500 letters. Whatever power you write becomes true in this world |

### A session

| Field | Meaning |
|---|---|
| `id`, `title`, `opening`, `place` | |
| `lang` | The language of the story: `en`, `ko`, `zh` or `ja` |
| `present` | Characters who are here, `{ id, name, portrait }` |
| `me` | The character you play, or `null` |
| `found` | Facts you have found, `{ id, text }` |
| `choices` | Things you could do now. Send the text back as it is |
| `ended` | Whether the story has ended |
| `cast` | Names, portraits and `moods` (expression → picture). In an adventure the narrator writes several people into one text; a line shaped `Name \| "words"` or `Name(mood) \| "words"` belongs to that person |
| `extras` | Name → picture for people who are not in the world file, from `art/@<name>.png`. Use it when the name before the bar contains that name |
| `cover` | A picture for the whole world, or `null` |
| `act` | Where the story line stands, `{ n, of, title }`, or `null` |
| `over` | `true` once the last act has ended in a world with `rules.play.ends`. The player can still go on. In any other world the last act is only a knot, a new act opens right behind it, and this stays `false` |
| `crisis` | An emergency going on now, `{ title, left, of }`. `left` is how many turns remain |
| `art` | What is being drawn for this story, `{ scene, fill }`. See [IMAGES.md](IMAGES.md#the-pictures-of-a-story) |
| `sheet` | Adventure only, otherwise `null`: `clock`, `spot`, `body`, `bodyMax`, `money`, `stats`, `items`, `gauges` (`{ id, now, max, moves, text }`: `moves` is `true` if it rises and falls with events, `text` says what the number is), `traits` and `skills` (`{ name, text }`), `marks` (condition), `goals`, `ties` (`{ who, text, bond }`: how each person sees you now, and what the two of you are to each other). If `bodyMax` is 0 or `money` is `null`, this world doesn't count it |
| `turns[]` | `{ player, lines, clock, ruling, growth, changes, ties, present, notices }` |
| `turns[].lines[]` | `{ speaker, name, text, portrait, fact? }`. `speaker` `null` is narration. With `fact` it is a newly found fact. In narration, a line such as `Name(expression) \| (what they do) "What they say"` is somebody speaking. Parentheses in speech, at the start, in the middle or at the end, hold what the speaker does. Right after a letter, as in `Orly(ORY)`, they are part of the words. A line in parentheses is a gesture |
| `turns[].ruling` | What the dice decided: `stat`, `difficulty` (`easy` `normal` `hard` `reckless`), `tier` (`great` `success` `cost` `fail`) |
| `turns[].growth` | Abilities, limits, ranks, skills and values that rise and fall, whenever they changed, each with what made it happen, ready to show |
| `turns[].changes` | Everything else that changed that turn, ready to show |
| `turns[].key` | The `key` the message was sent with, or an empty string |
| `turns[].ties` | Adventure only, otherwise empty: entries that are new or changed after that turn, in `bond`, in `text` or in both, `{ who, text, bond }` as in `sheet.ties`. Both values are the ones that hold after the turn, so the one before is in an earlier turn. Empty in `done` for the newest turn, because the answer hasn't been reread yet |
| `turns[].present` | The characters who were there during that turn, also those who left in it, `{ id, name, portrait }`. `who` in `ties` is the name as the story wrote it. It may be someone who isn't in the world file, or a longer form of a name here, such as "Jacques Ferrand" for "Jacques" |
| `turns[].notices` | Adventure only, otherwise empty. What the code counted that turn, each to show where it happened: `{ kind, label, text, why?, line, after }`. `kind` is `act`, `ruling`, `crisis`, `growth`, `gauge`, `skill`, `body`, `money`, `item`, `loss`, `mark`, `goal`, `done`, `ended` (a goal dropped or replaced) or `tie`. `line` is the index in `lines` and `after` the paragraph in it, both from 0 and counting only paragraphs that aren't blank. Both are `null` when nobody could tell where. They arrive with the last `session` of the turn. Says the same things as `ruling`, `growth`, `changes` and `crisis`, so show one or the other |
| `turns[].scene` | A picture of the event that happened on that turn, or of the place, on the turn the player arrives there |
| `turns[].picture` | The picture the player had drawn of this turn, or `null` |
| `turns[].act` | `{ n, title }` on the turn a new act opens |
| `turns[].over` | `true` on the turn `over` became `true` |
| `turns[].crisis` | `{ title, how }`, where `how` is `began`, `met` or `lost` |

### Saying something

Send `{ "text": "...", "after": 3, "model": "..." }`. `model` is an `id` from `GET /api/models` and may change every turn; leave it out for the default. `effort` is one of the `efforts` of that model; leave it out for the usual one. `length` is `short`, `normal` or `long` and may change every turn; leave it out to keep the length the story sets (`rules.play.tell`, or the default). `after` is the number of turns to keep; leave it out to add at the end. To rewind and say something else, send a smaller number. The later turns disappear only once the new answer has succeeded. `of` is the number of turns you see; if the story has more or fewer by now, because it went on in another window, the answer is 409 and nothing is lost. `key` is any string of up to 64 letters that you make up for this message; the turn it becomes has it as `turns[].key`. Keep the message until you see its key there: `answering` gone and no such turn means it got no answer, and a turn whose `player` is shorter than what you sent took only the front of it, so give the player the rest back.

| `type` | Meaning |
|---|---|
| `thinking` | Received |
| `found` | `facts` found by looking |
| `ruling` | What the dice decided, known seconds before the first words. `stat`, `difficulty`, `tier`, and `notice` with the same in words: `{ kind, label, text }` |
| `scene` | A picture to show above the answer, `scene`. Comes before the words, and only if there is a picture |
| `speaker` | This character speaks next. `speaker`, `name`, `portrait` |
| `text` | A piece of their words, `text` |
| `done` | Saved. `session` is what was saved. `rest` is what was left over because the listeners change; put it back in the input box. Always empty in an adventure |
| `session` | A few seconds later: the session again, with `found`, `present` and `choices` updated after rereading the answer |
| `error` | Failed, and nothing was saved. `message` is the reason, `text` what you sent |

A real turn, shortened:

```
{"type":"thinking"}
{"type":"found","facts":[{"id":"two-days-early","text":"According to the ledger from nineteen years ago, the letters stopped two days before the day Moonsun asked who sent them."}]}
{"type":"speaker","speaker":"moonsun","name":"Moonsun","portrait":null}
{"type":"text","text":"Two days before."}
{"type":"done","rest":"","session":{ ... }}
{"type":"session","session":{ ... }}
```

Put actions in parentheses: `(I open the door)`. The narrator then shows the result first. `(I open the door) Who's there?` is both.

When the player leaves the stage for good or asks to end, an ending is written and `ended` becomes `true`. Going back continues the story.

You don't have to wait for the last `session` before sending the next message. Sending while an answer is still being written returns 409.
