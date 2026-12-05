<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# Future work

Out of scope for `v0.4`, but the design should not rule these out.

- **Hook dependency language.** Priorities order hooks on a scale the game defines up front, which works when one
  game owns every layer. Independently written rules and mods could instead declare how their hooks relate to each
  other's (e.g. "run before the battle rules' hook for `TurnStartPhase`"), through a builder API or a procedural
  macro.
- **Simultaneous input.** Several outstanding suspensions at once (e.g. both players choosing in `RoShamBo`), each
  resumed independently and in any order.
- **Networking, replay, and saves.** An `async` state machine can't be serialized mid-turn, so these would work by
  logging event outputs and replaying them deterministically. This may require events and outputs to be
  `serde`-friendly.
- **`std` coroutines.** If the `Coroutine` trait is stabilized, consider whether it offers anything over `async fn`.
