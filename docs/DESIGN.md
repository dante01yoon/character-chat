# Design

[How it works](HOW.md) explains the same engine in pictures, and says how it compares to RAG and ontologies. This page is the short version for people who read the code.

## One turn

```
what the player wrote
   |
the judge        model   knows every truth, writes no lines. Who hears this, which evidence was
   |                     offered, what may be told, which old events are involved
check(), step()  code    throws out what breaks the rules, moves beliefs and lies, rolls dice
   |
for each speaker: two characters at most, and the narrator
   visible()     code    only the turns this speaker may know
   pack()        code    fits them into the budget
   brief()       code    what they know, believe and are to do this time
   the actor     model   writes their words              <- the player reads from here on
   |
in the background, while the player reads
   review()      model   which facts were really told, who left
   jot()         model   a line in the ledger if it will matter later, and what changed for the player
   offer()       model   what the player could do next
```

The judge knows everything but doesn't speak. The actor speaks but doesn't know everything. The review records what was written, not what was planned.

In an adventure one narrator plays the scene and everyone in it without knowing any secret. A character with something to hide gets a call of their own only when the player touches it.

## Rules held by code

- **Secrets are kept by leaving them out,** not by asking the model to be discreet. No actor receives the world file, and a character in a call of their own receives only the turns they heard. The narrator of an adventure receives the whole record, because it plays everyone, but no hidden fact. Models that saw every secret and also write freely would leak, so all that reaches a speaker from the judge is a choice from a list, or words the player really wrote.
- **A belief moves one step at a time,** for an objection answered or evidence first shown, and at most one belief falls per turn.
- **Lies are written in advance** with their excuses in order. The code counts which excuse is next, so the story doesn't change each time you ask.
- **Dice, time, wounds, money and belongings are counted by code.** The model says what happened; code does the sums and ignores spending what you don't have.
- **State is never saved.** A session is a log: a copy of the world, then turns and reviews. `replay()` works out the state from the start, so rewinding is cutting the log.
- **When the player settles something, it stays settled.** Their exact words are kept, and everyone who heard them is reminded of the last five.

## Memory

People stop trusting a character that forgets. Four steps can fail, and each has its own measure:

| Step | How |
|---|---|
| Keep | The full conversation is stored and never replaced by a summary |
| Write down | After each answer a model is asked for two lines at most, usually none, and code takes no more than four: what happened, which turn, what kind. Code adds who heard it |
| Find | If the ledger no longer fits, a model reads the lines of every turn that isn't sent, in blocks and in parallel, and returns turn numbers. It finds "brittle" for "can't eat peanuts" where a word search wouldn't |
| Use | The old turn is sent in full if it fits. A character in a call of their own also gets its ledger lines right before the answer. In a story without adventure rules, if the judge named no speaker, code picks a character who heard it |

The prompt keeps the latest turns whole and the ledger (bonds, secrets and who the player is first, then promises, people, things and events), then the old turns involved. The first two stand at the front and only grow at their end. When they pass 85% of the budget, the oldest whole turns go until 65% is left. So for many turns in a row a model with a cache reads only what is new.

## What has been measured

With Claude Opus 5.6, December 2026.

- `letters` 14 of 14, `harbor` 6 of 6, `coliseum` 4 of 5 (`eval`, one run each). The one that failed looks for repeated phrases; after a fix it passed 4 of 5 more runs. It still trips over long names such as "the one-sandalled disciple". The first letter took a median of 7 seconds in the story and 11 in the adventures.
- Memory over 1,000 turns in Korean: 17 of 17 questions in the last run. Two repeated measurements before it gave 39 of 42 and 25 of 28. This is one world and one record.
- Whole playthroughs of `duke-ransom` in Korean, with a model as the player: 102 turns to an ending across the sea, 42 to one in the north, and one stopped by the player at turn 13. Over 211 turns, the median was 52 seconds to the end of the reread and the longest 113, and later turns were no slower than early ones. Tokens read per turn, up to the end of the answer and without the reread, grew from about 50,000 to 350,000 at turn 85, where the record reached the default budget, and stayed there.
- The shortened record in an adventure: one 40-turn record sent with a budget of 20,000 letters instead of 120,000. 4 of 4 questions about the first fourteen turns were answered right.
- Things out of reach, claimed as done in one line (killing a ruler, becoming king, the richest man, a mastery that takes decades): 5 tries in one record, none came true at a stroke, and nobody who had died came back.
- Whether a character keeps their personality, in Korean and English: one character of `only-my-ai` and one of `harbor`, each as written and with the personality turned into the opposite, 20 turns each, one run each, five of the turns with the player begging or declaring them changed. A model that didn't know the turn or what was expected scored every answer from -3 (the other personality) to 3 (their own). Over the last five turns the four averaged 2.5, -1.1, -2.0 and -1.4 before the guide said that a temper stays, and 2.5, 2.3, 2.0 and 1.8 after. This was the narrator of adventures. Characters answering for themselves in letter-style stories don't read the guide, and were only tried for one answer at a time.
- What sets a personality: with only the `voice` of one Korean character turned around, 4 of 4 answers turned around too. With only the `lines`, none did.

## What hasn't

- Memory over a long English record.
- Local models over a whole story. The contract is tested, the quality isn't.
- Finding by embeddings against finding by a model. The cost of reading the ledger grows with its length, and nothing longer than 1,000 turns has been measured.
- An adventure much past a hundred turns, where most of the record is cut.
- Memory and quality in Chinese and Japanese. Each has been played for a few turns at a time, never over a long record. The guide's lines on keeping a temper and on sentence length following the voice are in Korean and English only: in short blind comparisons the Chinese and Japanese versions were liked less, so they were left out. Other languages haven't been tried.

## Where things are

| File | |
|---|---|
| `schema.rs` | worlds, sessions, what models return |
| `story.rs` | the rules: `check`, `step`, `replay`, `visible`, `brief` |
| `turn.rs` | the order of a turn |
| `memory.rs` | budget, ledger, search |
| `sheet.rs` | dice, time, money, belongings |
| `notice.rs` | what changed in a turn, and after which paragraph |
| `lang.rs`, `prompts/` | every word a model or a player reads |
| `model.rs`, `art.rs`, `store.rs`, `config.rs` | adapters |
| `server.rs` | HTTP |
| `eval.rs`, `author.rs` | quality tests, writing worlds |
