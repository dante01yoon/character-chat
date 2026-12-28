# Design

## One turn

```
what the player wrote
   |
judge()          model   knows every truth, writes no lines. Who hears this, which evidence was
   |                     offered, what may be told, which old events are involved
check(), step()  code    throws out what breaks the rules, moves beliefs and lies, rolls dice
   |
for each speaker, two at most
   visible()     code    only the turns this character heard
   pack()        code    fits them into the budget
   brief()       code    what they know, believe and are to do this time
   act()         model   writes their words              <- the player reads from here on
   |
in the background, while the player reads
   review()      model   which facts were really told, who left
   note()        model   one line in the ledger if it will matter later
   offer()       model   what the player could do next
```

The judge knows everything but doesn't speak. The actor speaks but doesn't know everything. The review records what was written, not what was planned.

In an adventure one narrator plays the scene and everyone in it without knowing any secret. A character with something to hide gets a call of their own only when the player touches it.

## Rules held by code

- **Secrets are kept by leaving them out,** not by asking the model to be discreet. An actor never receives the world file or the full record. Models that saw every secret and also write freely would leak, so the judge may only choose from lists or quote words the player really wrote.
- **A belief moves one step at a time,** for an objection answered or evidence first shown, and at most one belief falls per turn.
- **Lies are written in advance** with their excuses in order. The code counts which excuse is next, so the story doesn't change each time you ask.
- **Dice, time, wounds, money and belongings are counted by code.** The model says what happened; code does the sums and ignores spending what you don't have.
- **State is never saved.** A session is a log: a copy of the world, then turns and reviews. `replay()` works out the state from the start, so rewinding is cutting the log.
- **When the player settles something, it stays settled.** Their exact words are kept and shown to everyone who heard them.

## Memory

People stop trusting a character that forgets. Four steps can fail, and each has its own measure:

| Step | How |
|---|---|
| Keep | The full conversation is stored and never replaced by a summary |
| Write down | After each answer a model writes at most a line or two: what happened, which turn, what kind. Code adds who heard it |
| Find | If the ledger no longer fits, a model reads the lines that were left out, in blocks and in parallel, and returns turn numbers. It finds "brittle" for "can't eat peanuts" where a word search wouldn't |
| Use | What was found is put right before the answer, and if the judge named no speaker, code picks a character who heard it |

The prompt keeps, in order: the latest turns, the ledger (promises, bonds, secrets and who people are before the rest), the old turns involved, then as much of the rest as fits.

## What has been measured

With Claude Opus 5.6, December 2026.

- `letters` 14 of 14, `harbor` 6 of 6, `coliseum` 4 of 5 (`eval`, one run each). The one that failed looks for repeated phrases; after a fix it passed 4 of 5 more runs. It still trips over long names such as "the one-sandalled disciple". The first letter took a median of 7 seconds in the story and 11 in the adventures.
- Memory over 1,000 turns in Korean: 17 of 17 questions in the last run. Two repeated measurements before it gave 39 of 42 and 25 of 28. This is one world and one record.

## What hasn't

- Memory over a long English record.
- Local models over a whole story. The contract is tested, the quality isn't.
- Finding by embeddings against finding by a model. The cost of reading the ledger grows with its length, and nothing longer than 1,000 turns has been measured.
- Dozens of turns in an adventure.
- Memory and quality in Chinese. One story has been played for a few turns in it, at the start and late on. Other languages haven't been tried.

## Where things are

| File | |
|---|---|
| `schema.rs` | worlds, sessions, what models return |
| `story.rs` | the rules: `check`, `step`, `replay`, `visible`, `brief` |
| `turn.rs` | the order of a turn |
| `memory.rs` | budget, ledger, search |
| `sheet.rs` | dice, time, money, belongings |
| `lang.rs`, `prompts/` | every word a model or a player reads |
| `model.rs`, `art.rs`, `store.rs`, `config.rs` | adapters |
| `server.rs` | HTTP |
| `eval.rs`, `author.rs` | quality tests, writing worlds |
