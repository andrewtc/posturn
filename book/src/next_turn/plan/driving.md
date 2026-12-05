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
SPDX-License-Identifier: MIT
-->
```rust,ignore
// Creating the host runs `set_up`, but doesn't call `play` until the first `step()`.
let mut host = Host::new(Rpg::from_save(&save)); // Host<Rpg>
let overworld_screen = OverworldScreen::open(&host, &ui); // Registers the UI's listeners and handlers.

loop {
   if host.step().is_ready() {
      break; // Game over: `host.output()` or `host.outcome()` says how it ended. (The RPG never gets here.)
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

## `step()`

`step(&mut self) -> Poll<()>`:

It reads the `Registry`'s [status](./coroutines.md#the-games-status) first:

- **If the game is [poisoned](#when-something-panics)**, `step()` panics immediately with one fixed message: "The game
  is poisoned and cannot be continued. HINT: Is the game awaiting a future that will never return?" A game is
  poisoned by a panic during an earlier `step()`, or by an abandoned request (a `request::Resume` dropped without being
  used).
- **If the game is over**, `step()` panics: "The game is over and cannot be continued."
- **If the game is waiting for an event or a request whose resume handles haven't all been used, `step()` does
  nothing** and returns `Poll::Pending`. The UI can call `step()` every frame without tracking the resume handles'
  state itself.
- **Otherwise it polls the game future once.** Within that single poll the game runs as far as it can: through any
  number of phases, and any number of emits and requests whose listeners and handlers resume immediately, until it
  either:
  - reaches an emit or a request where some listener or the handler keeps its resume handle, so the future returns
    `Pending` and `step()` returns `Poll::Pending`, or
  - [ends](#ending-the-game), by returning its `Output` or with `ctx.game_over(outcome).await`: `step()` keeps the
    output (if any), drops the game future, sets the status to `Over`, and returns `Poll::Ready(())`.
- **If the future returns `Pending` while the status is still `Running`**, the game awaited something posturn did not
  create (a timer, a channel, another executor's future). `step()` poisons the game and panics: with a no-op waker,
  nothing could ever wake it.
- Calling `step()` again after it has returned `Poll::Ready(())` panics, as above.

This also removes the [null input](../null_input.md) problem: the first `step()` takes no input, because the game
always _asks_ for input through a request.

## When something panics

**Decided:** a panic anywhere in the game (`play`, a hook, a phase body, an event listener, or a
request handler, all of which run inside `step()`) **propagates** out of `step()` to the UI loop, and **poisons** the
`Host`.

- While polling, `step()` holds a small guard. If the guard is dropped during an unwind (`std::thread::panicking()`), it
  sets the `Registry`'s status to `Poisoned`. No `catch_unwind` and no `UnwindSafe` bounds are involved.
- Every later `step()` panics immediately with the [poisoned-game message](./coroutines.md#the-games-status), instead
  of Rust's own "`async fn` resumed after panicking".
- `host.is_poisoned() -> bool` lets the UI check up front, e.g. to switch to an error screen. It is `true` whenever
  the status is `Poisoned`, including straight after a request is abandoned, before the next `step()`.
- Reading the game value (`host.game()`) is still allowed after poisoning, so a crash screen can show the
  last known state. The state may be partway through an update, which the docs will point out. Any `Ref`/`RefMut` guards
  held during the panic were released by the unwind, so no `RefCell` is left locked.
- A UI that wants to recover (say, return to the main menu) can wrap `step()` in `std::panic::catch_unwind` itself,
  drop the poisoned `Host`, and create a new one.
- Hooks are not isolated from each other: catching a panic in one hook and carrying on with the next would run the
  chain on a half-updated game value, after the panicking hook had already consumed its `next`. Event listeners aren't
  either: one that panics stops the listeners after it from being called.

With `panic = "abort"`, none of this applies: the process ends at the first panic.

## Ending the game

**Decided:** a game ends in one of two ways, depending on how it implements
[`Game`](./games.md#three-ways-to-end-or-not):

- **By returning** its `Output` from `play`. `step()` keeps the value, for `host.output()`.
- **With `ctx.game_over(outcome).await`**, if it implements `GameOver`, from anywhere it has a `game::Ctx`: its async
  function, a helper, a phase body, or a hook. The outcome is stored in the `Registry`, for `host.outcome()`.

A game that does neither (`type Output = Infallible;`, no `GameOver`) never ends. `GameOver` extends
`Game<Output = Infallible>`, so no game can do both.

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT
-->
```rust,ignore
impl<G: GameOver> game::Ctx<G> {
   /// Ends the game with `outcome`. Stores it, sets the status to `Over`, then waits forever: the `.await` never
   /// completes, because `step()` drops the game future instead of polling it again. Returns `!`, so it fits anywhere
   /// a value is expected.
   pub async fn game_over(&mut self, outcome: G::Outcome) -> ! {
      let _ = self.registry().outcome.set(Box::new(outcome)); // Can't already be set: nothing runs after this.
      *self.registry().status.borrow_mut() = Status::Over;
      match std::future::pending::<Infallible>().await {}
   }
}

impl<G: Game> Host<G> {
   /// Whether the game has ended, either way. Always `false` for a game that never ends.
   pub fn is_game_over(&self) -> bool;
   /// What `play` returned, once it has. Always `None` for a game that implements `GameOver`, whose
   /// `Output` is `Infallible`.
   pub fn output(&self) -> Option<&G::Output>;
}

impl<G: GameOver> Host<G> {
   /// The outcome the game handed to `ctx.game_over(outcome)`, once it has.
   pub fn outcome(&self) -> Option<&G::Outcome>;
}
```
<!-- SPDX-SnippetEnd -->

- **The outcome is checked at compile time.** `game_over` exists only on a `game::Ctx<G>` whose `G` implements
  `GameOver`, and takes that game's `G::Outcome`. A game that doesn't implement it has no `game_over` to call, and its
  `Host` has no `outcome()`.
- **A game that never ends** has neither: its `Output` is `Infallible`, so `play` can't return, and
  `Host::step()` never returns `Poll::Ready`. The UI ends it by dropping the `Host`.
- **A game that implements `GameOver` has exactly one way to end.** Its `play` can't return: it either loops forever
  or ends with `ctx.game_over(outcome).await`, whose type is `!`. (`!` isn't stable as an associated type yet, so
  `Output`, and with it `play`'s return type, is written `Infallible`, which `!` coerces to.)
- **A hook can end a `GameOver` game** with `ctx.game_over(outcome).await`, whatever its phase's `Output`. Nothing
  after it runs: not the rest of the hook, not the hooks or body still to come, and not `play`. A
  hook in a game that returns can't end it directly; it reports back through its phase's `Output`, and the main loop
  returns.
- **The UI sees the end as `Poll::Ready(())`** from the `step()` in which it happened, and from then on
  `host.is_game_over()` is `true`, and `host.output()` or `host.outcome()` is `Some`. The game future is dropped then,
  so `play`'s locals are freed, but the `Registry` lives on in the `Host`: the game value still shows the final
  state, for example the board.
- **The output and the outcome are borrowed,** like the game value: `output()` from the `Host`, `outcome()` from the
  `Registry`, which keeps it type-erased as a `Box<dyn Any>` in a `OnceCell` (the `Registry` can't name
  `G::Outcome`, which only exists when `G: GameOver`). `outcome()` downcasts it, which always succeeds: only
  `game_over` on a `game::Ctx<G>` fills it, with a `G::Outcome`. A UI that wants to keep either one clones it.
- **Stepping a finished game panics**, with "The game is over and cannot be continued." The game side needs no query:
  once the game has ended, no game code ever runs again.

## Why `Poll`?

**Decided:** `step()` returns the standard `std::task::Poll<()>` rather than a dedicated enum. It has exactly the right
shape: `Poll::Pending` while the game is waiting (or has just handed control over), and `Poll::Ready(())` once the game
is over. It's also familiar to anyone who knows Rust's `Future`s, which is fitting, since `step()` is a thin wrapper
around polling the game future.

It is `Poll<()>`, not `Poll<G::Output>`: a game that ends with `game_over` has an `Output` of `Infallible`, so its
`Poll` could never be `Ready`. Both ways of ending are reported the same way, and read afterwards with `output()` or
`outcome()`.

## One suspension at a time

A game waits on at most one event or request at a time, which is why one status is enough. This falls out of the
borrowing rule: every suspension point takes `&mut game::Ctx`, so two emits or requests can't be in flight at once (e.g.
inside a `join!`). Several listeners holding resume handles for the same event are still one wait. Simultaneous input
from several players is modeled as a single request whose response carries everyone's choices, or as sequential
requests. See [Future work](./future_work.md).
