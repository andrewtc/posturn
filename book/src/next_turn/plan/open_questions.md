<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# Open questions

New questions that come up during implementation go here; decisions are recorded on the pages they affect.

## Can a game wrap another game?

Making `Registry`, `game::Ctx`, and `phase::Next` generic over the game type (so that
[`game()`](./games.md#borrowing-the-game) can return the game value) means a wrapper can't delegate to the game it
wraps: `IceAndRest<G>::set_up` receives a `&mut Registry<IceAndRest<G>>`, but `G::set_up` needs a `&mut Registry<G>`,
and `G::play` needs a `game::Ctx<G>`. Making them generic over the game's `Outcome` instead would let a wrapper with the
same outcome fit, but then `game()` couldn't return the game value.

For now, a game that accepts mods defines a trait for them and installs them during its own `set_up`, as the
[RPG](./example.md#a-mod-that-overrides-behavior) does. Mods and minigames written for any game can still be generic
over `G: Game`. Options if wrapping turns out to matter:

- **Keep it this way.** Wrapping was only ever shown for mods, which a game installing them handles just as well, and
  more explicitly.
- **A `Mod<G>` trait in `posturn`**, installed through `Host::new` or a builder, so that every game accepts mods the
  same way without defining its own trait.
- **Parameterize the game side by something both games share,** such as an associated type of `Game` naming the
  context's type. That would make a wrapper possible, at the cost of another associated type with no default.
