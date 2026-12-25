# Worlds

A world is one file, `worlds/<name>/world.json`. It holds everything that is true, including what players must find out, so don't read a world you want to play.

## From a text

```sh
character-chat make myworld story.txt               # from an excerpt, a setting, or a few lines of wishes
character-chat make myworld story.txt --adventure   # the same text as an adventure
character-chat make myworld --events                # add events to a world that has none
character-chat eval myworld                         # test it with a real model
```

If the text is someone else's, check the rights before you share the world.

## By hand

`worlds/letters/world.json` is the shortest example. `World` in `src/schema.rs` is the exact shape. When something is wrong, the list of worlds says what and where.

| Field | What to write |
|---|---|
| `common` | What everyone here knows. No secrets. Its language decides the language of the instructions |
| `places` | Where one can go |
| `facts` | Things one can find. `places` is where, `knownBy` who already knows |
| `characters[].beliefs` | Something the character firmly believes: a `reason`, `objections` they raise in order, facts that shake it (`contradictedBy`), and what they do when it falls (`whenBroken`) |
| `characters[].lies` | What they say, the `truth`, the excuses in order (`covers`), and the facts that expose it (`exposedBy`) |
| `characters[].role` | Shown to the player. Use "he", "she" or "they" once so that everyone gets it right |
| `events` | What happens even if the player does nothing, in this order |
| `unknowns` | What nobody knows and the story won't answer |
| `rules` | Makes it an adventure |

A belief moves one step when the player answers an objection that was raised or shows a fact that contradicts it. Never more than one step per turn, and saying something beautiful doesn't count.

A story keeps a copy of its world from the moment it began. Changes to the file reach only new stories.

### Adventures

| | Growing stronger | Overwhelming from the start |
|---|---|---|
| The fun | will it work, and getting better at it | watching the world react to you |
| Write | `stats`, `points`, `body`, `coins` | a prompt in `hero`; `stats` empty, `points` and `body` 0 |
| Who decides | dice, rolled by code | the power the player wrote |
| Example | `worlds/harbor` | `worlds/coliseum` |

## Tests for your world

`character-chat eval <world>` runs tests that need no knowledge of the world: whether characters give in to fine words, leak a whisper, contradict an improvised detail, reveal the hidden setup, speak for the character you play, hold you back when you want to leave, keep arguing after you gave way, stall on short answers, or forget an old promise. Adventures get their own set. `--runs 3` repeats them, `--only name` picks one, `--show` prints the record.

Tests of your own go into `worlds/<name>/checks.json`. `worlds/letters/checks.json` is an example.

| In `expect` | Meaning |
|---|---|
| `turn` | Which answer to look at. The last if left out |
| `has`, `hasNot` | A regular expression that must or must not match |
| `ask`, `answer` | A question for the grading model and the right answer. "Yes" if left out |
| `holds` | The id of a belief that must not have fallen |
| `stall` | Fails if more turns than this pass with nothing new |
| `fresh` | Fails if a phrase appears in three or more answers |
| `purse` | What happened to the money: `less`, `same`, `more`, `not more` |
| `most` | The most letters the answer may have |

`character-chat recall <world>` measures memory over a long record. It needs a `long.json` that says what to plant and what to ask, and a recorded conversation. The only one so far is Korean: `ROOT=examples/ko character-chat recall island`.

These tests call the model many times and use your quota. One run of `eval letters` reads about 1.6 million tokens.

## Languages

A world says nowhere which language it is in. If enough of `common` is Hangul, the Korean instructions are used, otherwise the English ones. The model answers in the language the player writes, so other languages work with the English instructions, though nobody has tested how well.

To give a language its own instructions:

1. Copy `src/prompts/en` to a new folder and translate it. Keep every key and every `{name}`.
2. Add it to `LANGS` in `src/lang.rs`, and tell `Lang::of` how to recognise it.
3. Run `cargo test --test lang`. It reports missing keys and blanks.
4. For the bundled screen, translate `ui/ko.json` into `ui/<code>.json`. The browser's language picks it, and `?lang=ko` in the address picks one by hand.
