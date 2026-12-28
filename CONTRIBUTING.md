# Contributing

Bug reports, languages and adapters are all welcome. Stories go to [storyajar.com](https://storyajar.com), not into this repository.

- **Report a bug** with what you did, what you expected and what happened. If a story went wrong, say which model you used. A session file holds everything you wrote, so read it before you attach it.
- **Change the code** by running `cargo test` first. It needs no model. A new rule needs a test that fails without it.
- **Change a prompt** in every language folder of `src/prompts`: `en`, `ko`, `zh` and `ja`. If you can't write all of them, say so and leave the rest to us. Say which model you tried it with, and paste a before and after.
- **Share a world** on [storyajar.com](https://storyajar.com/publish) or as a zip, not in a pull request. Git ignores everything in `worlds/` except the stories in the box. Share only what you wrote, or what is free to share: no worlds built on someone else's characters or setting.
- **Large changes:** open an issue first, so nobody writes something twice. [DESIGN.md](docs/DESIGN.md) says what the engine is meant to hold on to, and [ADAPTERS.md](docs/ADAPTERS.md) what belongs outside it.
