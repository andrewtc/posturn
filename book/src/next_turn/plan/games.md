<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# Defining a game

**Decided:** `Play` is replaced by a much smaller trait, `Game`. A type implementing `Game` holds the game's state
(board, players, turn...), starting with everything needed to start one game, and _is_ the game as far as `posturn` is
concerned: `Host<TicTacToe>` hosts a `TicTacToe`. It has two methods: `set_up`, optional, registers the game's initial
hooks, and `play`, an `async fn`, is the game itself, which `posturn` runs. What `play` returns is the game's `Output`.
After setup, the game value is [shared](#borrowing-the-game): the game borrows it (mutably) through its `game::Ctx`, and
the host application (immutably) through the `Host` and its callbacks.

A second, optional trait, `GameOver`, lets a game end from anywhere, with `ctx.game_over(outcome).await`, instead of by
returning.

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT
-->
```rust,ignore
// In `posturn::game`, and re-exported from the crate root and the prelude:

/// A game that `posturn` can host: its state, how to set it up, and how to play it.
#[expect(async_fn_in_trait)] // `posturn` is single-threaded: no caller needs `play`'s future to be `Send`.
pub trait Game: Sized + 'static {
   /// What `play` returns, which ends the game. `Infallible` for a game that never returns. Every game that implements
   /// `GameOver` must use it.
   type Output: 'static;

   /// Registers the game's initial hooks. Called once, by `Host::new`, before `play`. Does nothing by default.
   fn set_up(&mut self, registry: &mut Registry<Self>) {}

   /// The game itself. Called once, after `set_up`, with the game's one and only `game::Ctx`; nothing runs until the
   /// first `step()`. Takes no `self`: the game value is in the `Registry` by then, reached with `ctx.game()` and
   /// `ctx.game_mut()`.
   async fn play(ctx: game::Ctx<Self>) -> Self::Output;
}

/// Lets a game end from anywhere it has a `game::Ctx`, with `ctx.game_over(outcome).await`. Only for a game whose
/// `play` never returns, so that each game ends in one way at most.
pub trait GameOver: Game<Output = Infallible> {
   /// What the game ends with, handed over by `ctx.game_over(outcome)`.
   type Outcome: 'static;
}
```
<!-- SPDX-SnippetEnd -->

The intended usage is one game type per game, holding its state:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT
-->
```rust,ignore
pub mod tic_tac_toe {
   /// The game, and everything the UI may look at: the UI reads it with `host.game()`.
   pub struct TicTacToe {
      pub board: Board,
      pub turn: Player,
      /// Keeps `check_for_win` hooked for as long as the game lives.
      check_for_win: Option<Handle>,
   }

   impl TicTacToe {
      pub fn new(size: u16, first_player: Player) -> Self {
         TicTacToe { board: Board::new(size), turn: first_player, check_for_win: None }
      }
   }

   pub enum Outcome { Win(Player), Draw }

   impl Game for TicTacToe {
      type Output = Infallible; // `play` never returns: the game ends with `ctx.game_over(outcome)`.

      fn set_up(&mut self, registry: &mut Registry<Self>) {
         // The game value lives as long as the game, so the handle it keeps keeps the hook registered for good.
         // (`PlacePiecePhase` has `type Priority = ()`, so only registration order decides its hooks' order.)
         self.check_for_win = Some(registry.on_phase((), check_for_win));
      }

      // Written `-> Infallible`, as the trait says: an impl can't write `-> !` here. The body's type is `!`, which
      // coerces to it.
      async fn play(mut ctx: game::Ctx<Self>) -> Infallible {
         while !ctx.game().board.is_full() {
            // Each borrow of the game ends with its statement, before the next suspension.
            let player = ctx.game().turn;
            let cell = ctx.submit(ChooseCellRequest { player }).await;
            ctx.run(PlacePiecePhase { player, cell }, place_piece).await;
            ctx.game_mut().turn = player.other();
         }
         // A win ends the game earlier, from inside `check_for_win`.
         ctx.game_over(Outcome::Draw).await
      }
   }

   // Lets the game, and its hooks, call `ctx.game_over(outcome)`.
   impl GameOver for TicTacToe {
      type Outcome = Outcome;
   }

   /// The body of `PlacePiecePhase`.
   async fn place_piece(ctx: &mut game::Ctx<TicTacToe>, phase: PlacePiecePhase) {
      ctx.game_mut().board.place(phase.cell, phase.player);
      ctx.emit(PiecePlacedEvent { player: phase.player, cell: phase.cell }).await; // The UI animates it.
   }

   /// Hooked on every `PlacePiecePhase`: ends the game as soon as someone has won.
   async fn check_for_win(
      ctx: &mut game::Ctx<TicTacToe>, phase: PlacePiecePhase, next: phase::Next<PlacePiecePhase, TicTacToe>,
   ) {
      next.forward(ctx, phase).await; // Place the piece.
      // Finish with the borrow first: in an `if let`, it would last into the block, past `game_over`.
      let winner = ctx.game().board.winner();
      if let Some(winner) = winner {
         ctx.game_over(Outcome::Win(winner)).await;
      }
   }
}

let mut host = Host::new(TicTacToe::new(3, Player::X)); // Host<TicTacToe>
```
<!-- SPDX-SnippetEnd -->

`TicTacToe` needs nothing else to share its state: the UI draws `host.game().board` between steps, and its listeners
and handlers read the same board through the `host::Ctx` they receive.

## Three ways to end (or not)

**Decided:** how a game ends is a matter of style, so `posturn` supports each of these, and the compiler checks that a
game picks exactly one:

| The game... | `type Output` | `impl GameOver`? | Ends with | The UI reads |
| --- | --- | --- | --- | --- |
| never ends (the [RPG](./example.md)) | `Infallible` | no | nothing: the UI drops the `Host` | — |
| returns a result from `play` | the result's type, e.g. `Score` | no (it can't) | `return score` | `host.output()` |
| ends from anywhere, e.g. inside a hook (`TicTacToe`) | `Infallible` | yes, with its `Outcome` | `ctx.game_over(outcome).await` | `host.outcome()` |

- **A game that never ends** writes `type Output = Infallible;` and loops forever in `play`. Its
  `game::Ctx` has no `game_over`, and its `Host` never reports the game over.
- **A game that returns** names its result as `Output`, and `play` returns it, like any `async fn`. This
  suits a game whose end is decided in its main loop. A hook can't end such a game by itself: it has to report back
  through its phase's `Output`, for the main loop to `return`.
- **A game that implements `GameOver`** can end from anywhere it has a `game::Ctx`: `play`, a helper, a
  phase body, or a hook. Games often end in some arbitrary state, deep inside a phase, rather than where `play` could
  return a value. See [Ending the game](./driving.md#ending-the-game).

**`GameOver` extends `Game<Output = Infallible>`** so that a game can't do both. Implementing `GameOver` for a game
whose `Output` is anything else fails to compile ("type mismatch resolving `<Quiz as Game>::Output == Infallible`"), so
a `Host` never has to decide between an output and an outcome.

**Neither associated type has a default.** A default (`type Output = !;`) needs `associated_type_defaults`, and naming
`!` outside a function's return type needs `never_type`; neither is stable. So a game that never returns writes
`type Output = Infallible;`, and its `play` returns `Infallible` too: an impl must match the trait's `-> Self::Output`,
so it can't write `-> !`. Its body still has type `!` (a `loop`, or `ctx.game_over(..).await`), which coerces. A free
helper that never returns can still be an `async fn` returning `!`. Once both features are stable, `Output` can
default to `!`, and `GameOver` can extend `Game<Output = !>`.

## What `Host::new` does

`Host::new<G: Game>(game: G) -> Host<G>`:

1. Creates an empty `Registry<G>` by value.
2. Calls `game.set_up(&mut registry)`. The game registers its initial hooks, and can keep their handles in its own
   fields.
3. Moves the game value into the `Registry`.
4. Moves the `Registry` into an `Rc<Registry<G>>`. Nobody can get a `&mut Registry` back out of a shared `Rc`. (Hooks
   can still be registered: registering one takes only `&self`.)
5. Creates the game's one and only `game::Ctx<G>`, wrapping a clone of that `Rc`. The `Host` keeps the other `Rc`.
6. Calls `G::play` with it, and pins and boxes the future inside the `Host`. Nothing is polled until the first
   [`step()`](./driving.md).

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT
-->
```rust,ignore
// In `Host::new`:
let mut registry = Registry::new();
game.set_up(&mut registry);
registry.game = Some(RefCell::new(game));
let registry = Rc::new(registry);
let play = Box::pin(G::play(game::Ctx(Rc::clone(&registry))));
```
<!-- SPDX-SnippetEnd -->

## Borrowing the game

**Decided:** the game value is the state the game shares with the host application. `Host::new` moves it into the
`Registry`, in a `RefCell` of its own, right after `set_up`. From then on it is borrowed **mutably through the game's
`game::Ctx`**, and **immutably through the `Host`** and through the `host::Ctx` that listeners and handlers receive,
under [the borrowing rule](./host.md#the-borrowing-rule):

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT
-->
```rust,ignore
impl<G: Game> game::Ctx<G> {
   pub fn game(&self) -> Ref<'_, G>;
   pub fn game_mut(&self) -> RefMut<'_, G>;
}

impl<'a, G: Game> host::Ctx<'a, G> {
   pub fn game(&self) -> Ref<'a, G>;
}

impl<G: Game> Host<G> {
   pub fn game(&self) -> Ref<'_, G>;
}

// In the game, between suspensions:
ctx.game_mut().turn = player.other();
// In the UI, between steps:
ui.draw_board(&host.game().board);
// In a listener or handler:
let turn = ctx.game().turn;
```
<!-- SPDX-SnippetEnd -->

- **`play` takes no `self`.** If it held `&mut self` for the whole game, the UI couldn't borrow the game in between,
  and nothing could stop it trying except a runtime panic. Through `ctx.game_mut()`, each borrow lasts only until the
  next suspension, and holding one across an `.await` is a compile error (`E0502`). A prototype confirmed this, and
  that `host.game()` held across `step()` is one too.
- **`set_up` still takes `&mut self`.** It runs before the game is shared, so it changes the game directly; no context
  exists yet that could borrow it.
- **The game outlives `play`.** It stays in the `Registry` after the game ends, so the UI can show its final state.
- **The UI sees what the game's fields let it see.** Every field is readable by the UI through `game()`, subject to
  Rust's own visibility: a private field can only be read from the game's own module. State the UI should never see
  lives in `play`'s locals instead.
- **One `RefCell` for the whole game.** Two overlapping borrows, one of them mutable, panic. That is rarely a problem,
  since a borrow normally lasts one statement; a game made of parts that need borrowing independently can split its
  state into [modules](../../modules.md) instead, once they exist.

## `Registry`

The `Registry<G>` (renamed `Game` for a while, now back to its name in `src/`) holds all shared state (its fields are
listed under [Inside the `Registry`](./host.md#inside-the-registry)). It's mostly internal to the `Host`: the user only
ever sees it as `&mut Registry<Self>` during `set_up`, where its job is registering the game's initial hooks. (With the
optional `module` feature, it also inserts the game's [modules](../../modules.md#inserting-modules) there.)

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT
-->
```rust,ignore
impl<G: Game> Registry<G> {
   /// Registers a hook for a phase type, and returns the handle that keeps it registered. See "Phases and hooks".
   pub fn on_phase<P: Phase, F>(&self, priority: P::Priority, hook: F) -> Handle where
      F: AsyncFn(&mut game::Ctx<G>, P, phase::Next<P, G>) -> P::Output + 'static;
}
```
<!-- SPDX-SnippetEnd -->

**Hooks are not restricted to setup.** Registering during setup is just the earliest chance; the game can register
more at any time through `game::Ctx` (see [Phases and hooks](./phases.md#hooks-form-a-chain)). A hook the game
registers during setup keeps its [handle](./events.md#handles) in a field of the game value, which lives exactly as
long as the game. Event listeners and request handlers are never registered here: they belong to the UI, which
registers them on the `Host` ([Handing control to the UI](./ui_handlers.md)).

`set_up` only _borrows_ the `Registry`, and the game is `'static`, so it can't keep the borrow in one of its fields for
`play` to use; trying to fails to compile with "lifetime may not live long enough".

## Why two methods?

**Decided:** setting up and playing are separate methods, called in that order. `set_up` runs while the game is still
a plain value, before anything else can see it, and `play` once it is shared. `play` needs a `game::Ctx`, which can't
exist until the game value is in the `Registry`, so `Host::new` creates it in between, exactly once. Whatever `set_up`
leaves in the game's fields is there for `play`, through `ctx.game()`. A game with no hooks to register up front leaves
`set_up` out, and gets the default, which does nothing.

**`play` is an `async fn` in a trait** (stable since Rust 1.75). The `async_fn_in_trait` lint warns that callers can't
require its future to be `Send`; `posturn` never needs that, so the trait silences the lint where it is defined, and
implementors see nothing.

## Consequences

- **Everything that can see the game is generic over the game type.** `Play`'s `Event` and `Input` associated types
  are gone, replaced by individual [event and request types](./events.md) (and [phase types](./phases.md)). What
  remains is the game type itself: `Host<G>`, `Registry<G>`, `game::Ctx<G>`, `host::Ctx<'_, G>`, and
  `phase::Next<P, G>` all name it, so that `game()` returns a `G`, and `ctx.game_over(outcome)` exists exactly when
  `G: GameOver`, and takes a `G::Outcome`. The resume handles and the message traits don't depend on it.
- **Code that runs inside the game names the game, or is generic over it.** The RPG's helpers take
  `&mut game::Ctx<Rpg>`. A helper meant for any game, such as a reusable minigame or a mod's hooks, is generic:
  `async fn play<G: Game>(ctx: &mut game::Ctx<G>)`. It then can't name the game's fields, or call `game_over` unless it
  asks for `G: GameOver<Outcome = ..>`. (Generic code with state of its own is what [modules](../../modules.md) are
  for.)
- **State is shared through the game value.** Its fields can be read by the UI; `play`'s local variables are the
  game's only truly private state. See [Borrowing the game](#borrowing-the-game).
- **`handle_event` is gone.** Presenting events is done by the UI's [listeners](./ui_handlers.md), of which there can
  be many, and changing the game's behavior from the inside by [hooks](./phases.md).
- **Helpers that can suspend take `&mut game::Ctx`.** Sub-games compose naturally: a battle minigame is just another
  `async fn` that the overworld awaits with `battle::play(&mut ctx).await`, and can return a result of its own. The
  `&mut game::Ctx` in its signature tells the reader that it may suspend.
- **A game can't wrap another game.** `Registry<Wrapper<G>>` isn't a `Registry<G>`, so a wrapper's `set_up` can't
  hand its registry to the game it wraps. A game that accepts mods installs them itself; see [A mod that overrides
  behavior](./example.md#a-mod-that-overrides-behavior) and [Open questions](./open_questions.md).
- **"New Game" is `Host::new(game)` again**, with a fresh game value.
