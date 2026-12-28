# Pictures

Pictures are optional. The engine doesn't draw. It finds files, or calls the image model you connected. A portrait is drawn once and reused in every story of that world.

## Three ways to have them

1. **Put files there.** Name them after the character id, in `worlds/<world>/art/`. Where they come from doesn't matter.
2. **Use a ChatGPT subscription.** If you are logged in to Codex, start with `IMAGE=codex`. No API key needed.
3. **Connect a command.** Put it in `IMAGE_COMMAND`. This is how you connect ComfyUI and the like.

The second and third turn on the "Draw the characters" button in the list of worlds. Claude can't draw these, so let Claude write and another model draw.

## In the world file

| Field | Meaning |
|---|---|
| `characters[].look` | What a stranger would see. Without it the engine won't draw this character |
| `art.style` | The style of the whole world. Each portrait is drawn on its own, so a loose word like "watercolour" gives every character a different style. Name the medium, the line, the colours and how simply faces are drawn |

Both go straight to the image model, so keep secrets out of them.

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
- `~<place id>.<extension>` is shown when the player arrives there, and `~cover` at the start and in the list of worlds. The engine doesn't draw expressions, places or covers; put them there yourself.
- `~<event id>.<extension>` is shown on the turn that event happens, in place of the place's picture. A mood can also name a situation (`jay~fighting.png`), because the narrator picks it by name alone.
- `@<name>.<extension>` is for people who are not in `characters`, such as a gatekeeper. It is shown when the narrator gives a line to someone whose name contains it: `@Gatekeeper.png` also fits "Old Gatekeeper". The longest match wins.
- Names are compared after Unicode NFC, because systems store Korean names differently.
- If a character has two files, PNG wins over WebP over JPEG.
- `made.json` lists only the pictures the engine drew, with a hash of the prompt. If the prompt has changed since, the picture counts as `stale` and can be redrawn. A picture not in `made.json` was put there by a person and is never overwritten.

## A drawing command

```sh
IMAGE_COMMAND="python3 my-image.py" character-chat
```

| | Contract |
|---|---|
| Input | One JSON on standard input: `{ "v": 1, "kind": "portrait", "prompt": "...", "width": 1024, "height": 1024 }` |
| Output | Only the bytes of the image, on standard output. Another size is fine |
| Failure | An exit code other than 0, with the reason on standard error. The first 300 letters are shown |
| Time | 5 minutes per picture |

- Pictures are drawn one at a time, because many people have one graphics card.
- The prompt is made only from `art.style`, `look` and a fixed sentence about the composition. No facts, lies or conversation.
- Only the person who starts the server sets the command. A world file or a screen can't.

For ComfyUI, write a script that puts the prompt into your workflow and prints the resulting file.

## Addresses

`GET /api/worlds` gives every world `art: { total, ready, stale, canDraw }`. `POST /api/worlds/:id/art` with `{ "stale": false }` draws what is missing (`true` also redraws what is stale) and streams:

| `type` | Meaning |
|---|---|
| `drawing` | `done` of `total` are finished |
| `failed` | One failed, for the reason in `message`. The rest go on |
| `done` | Finished. `art` is the new state |
| `error` | Everything stopped, for the reason in `message` |

409 if it is already drawing, 400 if no image model is connected. If the connection drops, what was being drawn is still saved.

## What a screen should do

- If `portrait` is `null`, show only the text, no empty frame.
- Start drawing only when the user asks. It can cost quota or money.
- Let people play while pictures are being drawn.
