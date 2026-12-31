# How it works

What happens between the moment you send a line and the moment someone answers. The pictures come first and the words after them. In every picture, **model** means a call to an AI model and **code** means ordinary code that gives the same result every time.

All of this is read from the source. [DESIGN.md](DESIGN.md) has the file each part lives in and what has been measured.

## One turn

<p align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/how/turn-dark.svg">
  <img src="media/how/turn-light.svg" width="440" alt="One turn from top to bottom. You write. A model judges, code applies the rules, code puts together what this speaker may know, and a model writes the words, which you read as they come. Code saves the turn. Then up to three model calls run at once: a reread, a clerk and suggestions.">
</picture></p>

1. **The judge reads.** It gets the world file with every secret the story has reached, the record, and your text. It answers in a fixed form, not in prose: who hears you, which facts you offered as evidence, which facts may be told now, what you attempted.
2. **Code checks it.** Names that don't exist and moves the rules don't allow are dropped. In an adventure with abilities, code rolls the dice when the judge says that what you try could fail.
3. **Code builds a prompt for whoever speaks.** What goes in depends on who that is. See [Secrets](#secrets).
4. **A model writes the answer,** and it reaches your screen while it is being written. Codex is the exception: its answer comes all at once. A fact you found or the result of a roll appears just before it.
5. **The turn is saved.** Then up to three calls run at the same time. One rereads the answer and notes what was really said and who left. One is the clerk, who writes the ledger and counts what changed. One thinks of things you could do next.

You can answer before step 5 is over. The engine finishes the reread before it goes on to your new message.

There are two kinds of stories, and they differ in who speaks:

| | Who writes the answer |
|---|---|
| A story without adventure rules, like `letters` | One or two characters, each in a call of their own. If how your action turned out matters, the narrator shows that first. If nobody is there to answer, only the narrator writes |
| An adventure, like `duke-ransom` | One narrator plays everyone. A character gets a call of their own only when you touch something they hide or firmly believe |

After the last act of an adventure a fourth call joins step 5, on the very turn that act ends. It writes a new act from what you were doing and what you left open, so the story goes on until you end it. A world with `rules.play.ends` gets none. In a world whose acts are plans, a call like it also writes the next act around what you have become.

## Memory

<p align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/how/memory-dark.svg">
  <img src="media/how/memory-light.svg" width="440" alt="Two grids of 96 turns. On disk every turn is whole. In the prompt only the newest turns and a few old ones are whole, some old turns are one line in the ledger, and the rest are left out.">
</picture></p>

The disk keeps everything you play, unless you rewind and go on from there. What gets shorter is the copy sent to the model. As long as the whole record fits in the budget, all of it is sent. The default budget is 120,000 letters. A model the engine finds in Ollama or LM Studio gets 8,000 unless you set `BUDGET`.

When the record no longer fits, code fills the budget in this order:

<p align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/how/budget-dark.svg">
  <img src="media/how/budget-light.svg" width="440" alt="The budget is filled in three steps. First the newest turns, whole. Second the ledger of older turns, at most 40 percent. When these two pass 85 percent, the oldest whole turns go until 65 percent is left. Third, in what is left, old turns tied to this moment.">
</picture></p>

The newest turn always goes in, however long it is.

**Why the oldest turns go several at a time.** Claude, OpenAI and most local servers keep the front of a prompt they have just read, and read it again faster and for less. That only works while the front stays the same. So the record comes first and only grows at its end, and what changes every turn comes after it: the old turns tied to this moment, your situation and your words. Claude is also told where the record ends, so that it keeps it. When the oldest turns go, that one turn is read anew.

**The ledger** is written by the clerk after each answer: usually nothing, two lines at most by its instructions. A line says what happened in one sentence and has a kind: promise, bond, secret, person, thing or event. Code adds the turn it came from. Lines are only added, never rewritten. When two disagree, the later one counts.

**An old turn comes back** in one of three ways:

<p align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/how/find-dark.svg">
  <img src="media/how/find-light.svg" width="440" alt="Three ways to find an old turn. A model that judges your text names turns from the ledger. Code compares pieces of words. When the ledger itself doesn't fit, a model reads all the old lines. All three give turn numbers, and code gives those turns to a character only if they were there.">
</picture></p>

"Pieces of words" are pairs of letters in Korean, Chinese and the like, and the first five letters of a word in English. This finds "promised" for "promise". It can't find "peanut allergy" for "brittle". The two model calls are there for that.

**What gets lost:** the exact words of an old turn that none of the three ways finds, or that no longer fits. If it left no line in the ledger either, the model answers without knowing of it. The turn is still on disk.

## Secrets

<p align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/how/secrets-dark.svg">
  <img src="media/how/secrets-light.svg" width="440" alt="Three turns are on record. In turn 2 you whisper a password to Jay. Jay's prompt has turns 1, 2 and 3. Moonsun's prompt has turns 1 and 3 only.">
</picture></p>

Code keeps a list of who heard each turn, and up to which line if someone left early. When a character speaks in a call of their own, only those turns and lines go into the prompt. The rest of it is who they are, what everyone in this world knows, and what is in front of them now: the place, who is there, the evidence you hold up and your visible wounds. A model can guess at the rest, but it can't be talked into telling what it was never given.

| Call | Is given the secrets | Is given the record |
|---|---|---|
| Judge | All that the story has reached | All of it |
| A character speaking for themselves | Their own: what they believe, and facts they know that may be told now | Only what they heard |
| Narrator | None. For some it gets the open question, without the answer | In an adventure all of it. Otherwise what everyone present heard |
| Reread | All that the story has reached | This turn |
| Clerk | None | This turn and up to three before it. In an adventure also your sheet and a few older ledger lines about the people in it |
| Ideas | None | The last six turns |

"All of it" always means as much as the budget holds.

**Where the wall is thinner.** Someone who walks in halfway through a turn doesn't get what was said before, but does get the evidence you showed in it. And in an adventure the narrator plays everyone in one call and has read everything you did. It knows none of the world's hidden facts, so it can't give those away. But that Bastien didn't hear what you whispered to Gaston is, for the narrator, only something to be read from the text. A character the narrator brings in halfway also counts as having heard the whole turn. A story without adventure rules has neither of these two gaps.

## State and rewinding

<p align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/how/replay-dark.svg">
  <img src="media/how/replay-light.svg" width="440" alt="A saved game is a row of entries: the world, turn 1 and its reread, turn 2, turn 3. Code works out the state after each from the start. Rewinding to turn 1 cuts the row after turn 1, a new turn 2 is added, and the state follows from what is left.">
</picture></p>

A saved game is a list: a copy of the world, then each turn, then what the reread found in it. Your money, wounds, goals, what you found and who believes what are not in the file. Code works them out from the first turn each time, in a function called `replay()`.

This buys three things:

- **Rewinding is cutting the list.** Nothing has to be undone.
- **There is no second copy that could disagree** with what happened.
- **Dice stay as they fell.** The result of a roll is part of the turn, so working it out again changes nothing.

It also has a price. If a later version of the engine counts differently, an old story is counted the new way. And the later turns go for good once a new answer has taken their place.

## How people see you

<p align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/how/tie-dark.svg">
  <img src="media/how/tie-light.svg" width="440" alt="How a tie changes. The answer is written. A clerk model that knows no secrets writes that Gaston now sees you as someone he is proud of, and that you two are teacher and pupil. Code puts this over the old entry. A part left empty keeps its old value.">
</picture></p>

In an adventure, the engine keeps one entry for each person the clerk has written about: a **bond**, what the two of you are to each other, and a **view**, how they see you right now. Both are a few words, not a number. The example is from a real game, with some words left out.

The clerk is told to write about people who changed, who met you for the first time, or whose bond was missing or out of date. Code puts that over the old entry, keeps the old words where the clerk left a blank, and leaves everyone else alone. When a fishmonger turns out to be called Pell, the clerk names the old entry too, and Pell takes it over. Code allows that only if the old name is there letter for letter and the new one isn't. Because this is part of the state, it follows a rewind too.

The narrator, the judge, the clerk and the ideas read these entries, the hundred that were written last. A character who speaks in a call of their own doesn't. That character has what they heard, and the lines of the ledger about it.

To draw this, take `turns[].ties` from the [API](API.md#a-session) or use the ready-made component in [examples/relationships](../examples/relationships/README.md).

## Is this RAG?

Yes, a plain kind. RAG, retrieval-augmented generation, means looking something up and putting it in the prompt before the model writes. That is what happens to old turns here. What people usually have in mind with the word is a vector database, and there is none.

<p align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/how/rag-dark.svg">
  <img src="media/how/rag-light.svg" width="440" alt="Where an embedding index would go. First a model reads the ledger and names turns. Then code keeps only the turns this character heard. Among those, code matches pieces of words, and an embedding index would stand next to that. Last, code puts whole turns into the prompt, within the budget.">
</picture></p>

| | Now | With an embedding index |
|---|---|---|
| Setting it up | Nothing. Any text model is enough | A second model, for every language you play in |
| Finding by meaning | A model reads the ledger. It can reason that brittle has peanuts in it | Finds text that is close in meaning. Whether it makes that jump depends on the model |
| Cost as the story grows | Once the ledger overflows, reading all of it costs more with every line | One lookup, and one new entry per turn |
| Turns that left no line in the ledger | Only by pieces of words | Can be found by meaning |
| Rewinding | Nothing to do | Entries of the cut turns have to go |

**Where to put it:** next to `find()` in `src/memory.rs`. Give it the list it gets now and let it return positions in that list. The list has already been cut to what this character heard, so an index that searches only those turns can't leak a whisper. An index over the whole record has to filter before it ranks.

Nobody has measured which finds more. The [memory test](DESIGN.md#what-has-been-measured) covers one world of 1,000 turns with the way it works now.

## Is there an ontology?

No. An ontology says which kinds of things exist, which kinds of links can join them, and what follows from a link. It lets a program work out something nobody wrote down.

<p align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/how/ontology-dark.svg">
  <img src="media/how/ontology-light.svg" width="440" alt="Above, what the engine keeps: you in the middle and one line of words to each person. Below, what an ontology would add: typed links between the people themselves, such as sister of and serves, and a rule about them.">
</picture></p>

What comes closest:

- **The world file has types and references.** A fact names the characters who know it and the places where it is found. A belief names the facts that shake it. Code refuses a file that points to something that doesn't exist.
- **The ledger has six kinds of lines.** They decide what stays when room runs out. Nothing is concluded from them.
- **People have an entry about you.** It is free text. Code can't tell that "sworn brothers" is close to "friends".

How two characters stand with each other isn't counted at all. It lives in the text of the world and in the record, and a model reads it from there.

| | Free text, as now | Typed links between people |
|---|---|---|
| Fits every genre | Yes. "Owes you a boat" is a bond | Someone has to define the kinds for each genre |
| Questions code can answer | How did this person's view change, turn by turn? | Also: who would side with whom? Does this contradict that? |
| Cost per turn | A few words from the clerk | More to read out of each answer, and more that can be read wrongly |
| Secrets | The clerk knows none | A hidden link is a secret, so every link needs a list of who knows it |

**Where to put it:** ask for the links in `notes_schema()` and `Tally` in `src/schema.rs`, and explain them in `tally.md` for each language. Merge them in `apply()` in `src/sheet.rs`, next to the ties, and let `describe()` there tell the models. Then rewinding works without more code. Links that are secret from the start belong in the world's `facts`.

We haven't built or measured this, so we can't say whether stories would get better.

## What we don't know

[DESIGN.md](DESIGN.md#what-has-been-measured) lists what was measured and [what wasn't](DESIGN.md#what-hasnt). On this page, two comparisons are untested: embeddings against a model that reads the ledger, and typed links against free text.
