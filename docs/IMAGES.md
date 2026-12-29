# Pictures

Pictures are optional, and text never waits for one. The engine finds files, or draws with the image model you connected. Portraits and places are drawn once and reused in every story of that world. A single scene belongs to the story it was drawn in.

## Ways to have them

1. **Put files there.** Name them after the character id, in `worlds/<world>/art/`. Where they come from doesn't matter.
2. **Connect something that draws**, from the table below. Codex, the Higgsfield CLI and a running ComfyUI are found without any setting.

| What draws | Start with | Who pays | Keeps a face |
|---|---|---|---|
| Codex, with a ChatGPT subscription | `IMAGE=codex` | the limits of your plan | yes |
| ComfyUI on your computer | `IMAGE=comfy`, and `COMFY_URL` if it isn't at `http://127.0.0.1:8188` | nobody | with an `edit` workflow |
| Comfy Router, with a Comfy key. Credits are enough, no subscription | `IMAGE=comfy-router COMFY_API_KEY=...` | credits there, per picture | yes |
| Comfy Cloud, which runs workflows and needs a subscription | `IMAGE=comfy COMFY_URL=https://cloud.comfy.org COMFY_API_KEY=...` | credits there | with an `edit` workflow |
| Google Gemini | `IMAGE=gemini GEMINI_API_KEY=...` | the owner of the key, per picture | yes |
| fal | `IMAGE=fal FAL_KEY=...` | the owner of the key, per picture | yes |
| Replicate | `IMAGE=replicate REPLICATE_API_TOKEN=...` | the owner of the key, per picture | yes |
| Stability AI | `IMAGE=stability STABILITY_API_KEY=...` | the owner of the key, per picture | no |
| Any other service with an API | [a few lines of `chat.toml`](#a-service-of-your-own) | the owner of the key | if the lines say where the portraits go |
| The Higgsfield CLI, signed in | `IMAGE=higgsfield:<model>` | credits there | with `references = true`, if the model takes pictures |
| A server with OpenAI's image API | `IMAGE_URL=https://api.openai.com/v1 IMAGE_MODEL=<model> IMAGE_KEY=...` | the owner of the key, per picture | at `api.openai.com`, elsewhere with `references = true` |
| Your own command | `IMAGE_COMMAND="python3 my-image.py"` | unknown to the engine | with `references = true` |

With one of these keys in the environment, or kept by `storyajar connect`, its service is also on the list on screen. Nothing is drawn and nothing is spent until the player picks it and asks for a picture.

Claude can't draw, so let Claude write and another model draw. `IMAGE_COMMAND` wins over `IMAGE`, then `IMAGE_URL`, then `chat.toml`. All of it can be written in `chat.toml`, with several to choose from on screen:

```toml
[image]                                  # draws unless the player picks another
comfy = "http://127.0.0.1:8188"
workflow = "my-workflow.json"            # next to this file. Without one, Z-Image Turbo
edit = "my-edit-workflow.json"           # for scenes with people who have a portrait

[images."gpt-image"]
url = "https://api.openai.com/v1"
model = "<model>"
quality = "low"
key_env = "MY_KEY"                       # the environment variable that holds the key
price = 0.02                             # dollars per picture, to show before drawing. Yours to keep right

[images."Comfy Cloud"]
comfy = "https://cloud.comfy.org"
key_env = "COMFY_API_KEY"

[images."My script"]
command = "python3 my-image.py"
references = true
```

`image = "gemini"` and the other names above work in this file too. For another model, add it: `gemini:gemini-3.1-flash-lite-image`, `comfy-router:byteplus/seedream-5-0-flash-260915`. It has to take the same request as the one it replaces, so look at [`src/recipes.toml`](../src/recipes.toml) first. A command of your own that has one of these names goes in `IMAGE_COMMAND`.

Exactly one of `codex = true`, `comfy`, `higgsfield`, `url` and `command` per entry. A mistake here stops the server when it starts, not in the middle of a story. The old `image = "codex"` and `image = "python3 my-image.py"` still work. `storyajar doctor --image` draws one picture with the first of them.

Nothing is ever sent twice by itself, because a request that failed may have been paid for. The one exception is a service that knows a request by its mark, `%once%` below: Comfy Router draws and charges once for each mark, so a picture lost on the way is asked for again with the same one. When a drawing is stopped, the engine cancels the job at ComfyUI. Elsewhere a picture already sent may still cost.

### What has been tried

| Connection | Tried with |
|---|---|
| Codex | the real thing |
| Comfy Router | The engine itself only against a stand-in, never with a real key. The requests it made were sent to the real Router by hand, with the portrait as a web address instead of a `data:` address, and all seven came back as pictures. So did an eighth, a scene whose text was shortened by hand |
| Gemini, fal, Replicate, Stability AI | stand-ins only, written from their documentation in December 2026 |

If one of them refuses, the screen shows its reason. Please open an issue with it.

### Comfy Router

It draws with Seedream 5.5 (`byteplus/seedream-5-5-261028`) unless you name another model. Two models were compared on 2026-12-29 with the same three requests: a portrait, a place, and a scene with that portrait.

| | Seedream 5.5 | Seedream 5.0 Flash |
|---|---|---|
| Seconds for the portrait, the place, the scene | 20, 16, 19 | 8, 23, 11 |
| Charged | $0.020, and $0.028 with a portrait | $0.018 |
| The face, hairpin and clothes of the portrait in the scene | kept | kept |
| What the text says | closer: the four stools, the stripes | three stools, marks like writing on a notebook |

Each was drawn once, so the seconds are only a rough idea. Seedream 5.5 is the default because it followed the text better for almost the same price. For the faster portraits and scenes, use `IMAGE=comfy-router:byteplus/seedream-5-0-flash-260915`. The engine asks for JPEG: the place took 0.4 MB that way and 2.6 MB as PNG. Neither gets everything right: both put stools outside that belong inside, and Seedream 5.5 drew one of its two scenes from the side instead of through the eyes of the player.

The screen shows the price of a picture before anything is drawn. It comes from Router, which is asked what a scene with one portrait would cost, with no text of the story in the question. The final charge is Comfy's to make.

If you have credits but no subscription, a workflow on Comfy Cloud is refused and the screen says to choose Comfy Router.

### A service of your own

Most services take one request and answer with a picture, and differ only in names. So a service is written down, not programmed. This is one of those in the box, as you would write it in `chat.toml`:

```toml
[images."My service"]
url = "https://fal.run/%model%"
edit = "https://fal.run/%model%/edit"    # used instead when there are portraits to keep
model = "fal-ai/flux-2"
key_env = "FAL_KEY"
headers = { Authorization = "Key %key%" }
image = "images.0.url"
price = 0.02

[images."My service".body]
prompt = "%prompt%"
image_size = { width = "%width%", height = "%height%" }
image_urls = ["%reference%"]
```

| Field | Meaning |
|---|---|
| `url` | Where to send it. `https` only, except on this computer |
| `edit` | Another address on the same server, for pictures with portraits |
| `headers` | With `%key%` where the key goes. If none has it, the key goes as `Authorization: Bearer` |
| `body` | What to send. Its presence is what makes this a service of your own instead of OpenAI's shape |
| `form` | `true` sends the body as a form (`multipart/form-data`) instead of JSON |
| `image` | Where the picture is in the answer: names and numbers with dots between, `*` for any item of a list. An address, a `data:` address or base64 may stand there. Without `image`, the answer itself is the picture |
| `poll` | Where the answer has the address to ask again at, if the picture isn't ready yet. It must be on the same server |
| `price` | Dollars per picture, to show before drawing |

| Mark | Becomes |
|---|---|
| `%prompt%` | The description of the picture |
| `%width%`, `%height%` | A number if it stands alone, otherwise part of the text: `"%width%x%height%"` |
| `%aspect%` | `3:2`, or `1:1` for a portrait |
| `%reference%` | A portrait as a `data:` address. In a list, the item is repeated for each one. Without portraits it is left out |
| `%reference_base64%`, `%reference_type%` | The same portrait as bare base64, and its type, such as `image/png` |
| `%model%` | `model`, in the addresses only |
| `%key%`, `%once%` | In headers only: the key, and a new mark for each picture. Use `%once%` only if the service promises not to draw twice for the same one |

The key goes to the server in `url` and nowhere else: redirects aren't followed, and the key doesn't go to the address of the finished picture. It won't do for a service where a portrait has to be uploaded first, the picture is asked for on another host, or the request has to be signed. Use a [command](#a-drawing-command) for those.

### A workflow of your own

In ComfyUI, write `%prompt%` where the description of the picture goes and use **File > Export (API)**. The engine fills in the prompt, a new seed, and the size of an empty picture. Any other node gets the size where its `width` is `"%width%"` and its `height` `"%height%"`.

An `edit` workflow also has one or more Load Image nodes titled `%reference%`. The portraits go there in order. If there are more nodes than people, the last portrait is repeated. The engine doesn't check that the models of a workflow are installed; ComfyUI says so when it draws.

## In the world file

| Field | Meaning |
|---|---|
| `characters[].look` | What a stranger would see. Without it the engine won't draw this character |
| `places[].sight` | What a stranger would see there. Without it the engine won't draw this place |
| `art.style` | The style of the whole world. Each portrait is drawn on its own, so a loose word like "watercolour" gives every character a different style. Name the medium, the line, the colours and how simply faces are drawn |

All three go straight to the image model, so keep secrets out of them. Places are drawn from the original edition.

## Files

```
worlds/letters/
  world.json
  art/
    moonsun.png
    jay.webp
    made.json
```

- `<character id>.<extension>`, PNG, JPEG or WebP, at most 10 MB. SVG is refused because it can carry code. The first bytes decide the type, not the extension.
- `<character id>~<mood>.<extension>` is an expression. List the moods in `characters[].moods`, and the narrator picks one when it fits.
- `~<place id>.<extension>` is shown when the player arrives there, and `~cover` at the start and in the list of worlds. The engine draws portraits and places. Expressions, covers and events you put there yourself.
- `~<event id>.<extension>` is shown on the turn that event happens, in place of the place's picture. A mood can also name a situation (`jay~fighting.png`), because the narrator picks it by name alone.
- `@<name>.<extension>` is for people who are not in `characters`, such as a gatekeeper. It is shown when the narrator gives a line to someone whose name contains it: `@Gatekeeper.png` also fits "Old Gatekeeper". The longest match wins.
- Names are compared after Unicode NFC, because systems store Korean names differently.
- If a character has two files, PNG wins over WebP over JPEG.
- `made.json` lists only the pictures the engine drew, with a hash of the prompt. If the prompt has changed since, the picture counts as `stale` and can be redrawn. A picture not in `made.json` was put there by a person and is never overwritten.

## A drawing command

```sh
IMAGE_COMMAND="python3 my-image.py" storyajar
```

| | Contract |
|---|---|
| Input | One JSON on standard input: `{ "v": 1, "kind": "portrait", "prompt": "...", "width": 1024, "height": 1024 }`. `kind` is `portrait`, `place` or `scene`; the last two are 1536 by 1024. With `references = true` there may be `references`, a list of paths to portraits |
| Output | Only the bytes of the image, on standard output. Another size is fine |
| Failure | An exit code other than 0, with the reason on standard error. The first 300 letters are shown |
| Time | 5 minutes per picture |

- Pictures are drawn one at a time on the whole server, because many people have one graphics card.
- Only the person who starts the server sets the command, addresses and keys. A world file or a screen can't. `storyajar connect comfy` keeps a key, so that it doesn't have to be in the environment. See [ADAPTERS.md](ADAPTERS.md#keys).

[examples/comfyui.py](../examples/comfyui.py) is a complete one: it sends a Z-Image Turbo workflow to a local ComfyUI. The engine does this without a script now, so use it as a starting point for something else.

## What the image model is told

| Picture | Made from |
|---|---|
| Portrait | `look`, `art.style` |
| Place | `sight`, `art.style` |
| Scene | What the player sent on that turn and the last 700 letters or so of the answer, both as they stood on the screen. The `sight` of the place, the `look` of the people who spoke or are named in that text, `art.style`, and their portraits if the model takes any |

Never sent: what the judge decided, hidden facts, lies, events to come, or the name of someone who isn't named on the screen of that turn. No text model is called for a scene; the text goes as it is.

A fixed sentence is added to every prompt: nothing sexual, least of all with anyone who looks younger than 18, nobody who looks like a real person, and no real brand names, logos or shop signs. The player isn't drawn so that they could be recognised, only a hand or a back. This is a request to the image model, not a filter.

## While playing

- **What is missing, on the way.** Off until the player turns it on, and off again after a restart. Someone without a portrait is drawn when they speak, a place without a picture when the player arrives, and whoever is on the screen when it is turned on. These go into `worlds/<world>/art/` and are used by every story. The player sets how many at most (50 or fewer). A picture counts when it is sent, also if it fails. It stops after failing twice for the same reason, and so does drawing a whole world.
- **Draw this scene.** One picture per press, under the answer it belongs to.

## Pictures of a story

Scenes are kept in `sessions/<id>.art/`, apart from the story itself, so stories from before work unchanged and a story can be read without them. A name holds the number of the turn and a hash of its text.

- Rewind, and the pictures of the turns that are gone don't show. Undo the rewind and they are back. Once a new answer replaces them, the files stay in the folder unseen.
- Drawing again replaces the picture once the new one is there. If it fails, the old one stays.
- Removing a story moves its pictures along, to `sessions/removed/<id>.art/`.
- A story saved as a zip or shared **doesn't include its scenes**. They were drawn from what one player wrote. The portraits and places of the world do go along.

## Addresses

### What can draw

`GET /api/images` lists it, the connected one first. Nothing is drawn. Other sites can't call it. `?lang=ko` chooses the language of `problem`.

| Field | Meaning |
|---|---|
| `id`, `name`, `note` | `id` is what the addresses below take as `with`. Without `with`, the connected one draws |
| `pays` | `free`, `plan`, `credit`, `money` or `unknown` |
| `price` | About how many dollars a picture costs, if the owner wrote it down or the service says so without drawing, or `null` |
| `faces` | Whether it can be shown a portrait. If not, faces may differ |
| `problem` | Why it can't draw now, or `null` |

### The pictures of a world

`GET /api/worlds` gives every world `art: { total, ready, stale, canDraw, kinds }`. The first three count portraits. `kinds` has `portrait` and `place`, each `{ total, ready, stale, bare }`; `bare` are those without a `look` or `sight`.

`POST /api/worlds/:id/art` with `{ "with": "codex", "kinds": ["portrait", "place"], "stale": false, "max": 10 }` draws what is missing. Everything can be left out: `kinds` is then only portraits, and there is no limit. `stale: true` also redraws what is stale. It streams:

| `type` | Meaning |
|---|---|
| `drawing` | `done` of `total` are finished |
| `failed` | One failed, for the reason in `message`. The rest go on |
| `stopped` | It ended early, after `done` of `total`. `why` is the reason if the same failure came twice, or `null` if someone stopped it |
| `done` | Finished. `art` is the new state |
| `error` | Everything stopped, for the reason in `message` |

409 if it is already drawing, 400 if no image model is connected. If the connection drops, what was being drawn is still saved. `DELETE /api/worlds/:id/art` finishes the picture it is at and stops.

### The pictures of a story

| Request | What it does |
|---|---|
| `GET /api/sessions/:id/art` | `{ pictures, scene, fill }`. Ask every few seconds while something is being drawn |
| `POST /api/sessions/:id/art` with `{ "turn": 0, "with": "codex" }` | Draws a turn, counted from 0. Answers 202 at once with the same three fields. 409 while a scene is being drawn |
| `DELETE /api/sessions/:id/art` | Stops drawing the scene, or forgets why it failed |
| `GET /api/sessions/:id/art/:name` | A picture. `pictures` and `turns[].picture` have these addresses |
| `DELETE /api/sessions/:id/art/:name` | Deletes it |
| `POST /api/sessions/:id/fill` with `{ "max": 10, "with": "codex" }` | Draws what is missing on the way, 10 at most. `0` turns it off |

`pictures` has one address or `null` per turn. `scene` is `null` or `{ turn, drawing, why }`, where `why` says why it failed. `fill` is `null` when it is off, or `{ with, name, left, max, on, why, drawing }`. `on` is `false` once the number is used up or it failed twice for the reason in `why`. `drawing` lists `{ kind, name }`.

## What a screen should do

- If `portrait` is `null` and nothing is being drawn, show only the text, no empty frame.
- Start drawing only when the user asks. It can cost quota or money.
- Let people play while pictures are being drawn.
- Say what draws, who pays and how many pictures it will be before you ask for them. `pays` and `price` are there for that.
- Keep the room for a picture from the start (3 to 2 for a place or a scene, 1 to 1 for a portrait), so the text doesn't jump when it comes.
