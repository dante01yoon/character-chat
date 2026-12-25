# Server API

The bundled screen in `ui/` uses only what is on this page, so a screen of your own can do everything it does.

## Starting the server

```sh
cargo build --release
./target/release/character-chat      # http://127.0.0.1:4317
```

Run it in the project folder, or point `ROOT` at a folder that holds `worlds`. Below, `character-chat` means this binary.

| Variable | Meaning | Default |
|---|---|---|
| `MODEL` | Model name. `codex` or `codex:name` uses your ChatGPT subscription | `claude-opus-5-6` |
| `MODEL_URL` | An OpenAI-style address. If set, it is used instead of Claude | none |
| `MODEL_KEY` | The key for that address | none |
| `BUDGET` | How many letters of past conversation to send. Lower it for small models | `120000` |
| `IMAGE` | `codex` draws portraits with your ChatGPT subscription | none |
| `IMAGE_COMMAND` | A command that draws portraits. See [IMAGES.md](IMAGES.md) | none |
| `CONFIG` | The file that lists models. See [ADAPTERS.md](ADAPTERS.md) | `chat.toml` if it exists |
| `ROOT` | The folder with `worlds`, `sessions` and `ui` | current folder |
| `PORT` | Port | `4317` |
| `UI` | The folder of your own screen | `ROOT/ui` |
| `ORIGINS` | Other origins allowed to call the server, separated by commas | none |
| `HOSTS` | Other host names that point at this server, separated by commas | none |

## Plugging in your own screen

- **The easy way.** Make a folder with an `index.html` and start with `UI=folder character-chat`. Try it: `UI=examples/mini-ui character-chat`.
- **With a separate dev server.** Start with `ORIGINS=http://localhost:5173 character-chat`.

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

Put text from models and worlds on the page with `textContent`, never as HTML. The world may come from a stranger.

## Addresses

| Request | What it does |
|---|---|
| `GET /api/worlds` | The worlds. A broken one says why in `errors`. `art` counts its pictures |
| `GET /api/worlds/:id/art/:character` | A portrait, or 404 |
| `POST /api/worlds/:id/art` | Draws missing portraits. Streams one JSON per line. See [IMAGES.md](IMAGES.md) |
| `GET /api/models` | Text models to choose from now, `{ id, name, group }`. The first is the default |
| `GET /api/sessions` | Saved stories |
| `POST /api/sessions` | A new story. Returns the session |
| `GET /api/sessions/:id` | A session |
| `POST /api/sessions/:id/say` | Say or do something. Streams one JSON per line |
| `GET /api/sessions/:id/curtain` | Behind the curtain. **Spoilers** |

A failure returns `{ "error": "reason" }`. The body of every `POST` must be `application/json`.

### A new story

| To | Send |
|---|---|
| enter as yourself | `{ "world": "letters" }` |
| enter as a character | `{ "world": "letters", "as": "jay" }` |
| call characters to you | `{ "world": "letters", "with": ["moonsun"], "scene": "My kitchen. Two in the morning." }` |

Character ids are in `GET /api/worlds`. `as` and `with` can be combined.

A world with adventure rules has a `rules` that isn't `null`, and takes two more fields:

| Field | When | Send |
|---|---|---|
| `points` | `rules.points` is above 0 | Points to spread over the stats, `{ "quickness": 4, "nerve": 2 }`. More than `rules.points` in total is a 400 |
| `me` | `rules.hero` is set | Who you are and what you can do, up to 1,500 letters. Whatever power you write becomes true in this world |

### A session

| Field | Meaning |
|---|---|
| `id`, `title`, `opening`, `place` | |
| `present` | Characters who are here, `{ id, name, portrait }` |
| `me` | The character you play, or `null` |
| `found` | Facts you have found, `{ id, text }` |
| `choices` | Things you could do now. Send the text back as it is |
| `ended` | Whether the story has ended |
| `cast` | Names and portraits. In an adventure the narrator writes several people into one text; a line shaped `Name \| "words"` belongs to that person |
| `sheet` | Adventure only, otherwise `null`: `clock`, `spot`, `body`, `bodyMax`, `money`, `stats`, `items`, `marks` (condition), `goals`, `ties` (how people see you). If `bodyMax` is 0 or `money` is `null`, this world doesn't count it |
| `turns[]` | `{ player, lines, clock, ruling, changes }` |
| `turns[].lines[]` | `{ speaker, name, text, portrait, fact? }`. `speaker` `null` is narration. With `fact` it is a newly found fact. A line in parentheses is a gesture |
| `turns[].ruling` | What the dice decided: `stat`, `difficulty` (`easy` `normal` `hard` `reckless`), `tier` (`great` `success` `cost` `fail`) |
| `turns[].changes` | What changed that turn, ready to show |

### Saying something

Send `{ "text": "...", "after": 3, "model": "..." }`. `model` is an `id` from `GET /api/models` and may change every turn; leave it out for the default. `after` is the number of turns to keep; leave it out to add at the end. To rewind and say something else, send a smaller number. The later turns disappear only once the new answer has succeeded.

| `type` | Meaning |
|---|---|
| `thinking` | Received |
| `found` | `facts` found by looking |
| `ruling` | What the dice decided. `stat`, `difficulty`, `tier` |
| `speaker` | This character speaks next. `speaker`, `name`, `portrait` |
| `text` | A piece of their words, `text` |
| `done` | Saved. `session` is what was saved. `rest` is what was left over because the listeners change; put it back in the input box |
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
