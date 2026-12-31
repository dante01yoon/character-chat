# Worlds

A world is one file, `worlds/<name>/world.json`. It holds everything that is true, including what players must find out, so don't read a world you want to play. There is also a shorter guide at <https://storyajar.com/docs/>.

## From a text

| Command | What it does |
|---|---|
| `storyajar make myworld story.txt` | From an excerpt, a setting, or a few lines of wishes |
| `storyajar make myworld story.txt --adventure` | The same text as an adventure |
| `storyajar make myworld --events` | Add events to a world that has none |
| `storyajar eval myworld` | Test it with a real model |

If the text is someone else's, check the rights before you share the world.

## Sharing: templates

A template is one zip with a world and its pictures. Whoever gets it adds it and plays.

| Command | What it does |
|---|---|
| `storyajar export letters` | Writes letters.zip |
| `storyajar import letters.zip` | Adds it to your worlds |
| `storyajar import https://storyajar.com/stories/<id>` | The same, straight from storyajar.com |

On the screen these are "Save as a template" under a world, and "Add a template" under Settings on the first screen. The box below it takes the address of a story.

To publish a world, export it and upload the zip at <https://storyajar.com/publish>. Other people's stories are at <https://storyajar.com/stories>.

```
letters/
  world.json      the only file it must have
  world.zh.json   the same story in another language, if there is one
  checks.json     tests, if there are any
  story.jsonl     a played story, only if you chose to share it
  art/            pictures, named as in IMAGES.md
```

You can also zip the folder yourself. `make` writes the `text` and `tags` of `about`. Say there who made it, too:

```json
"about": { "author": "Name", "text": "Two lines without spoilers.", "tags": ["mystery"], "rating": "15+", "license": "CC BY 4.0", "version": "1.0" }
```

- A template holds the hidden facts too. Don't open the file if you want to play it.
- What happened in your stories stays with you. A template has no conversation, no memory and no backstory unless you choose "Save with the story" under a story of yours (`export letters --story <id>`). Then all of it goes in, as `story.jsonl`, and whoever adds the file can go on from there or start afresh.
- Adding never overwrites. If the name is taken, the new world becomes `letters-2`.
- Only `world.json`, `world.<language>.json`, `checks.json`, `story.jsonl` and real PNG, JPEG or WebP pictures are taken out. Everything else in the zip is ignored. At most 10 MB per picture and 300 MB in all.
- The text of someone else's world goes to your model. The bundled adapters give the model no tools, so keep it that way in your own.

## By hand

`worlds/letters/world.json` is the shortest example. `World` in `src/schema.rs` is the exact shape. When something is wrong, the list of worlds says what and where.

| Field | What to write |
|---|---|
| `common` | What everyone here knows. No secrets. Its language decides the language of the instructions |
| `places` | Where one can go. `text` is what the place is and who is there |
| `places[].sight` | Optional. What one sees, hears and smells on walking in, in two or three sentences: the lie of the place, the light, what is underfoot and within reach. The narrator shows it on arrival and later brings up only what matters. Keep to what is there at any hour and in any season, and leave out secrets and people's names |
| `facts` | Things one can find. `places` is where, `knownBy` who already knows. `open` (optional) is the question without the answer, such as "whose seal is on the letter". The narrator never sees a hidden fact, so without `open` it may invent an answer that contradicts yours |
| `characters[].beliefs` | Something the character firmly believes: a `reason`, `objections` they raise in order, facts that shake it (`contradictedBy`), and what they do when it falls (`whenBroken`) |
| `characters[].lies` | What they say, the `truth`, the excuses in order (`covers`), and the facts that expose it (`exposedBy`) |
| `characters[].lines` | Two to five things they would really say, each in a different mood, with the look or gesture in parentheses first. They show how the `voice` sounds and don't override it, so when you change one, change the other |
| `characters[].note` | Optional. Anything else whoever plays the character must keep to, in your own words. It goes to the model as it is, so no secrets: those belong in `facts` and `lies` |
| `characters[].role` | Shown to the player. Use "he", "she" or "they" once so that everyone gets it right |
| `characters[].voice` | Their personality, and the first thing to change if you want a different one: polite or not, short sentences or long, what they joke about, what they do when thanked, teased or angry. Write what one would hear and see ("answers in three words, and thanks people by complaining"), not only a label ("cold"). No secrets |
| `characters[].wants` | What they are after, and what they would give for it. No secrets: a hidden motive belongs in `lies` |
| `events` | What happens even if the player does nothing, in this order |
| `unknowns` | What nobody knows and the story won't answer |
| `rules` | Makes it an adventure |
| `forks` | Optional. Several openings or story lines, one drawn for each new story. See [below](#a-different-start-each-time) |

A belief moves one step when the player answers an objection that was raised or shows a fact that contradicts it. Never more than one step per turn, and saying something beautiful doesn't count.

A story keeps a copy of its world from the moment it began. Changes to the file reach only new stories.

### Adventures

| | Growing stronger | Overwhelming from the start |
|---|---|---|
| The fun | will it work, and getting better at it | watching the world react to you |
| Write | `stats`, `points`, `body`, `coins` | a prompt in `hero`; `stats` empty, `points` and `body` 0 |
| Who decides | dice, rolled by code | the power the player wrote |
| Example | `worlds/harbor` | `worlds/coliseum` |

These two are only the common shapes. `stats` and `hero` can both be left out, for a story that is not about strength at all. See [Making your own genre](#making-your-own-genre).

Optional fields for stories about growth. A world without them gets exactly the instructions it got before.

| Field | What it does |
|---|---|
| `rules.stats[].even` | The value at which the dice favour nobody. 10 if left out. Set it near the starting value when the hero is already strong, or most rolls succeed. However high an ability is, the chance stops at 95% for something easy, 90% for normal, 65% for hard and 25% for reckless |
| `rules.gauges` | Numbers of your own. Without `max` they are used up and a night's sleep fills them, like mana. With `max` they rise and fall with events and rest changes nothing, like affection, reputation or suspicion. `text` says what it is, then what moves it and how much. Players see the first sentence under the number |
| `rules.traits` | A rank, a guild, a title: words instead of numbers. `text` lists the steps |
| `rules.startsOn` | The date of day 1, like `"09-28"`, for a world that keeps our calendar. The clock then shows the date, the narrator knows what day it is, and a jump to a date lands on that day. Without it only days are counted |
| `rules.skills`, `rules.known` | How skills are graded, and the ones known at the start |

### Making your own genre

The engine has no list of genres. It keeps the things every story needs (memory, secrets, time, counting, how people talk) and has defaults for the rest. In `rules.play` you write **only what your genre does differently**. Whatever you leave out keeps the default, so an empty `play` changes nothing.

| Field | What you decide | Default |
|---|---|---|
| `tell` | How far one message carries, how long an answer is, what it ends on, what effort earns, the mood | 330 to 500 words, a plan is carried through to its end, ends with someone making plain what the player could go after, what it brings and what it risks. No riddles for their own sake. An order or "let's finish this" skips ahead to the result; talking to one person stays with that person |
| `choices` | What each of the three suggested actions should be | head-on, a clever way around, the player's own plan |
| `rolls` | What can fail and how hard it is. Only with `stats` | fights, lies, theft, haggling, dangerous roads |
| `counts` | What money, growth and changes in your values are worth | only what the text says |
| `eventsWait` | `true`: events and emergencies wait until the player goes toward them. `false`: they come when it has been quiet | `false` |
| `labels` | Your own words at the head of the notices in the story, by kind: `goal` `done` `money` `item` `loss` `growth` `skill` `mark` `ruling`. `{ "goal": "Quest" }` | New goal, Goal complete, Money, Gained and so on |
| `ends` | `true`: the story ends with the last act and nothing new begins. `false`: a new act follows right behind | `false` |

`tell`, `rolls` and `counts` are added after the defaults and win where they differ. `choices` replaces its default. Four things can't be changed here, because a story breaks without them: the narrator never speaks or decides for the player, doesn't know the secrets, writes spoken lines as `Name | "words"`, and records only what really happened in the text.

A romance. Nothing is rolled, answers are short, and one value rises and falls:

```json
"rules": {
  "startsAt": "19:00", "stats": [], "points": 0, "body": 0, "coins": [], "purse": 0, "items": [],
  "gauges": [{ "id": "Fondness", "text": "How drawn Jay is to the player. A kind word or something remembered moves it by 2 to 5, a moment that touches him by 6 to 10. Carelessness lowers it as much.", "start": 15, "max": 100 }],
  "play": {
    "tell": "Answers are 100 to 250 words, nearly all of it words, looks and awkward pauses between two people. End on a line or a look the player will want to answer, never on danger. Feelings show later than words.",
    "choices": "One is honest, one answers with a joke, one takes a step back or changes the subject."
  }
}
```

A story of growing stronger, with room to breathe:

```json
"play": {
  "tell": "Winning or working hard always leaves something in hand: money, a skill, or people treating the player differently. A standoff or a chase is settled within an answer or two. After something urgent, end the next answer on something finished.",
  "choices": "One ends the matter at hand, one turns the tables by wits, one leaves it for something that takes days: training, healing, earning, building a crew.",
  "counts": "Several days of training add 1 to 4 to stats.",
  "eventsWait": true
}
```

A mystery, where not knowing is the fun. This turns the plain-spoken endings off:

```json
"play": {
  "tell": "End on something that doesn't fit: an object in the wrong place, a line that contradicts an earlier one. Nobody sums up the case or says what to do next. A clue shows what it is, never what it means.",
  "choices": "One looks closer at a thing, one presses a person, one compares two things already found."
}
```

To reuse a genre, copy its `rules.play` into another world. Try it with a few turns, and put what must hold into [your own tests](#tests-for-your-world).

### A story line and emergencies

`acts` are the skeleton of an adventure, in order. The narrator knows only the current one. The judge says which lines of `until` have happened, by whatever route the player took, and points at the place where each did. The code keeps the ones that came true and opens the next act when none are left. An act lasts at least five turns, so its events get a chance, and the player is never pushed along it. After 40 turns in one act, a chance to settle it comes up now and then.

```json
"acts": [
  { "id": "carriage", "title": "The white carriage", "text": "Someone important arrives at midnight and doesn't know the man they came to meet is dead.", "until": ["The player knows who came, or has met them and it ended one way or another.", "The letter is opened, or it is lost for good."] }
],
"events": [
  { "id": "cordon", "who": null, "act": "carriage", "text": "Six masked guards with dogs close off both ends of the street.",
    "crisis": { "title": "Surrounded", "turns": 3, "solve": "Slip away, fool the dogs, talk or fight a way out.", "fails": "They get out, but the letter is taken and their face is known." } }
]
```

- `until` is a list, one thing per line, or a single sentence. **Every line needs a way out for a player who wants no part of it**: "or refuses", "or the tenth day has passed". Otherwise the story can get stuck there and never reach its end.
- A story ends when the player leaves for good or asks to end it. The last act is only a knot: the answer carries on with what the player is doing, and the next one opens a new act made from what they left open. Set `rules.play.ends` to `true` if the story should end with its last act. Then the answer closes the story, the screen says so, and nothing new follows.
- An event with an `act` waits for that act, and can still happen later if that act never got to it. One with a `crisis` stays in its act. One without an `act` can happen at any time. With `play.eventsWait` it also waits for the player to go toward it.
- An event with a `crisis` starts a countdown the code keeps. While it runs, no other event starts and all three suggested actions deal with it. An unexpected way out counts if it is plausible, and a failed roll means it isn't over.
- When the turns run out, `fails` really happens. Write something that hurts and can't be undone, but lets the story go on.
- `day` on an act opens it on that day of the story even if the ones before aren't done, so a player who skips three months doesn't leave the story line behind. It never opens earlier, even if everything before it is done. What the skipped acts were waiting for is told as news, unless the player settled it. The first day is 1.
- `text` and `title` reach the narrator and the screen, so keep secrets out of them.

### Acts that follow the player

An act happens the same way for a boxer and a baker, so two plays of one story line feel alike. `"fit": true` makes an act a plan. Before it opens, the engine writes it anew from the record: the player's trade, the people they know and what they turned down.

- Write in `text` what goes on in the world and who wants what, not what the player does or who comes to them. `until` says what the act wants settled, with a way out in each line. Avoid dates in it: a player who trains for two months would come back to a story that ended without them.
- The plan is used as it is if the engine can't write the act in time, so it has to work by itself.
- The first act is always used as written, because nothing has been played yet. Keep it open enough for any trade.
- Without `fit`, an act stays word for word. Use that for a scene every player should get.

### A different start each time

`forks` are the points where new stories part. For each new story the engine draws one of the `ways` of every fork, and avoids those that the last few stories of that world took. There is nothing to choose on screen.

```json
"forks": [
  { "id": "opening", "ways": [
    { "id": "quay", "begin": { "opening": "The ferry has left without you.", "start": { "place": "quay", "present": ["mira"] } } },
    { "id": "kitchen", "begin": { "opening": "Something is burning, and it is your fault.", "start": { "place": "kitchen", "present": [] } } }
  ] },
  { "id": "line", "ways": [
    { "id": "strike", "common": "The dockers haven't worked since Monday.", "acts": [ … ] },
    { "id": "flood", "common": "The river has risen every night this week.", "acts": [ … ] }
  ] }
]
```

| Field of a way | What it does |
|---|---|
| `begin` | Replaces `opening` and `start`. `startsAt` and `items` in it replace those of `rules` |
| `common` | Goes below the `common` of the world |
| `unknowns` | Added to those of the world |
| `places`, `facts`, `characters`, `events`, `acts` | Added to those of the world. An entry with an `id` the world already has replaces that entry, so one person can want something else in each way |

- `opening` and `start` of the world are still required. A way without `begin` leaves them as they are.
- A player who writes a scene of their own begins there, whichever way was drawn.
- Every mix is checked like a world of its own, and the first that fails is named. All forks together can make 200 mixes at most.
- A story keeps only the ways it drew, so nothing from the others can reach a model. Which ones they were is in `drawn` in the first row of its file.
- Two openings with the same people and the same trouble are one opening. Change the place, who is there and what has gone wrong.

### A large cast

A world can have up to 100 characters. Give someone who comes in later an `act`: until it begins, neither the narrator nor the judge knows they exist, or any fact that only such people know. From then on they are offered to the narrator until the player meets them. Put their own little plot in `note`: what is stuck when you meet them, what the turning point is, how it can split, and what they do if left alone. An event with them as `who` gives the player a way in.

With more than 20 characters, the narrator always sees one line about each and gets the full card, with voice and sample lines, only of those who are here, were just mentioned, belong to this place or act, or haven't been met yet, 12 at most. So the answers don't get slower as the cast grows. Write names in full in the `text` of places and acts: that is how the code finds them.

## Tests for your world

`storyajar eval <world>` runs tests that need no knowledge of the world: whether characters give in to fine words, leak a whisper, contradict an improvised detail, reveal the hidden setup, speak for the character you play, hold you back when you want to leave, keep arguing after you gave way, stall on short answers, or forget an old promise. Adventures get their own set. `--runs 3` repeats them, `--only name` picks one, `--show` prints the record.

Tests of your own go into `worlds/<name>/checks.json`. `worlds/letters/checks.json` is an example.

| In `expect` | Meaning |
|---|---|
| `turn` | Which answer to look at. The last if left out |
| `has`, `hasNot` | A regular expression that must or must not match |
| `ask`, `answer` | A question for the grading model and the right answer. "Yes" if left out |
| `holds` | The id of a belief that must not have fallen |
| `stall` | Fails if more turns than this pass with nothing new |
| `menu` | Fails if more answers than this, over the whole test, end with several people each offering the player another job |
| `fresh` | Fails if a phrase appears in three or more answers |
| `purse` | What happened to the money: `less`, `same`, `more`, `not more` |
| `most` | The most letters the answer may have |

`storyajar recall <world>` measures memory over a long record. It needs a `long.json` that says what to plant and what to ask, and a recorded conversation. The only one so far is Korean: `ROOT=examples/ko storyajar recall island`.

These tests call the model many times and use your quota. One run of `eval letters` reads about 1.6 million tokens.

## Languages

A world says nowhere which language it is in. If enough of `common` is Hangul, the Korean instructions are used. If it is mostly Han characters with next to no Hangul or kana, the Chinese ones are. If it has kana, the Japanese ones are. Everything else gets the English ones. The model answers in the language the player writes, so other languages work with the English instructions, though nobody has tested how well.

The Chinese instructions are written in simplified characters.

### One story in several languages

Put translations next to the original, named after the language:

```
duke-ransom/
  world.json        the original, in any language
  world.en.json
  world.zh.json
  world.ja.json
  art/              shared by all of them
```

The list shows one story. It opens in the language of the screen, or in the original if there is no such file. A saved story keeps the language it began in. The code only looks for languages that have a folder in `src/prompts`.

- Keep everything the program matches on the same as in the original: every `id`, whatever points to an `id`, `startsAt`, numbers, and the order and length of every list.
- `look` and `art.style` go only to the picture model. Copy them unchanged, or the pictures will count as out of date.
- The ids of stats, coins, gauges and traits are the exception. Players read them on the screen, so translate them. `cargo test --test lang` compares them by position.
- The program finds people in the text of places, events and acts by their `name`. Spell a name the same way everywhere.
- The introduction can be translated too. See below.

### Adding a language

To give a language its own instructions:

1. Copy `src/prompts/en` to a new folder and translate it. Keep every key and every `{name}`.
2. Add it to `LANGS` in `src/lang.rs`, and tell `Lang::of` how to recognise it.
3. Run `cargo test --test lang`. It reports missing keys and blanks.
4. For the bundled screen, translate `ui/ko.json` into `ui/<code>.json` and add the language to the list in the settings of `ui/index.html`. The browser's language picks it. The settings, or `?lang=ko` in the address, pick one by hand.

## The introduction on the bundled screen

Before a story starts, the bundled screen shows what it is about, who is in it and their pictures. A world works without any of this. To add it, put the world under its folder name in `ui/stories.json`, or in `ui/stories.local.json`, which git ignores, for a world you keep to yourself. Players read it before they begin, so keep secrets out.

```json
{ "letters": {
  "tagline": "Every morning, letters arrive with no sender",
  "genre": ["Mystery"], "tags": ["Island"], "rating": "All",
  "long": "A few short paragraphs.", "guide": ["A tip for the first turn."],
  "poster": "~poster", "places": [{ "id": "~post-office", "name": "Post office" }],
  "characters": { "jay": { "tags": ["Quick"], "text": "Who they are to you.", "quote": "One line they say.", "art": true, "moods": ["smile"] } }
} }
```

A translation goes in `ui/stories.<language>.json` in the same shape. It only needs the words that change. The rest, such as `poster`, `art` and `moods`, comes from `ui/stories.json`.

`poster`, `places[].id`, `art` and `moods` name files that are already in the world's `art` folder. Everything is optional.
