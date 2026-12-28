# How people see you, turn by turn

`relation-graph.js` is one file with no libraries. It draws the player in the middle and everyone the engine has an entry for around them. Move to another turn and the graph becomes what it was then. Whoever changed that turn is marked, and the old and new words stand below.

## See it

```sh
UI=examples/relationships ./target/release/storyajar
```

Open <http://127.0.0.1:4317>. It opens a saved story, or starts an adventure if there is none, and you can play on from there. To rewind, go back to a turn, tick the box and send something else. <http://127.0.0.1:4317/?demo> shows a recorded one and uses no model.

## Put it in your own screen

Copy `relation-graph.js` into the folder of your screen.

```html
<script type="module" src="relation-graph.js"></script>
<relation-graph></relation-graph>
```

```js
const graph = document.querySelector("relation-graph");
graph.session = session;   // from GET /api/sessions/:id, or from the `session` row of an answer
```

Set `session` again whenever you get a new one. That covers new turns and rewinds. A reader on the last turn moves along with the story, and one who is looking at an old turn stays there unless a rewind removed it.

| | |
|---|---|
| `graph.session` | What the engine sends. The component uses `id`, `lang`, `cast`, `extras`, and `player`, `clock`, `ties` and `present` of each turn |
| `graph.turn` | The turn shown. Set it to move, for example when the reader scrolls your log |
| `turnchange` | Fires when the reader moves to another turn, with `event.detail.turn` |

Wait for the `session` row after an answer. The `done` row before it has the new turn, but nobody has read yet what changed in it.

**React 19** passes objects to custom elements as properties:

```jsx
import "./relation-graph.js";

export const People = ({ session, onTurn }) => <relation-graph session={session} onturnchange={e => onTurn(e.detail.turn)} />;
```

In React 18, set it through a ref: `useEffect(() => { ref.current.session = session; }, [session])`. Vue takes `<relation-graph :session.prop="session">` and Svelte 5 `<relation-graph {session}>`.

**Colours** follow `color-scheme` of your page. To set your own:

```css
relation-graph { --graph-ink: #222; --graph-dim: #666; --graph-paper: #fff; --graph-line: #ccc; --graph-accent: #a50; --graph-on-accent: #fff; }
```

The words are in English, Korean, Chinese and Japanese, by the language of the story.

## What it shows and what it doesn't

- A line to you is an entry the engine keeps: `bond` and `text` in `ties`. Only adventures have them.
- A dotted line joins two people near you who were there together in at least two turns since both had an entry. The component counts that from `present`. The engine doesn't record what two characters are to each other. [HOW.md](../../docs/HOW.md#is-there-an-ontology) says what it would take.
- People are matched by name. If the story first wrote "Rider" and later a name, those are two people here.
- A narrow screen holds fewer names in a row, three on a phone, so the graph grows taller with the cast. It was tried with up to 60 people.
