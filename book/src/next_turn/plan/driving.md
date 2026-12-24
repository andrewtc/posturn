<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# Driving the game

The UI drives the game by hand through its `Host<G>`, which owns the pinned, boxed game future and polls it with a
no-op waker.

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// Creating the host runs `set_up`, but doesn't call `play` until the first `step()`.
let mut host = Host::new(Rpg::from_save(&save)); // Host<Rpg>
let overworld_screen = OverworldScreen::open(&mut host, &ui); // Registers the UI's handlers.

loop {
   match host.step() {
      Step::Unhandled(unhandled) => log::debug!("{unhandled:?}"), // Dropped: the game gets `None`.
      Step::Waiting => {}
      Step::GameOver => break, // `host.outcome()` says how it ended. (The RPG never gets here.)
   }

   // Between steps the UI may borrow the game freely...
   let rpg = host.game();
   ui.borrow_mut().update_and_render(&rpg.overworld); // ...and may use a stored resume handle.
   // ...but `rpg` must be dropped before the next `step()`, or this won't compile.
}
```
<!-- SPDX-SnippetEnd -->

"New Game" means dropping the `Host` (which drops the game future, its `game::Ctx`, and the game value) and
creating a new one from a fresh game value.

## `step()` and `try_step()`

`step(&mut self) -> Step` (see [Why `Step`?](#why-step)):

It reads the `State`'s [status](./coroutines.md#the-games-status) first:

- **If the game is [poisoned](#when-something-panics)**, `step()` panics immediately with one fixed message: "The game
  is poisoned and cannot be continued. HINT: Is the game awaiting a future that will never return?" A game is
  poisoned by a panic during an earlier `step()`, or by awaiting a future `posturn` didn't create.
- **If the game is over**, `step()` panics: "The game is over and cannot be continued."
- **Otherwise it polls the game future once,** after setting the status to `InProgress` on the first `step()` (the
  status was `NotStarted`). While the game waits for an event, `emit` itself [checks at each
  poll](./coroutines.md#waiting-by-polling) whether the resume handle is gone, and returns `Pending` at once if it
  isn't, so the UI can call `step()` every frame without tracking the resume handle itself. Within that single poll the
  game runs as far as it can: through any number of phases, and any number of emits whose handlers answer immediately,
  until it either:
  - reaches an emit whose handler keeps its resume handle, so the future returns
    `Pending` and `step()` returns `Step::Waiting`,
  - reaches an emit with no handler, which sets the status to `Unhandled`, with the event and its resume handle inside,
    so the future returns `Pending`, and `step()` swaps the status for `Waiting` and returns `Step::Unhandled`, or
  - [ends](#ending-the-game), by returning its `Outcome` or with `ctx.game_over(outcome).await`: `step()` drops the
    game future, makes sure the status is `Over` (setting it, with the outcome, if `play` returned), and returns
    `Step::GameOver`.
- **If the future returns `Pending` while the status is `InProgress`** (rather than `Waiting` or `Unhandled`), the game awaited
  something posturn did not create (a timer, a channel, another executor's future). `step()` poisons the game and
  panics: with a no-op waker, nothing could ever wake it.
- Calling `step()` again after it has returned `Step::GameOver` panics, as above.

This also removes the [null input](../null_input.md) problem: the first `step()` takes no input, because the game
always _asks_ for input through an event.

**Decided: `try_step()` returns an error where `step()` would refuse to run.** A UI that would rather branch than
panic (say, to show a "game over" or crash screen from the same place it steps) calls `try_step()` instead:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In `posturn::host`:

/// Why `Host::try_step` refused to run the game.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum StepError {
   /// The game is poisoned, by a panic or by awaiting a foreign future. `Display` gives the poisoned-game message.
   Poisoned,
   /// The game is over: an earlier step returned `Step::GameOver`.
   GameOver,
}

impl std::error::Error for StepError {}

impl<G: Game> Host<G> {
   /// Like `step()`, but returns `Err` instead of panicking when the game is poisoned or over.
   pub fn try_step(&mut self) -> Result<Step, StepError>;

   /// `try_step()`, panicking with the error's message.
   pub fn step(&mut self) -> Step {
      self.try_step().unwrap_or_else(|error| panic!("{error}"))
   }
}
```
<!-- SPDX-SnippetEnd -->

- **`StepError`'s `Display` is the panic message:** the [poisoned-game message](./coroutines.md#the-games-status)
  for `Poisoned`, and "The game is over and cannot be continued." for `GameOver`. So `step()` panics exactly as
  described above.
- **`try_step()` only turns those two refusals into errors.** A panic inside the game still propagates out of it
  (and poisons the `Host`), and so does the panic for a foreign `Pending`, which poisons it first: both are bugs in
  the game, not states the UI should branch on. The next `try_step()` then returns `Err(StepError::Poisoned)`.
- **Checking first works too.** `host.is_poisoned()` and `host.is_game_over()` answer the same
  questions before stepping; `try_step()` saves a UI from checking and stepping separately.

## When something panics

**Decided:** a panic anywhere in the game (`play`, a hook, a phase body, or an event handler, all of
which run inside `step()`) **propagates** out of `step()` to the UI loop, and **poisons** the
`Host`.

- While polling, `step()` holds a small guard. If the guard is dropped during an unwind (`std::thread::panicking()`), it
  sets the `State`'s status to `Poisoned`. No `catch_unwind` and no `UnwindSafe` bounds are involved.
- Every later `step()` panics immediately with the [poisoned-game message](./coroutines.md#the-games-status), instead
  of Rust's own "`async fn` resumed after panicking".
- `host.is_poisoned() -> bool` lets the UI check up front, e.g. to switch to an error screen. It is `true` whenever
  the status is `Poisoned`, including after the `step()` that poisoned it. `try_step()`
  returns `Err(StepError::Poisoned)` in the same cases, instead of panicking.
- Reading the game value (`host.game()`) is still allowed after poisoning, so a crash screen can show the
  last known state. The state may be partway through an update, which the docs will point out. Any `Ref`/`RefMut` guards
  held during the panic were released by the unwind, so no `RefCell` is left locked.
- A UI that wants to recover (say, return to the main menu) can wrap `step()` in `std::panic::catch_unwind` itself,
  drop the poisoned `Host`, and create a new one.
- Hooks are not isolated from each other: catching a panic in one hook and carrying on with the next would run the
  chain on a half-updated game value, after the panicking hook had already consumed its `next`.

With `panic = "abort"`, none of this applies: the process ends at the first panic.

## Ending the game

**Decided:** a game ends with its [`Outcome`](./games.md#three-ways-to-end-or-not), in one of two ways:

- **By returning** it from `play`. `step()` sets the status to `Over(outcome)`.
- **With `ctx.game_over(outcome).await`**, from anywhere it has a `game::Ctx`: its async function, a helper, a phase
  body, or a hook. It sets the status to `Over(outcome)` itself.

Either way, `host.outcome()` reads it afterwards. A game whose `Outcome` is `Infallible` can do neither, and never ends.

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
impl<G: Game> game::Ctx<G> {
   /// Ends the game with `outcome`. Sets the status to `Over(outcome)`, then waits forever: the `.await` never
   /// completes, because `step()` drops the game future instead of polling it again. Returns `!`, so it fits anywhere
   /// a value is expected.
   pub async fn game_over(&mut self, outcome: G::Outcome) -> ! {
      self.0.borrow_mut().status = Status::Over(outcome);
      match std::future::pending::<Infallible>().await {}
   }
}

impl<G: Game> Host<G> {
   /// Whether the game has ended, either way. Always `false` for a game that never ends.
   pub fn is_game_over(&self) -> bool;
   /// Borrows what the game ended with, once it has: what `play` returned, or what it handed to `ctx.game_over`.
   /// Always `None` for a game that never ends.
   pub fn borrow_outcome(&self) -> Option<Ref<'_, G::Outcome>>;
   /// A copy of what the game ended with, once it has. Only for an `Outcome` that is `Copy`; any other is read with
   /// `borrow_outcome()`.
   pub fn outcome(&self) -> Option<G::Outcome> where G::Outcome: Copy {
      self.borrow_outcome().map(|outcome| *outcome)
   }
}

// `borrow_outcome()` borrows it out of `Over`:
Ref::filter_map(self.state.borrow(), |state| match &state.status {
   Status::Over(outcome) => Some(outcome),
   _ => None,
}).ok()
```
<!-- SPDX-SnippetEnd -->

- **The outcome is checked at compile time.** `game_over` takes the game's `G::Outcome`, the same type `play` returns,
  so the game can't end with anything else. A game that never ends has an `Outcome` of `Infallible`: `play` can't
  return, there is no value to hand `game_over`, and `Host::step()` never returns `Step::GameOver`. The UI ends it by
  dropping the `Host`.
- **A hook can end the game** with `ctx.game_over(outcome).await`, whatever its phase's `Output`. Nothing after it
  runs: not the rest of the hook, not the hooks or body still to come, and not `play`. `game_over` returns `!`, so it
  fits anywhere a value is expected.
- **The UI sees the end as `Step::GameOver`** from the `step()` in which it happened, and from then on
  `host.is_game_over()` is `true`, and `host.borrow_outcome()` (and `host.outcome()`) is `Some`. The game future is
  dropped then, so `play`'s locals are freed, but the `State` lives on in the `Host`: the game value still shows the
  final state, for example the board.
- **The outcome is borrowed** from the status, like the game value, through the `State`'s `RefCell`: `Over` holds it
  fully typed, so neither query needs a downcast. `borrow_outcome()` returns a `Ref`, which the UI drops before the next
  `step()`. `outcome()` copies the outcome out instead, for the common case of a small `Copy` outcome, such as a `Score`
  or `TicTacToe`'s `Outcome`, so the UI never holds a borrow. A UI that wants to keep an outcome that isn't `Copy`
  clones it from `borrow_outcome()`.
- **Stepping a finished game panics**, with "The game is over and cannot be continued." (`try_step()` returns
  `Err(StepError::GameOver)` instead.) The game side needs no query: once the game has ended, no game code ever runs
  again.

## Why `Step`?

**Decided:** `step()` returns its own enum, `host::Step`, rather than `std::task::Poll<()>`. `Poll` has only two
cases, and a step can end in three ways that the UI handles differently: the game emitted an event nobody handles,
which the UI receives; it is waiting on a resume handle someone already holds; or it is over.

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In `posturn::host`:

/// How a `Host::step()` ended.
#[must_use = "a `Step` may hold an event nobody handles, and says when the game is over"]
pub enum Step {
   /// The game emitted an event with no handler, and waits for its resume handle. Dropping it lets the event go.
   Unhandled(event::Unhandled),
   /// The game waits for a resume handle that a handler, or the UI, still holds.
   Waiting,
   /// The game ended in this step. `borrow_outcome()` and `outcome()` say how.
   GameOver,
}
```
<!-- SPDX-SnippetEnd -->

- **`Step` is public and `'static`,** unlike the [status](./coroutines.md#the-games-status), which is private. It has no
  lifetime and no type parameter, so the UI can keep one without holding on to the `Host`. `GameOver` doesn't carry the outcome: a `Ref` to it would keep
  the `Host` borrowed in every arm of the `match`, because a `Ref` runs code when it drops. Without one, every arm can
  use the `Host` freely, and the `GameOver` arm reads the outcome with `host.borrow_outcome()` or `host.outcome()`.
- **An `event::Unhandled` holds the game like an `event::Resume` does,** since there is one inside it. Until it is
  dropped, or its `Resume` is answered or dropped, every `step()` returns `Waiting`.
- **The outcome stays in the status,** where `borrow_outcome()` can borrow it as often as the UI likes, instead of
  being handed over once by the `step()` that ended the game.

## One suspension at a time

A game waits on at most one event at a time, which is why one status is enough. This falls out of the borrowing rule:
every suspension point takes `&mut game::Ctx`, so two emits can't be in flight at once (e.g. inside a `join!`).
Simultaneous input from several players is modeled as a single event whose response carries everyone's choices, or as
sequential events. See [Future work](./future_work.md).
