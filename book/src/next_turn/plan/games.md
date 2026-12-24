<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# Defining a game

**Decided:** `Play` is replaced by a much smaller trait, `Game`. A type implementing `Game` holds the game's state
(board, players, turn...), starting with everything needed to start one game, and _is_ the game as far as `posturn` is
concerned: `Host<TicTacToe>` hosts a `TicTacToe`. It has one method, `play`, an `async fn`: the game itself, which
`posturn` runs. What the game ends with is its `Outcome`. Every game also [sets itself up](#setting-up) before playing,
by implementing `SetUp`, or `TrySetUp` if setting up can fail.
After setup, the game value is [shared](#borrowing-the-game): the game borrows it (mutably) through its `game::Ctx`, and
the host application (immutably) through the `Host` and its callbacks.

A game ends by returning its `Outcome` from `play`, or from anywhere it has a `game::Ctx`, by handing it to
`ctx.game_over(outcome).await`. See [Three ways to end (or not)](#three-ways-to-end-or-not).

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In `posturn::game`, and re-exported from the crate root and the prelude:

/// A game that `posturn` can host: its state, and how to play it. How to set it up is `SetUp` or `TrySetUp`.
#[expect(async_fn_in_trait)] // `posturn` is single-threaded: no caller needs `play`'s future to be `Send`.
pub trait Game: Sized + 'static {
   /// What the game ends with: what `play` returns, and what `ctx.game_over(outcome)` takes. `Infallible` for a game
   /// that never ends.
   type Outcome: 'static;

   /// The game itself. Called once, after setting up, with the game's one and only `game::Ctx`; nothing runs until the
   /// first `step()`. Takes no `self`: the game value is in the `State` by then, reached with `ctx.game()` and
   /// `ctx.game_mut()`.
   async fn play(ctx: game::Ctx<Self>) -> Self::Outcome;
}
```
<!-- SPDX-SnippetEnd -->

The intended usage is one game type per game, holding its state:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
pub mod tic_tac_toe {
   /// The game can't continue until `player` picks a cell. The UI answers with the cell.
   #[derive(Debug)]
   pub struct ChooseCellEvent { pub player: Player }
   impl Event for ChooseCellEvent { type Response = Cell; }

   /// A piece was placed. The UI may animate it before answering with `()`.
   #[derive(Debug)]
   pub struct PiecePlacedEvent { pub player: Player, pub cell: Cell }
   impl Event for PiecePlacedEvent { type Response = (); }

   /// The game, and everything the UI may look at: the UI reads it with `host.game()`.
   pub struct TicTacToe {
      pub board: Board,
      pub turn: Player,
   }

   impl TicTacToe {
      pub fn new(size: u16, first_player: Player) -> Self {
         TicTacToe { board: Board::new(size), turn: first_player }
      }
   }

   #[derive(Clone, Copy)]
   pub enum Outcome { Win(Player), Draw }

   impl Game for TicTacToe {
      type Outcome = Outcome;

      async fn play(mut ctx: game::Ctx<Self>) -> Outcome {
         while !ctx.game().board.is_full() {
            // Each borrow of the game ends with its statement, before the next suspension.
            let player = ctx.game().turn;
            // The UI asks the player. The game can't go on without a cell.
            let cell = ctx.emit(ChooseCellEvent { player }).await.expect("the UI should answer `ChooseCellEvent`");
            ctx.game_mut().board.place(cell, player);
            ctx.emit(PiecePlacedEvent { player, cell }).await; // The UI animates it.

            // No `.await` in this block, so the borrow may last into it.
            if let Some(winner) = ctx.game().board.winner() {
               return Outcome::Win(winner);
            }
            ctx.game_mut().turn = player.other();
         }
         Outcome::Draw
      }
   }

   impl SetUp for TicTacToe {} // No hooks to register.
}

let mut host = Host::new(TicTacToe::new(3, Player::X)); // Host<TicTacToe>
```
<!-- SPDX-SnippetEnd -->

`TicTacToe` needs nothing else to share its state: the UI draws `host.game().board` between steps, answers each
`ChooseCellEvent` with the cell the player picked, and animates each `PiecePlacedEvent`. Its handlers read the same
board through the `host::Ctx` they receive. (Changing a game's behavior from the inside, with phases and
hooks, is shown in the [worked example](./example.md).)

## Three ways to end (or not)

**Decided:** how a game ends is a matter of style, so `posturn` supports each of these, with one associated type,
`Outcome`:

| The game... | `type Outcome` | Ends with | The UI reads |
| --- | --- | --- | --- |
| never ends (the [RPG](./example.md)) | `Infallible` | nothing: the UI drops the `Host` | — |
| returns a result from `play` (`TicTacToe`) | the result's type, e.g. `Outcome` | `return outcome` | `host.outcome()` |
| ends from anywhere, e.g. inside a hook | e.g. `Score` | `ctx.game_over(outcome).await` | `host.outcome()` |

- **A game that never ends** writes `type Outcome = Infallible;` and loops forever in `play`. Its `game::Ctx` still has
  `game_over`, but there is no `Infallible` to call it with, and its `Host` never reports the game over.
- **A game that returns** returns its `Outcome` from `play`, like any `async fn`. This suits a game whose end is
  decided in its main loop.
- **A game can also end from anywhere** it has a `game::Ctx`: `play`, a helper, a phase body, or a hook. Games often
  end in some arbitrary state, deep inside a phase, rather than where `play` could return a value. See [Ending the
  game](./driving.md#ending-the-game).

The last two mix freely: a game can return its `Outcome` from `play` in the usual case, and end early with
`ctx.game_over(outcome)` from a hook.

**Decided: one `Outcome` for both ways of ending.** What `play` returns and what `game_over` takes are the same type, so
once the game is over, the `State`'s [status](./coroutines.md#the-games-status) holds it as `Over(G::Outcome)`: fully
typed, with no downcast, and no slot that is empty until the game ends. The `Host` has one query for it,
`borrow_outcome()` (or `outcome()`, which copies a `Copy` outcome), whichever way the game ended. (A separate, opt-in
trait for ending from anywhere would make `Over`'s type depend on whether a game implements that trait. Stable Rust can
only express that through another associated type on `Game`, which would defeat the point of a separate trait.)

**`Outcome` has no default.** A default (`type Outcome = !;`) needs `associated_type_defaults`, and naming `!` outside
a function's return type needs `never_type`; neither is stable. So a game that never ends writes
`type Outcome = Infallible;`, and its `play` returns `Infallible` too: an impl must match the trait's
`-> Self::Outcome`, so it can't write `-> !`. Its body still has type `!` (a `loop`), which coerces. A free helper
that never returns can still be an `async fn` returning `!`. Once both features are stable, `Outcome` can default to
`!`.

## Setting up

**Decided:** setting up is a trait of its own, `SetUp`, and a game whose setup can fail implements `TrySetUp` instead.
Every `TrySetUp` game is also a `SetUp` game, through a blanket impl that panics on failure. `Host::new` requires
`SetUp`, and `Host::try_new` requires `TrySetUp`, so every game implements one of the two. A game with nothing to set
up writes `impl SetUp for MyGame {}`, and gets the default, which does nothing.

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In `posturn::game`, and re-exported from the crate root and the prelude:

/// A game that sets itself up before playing, and always succeeds. What `Host::new` requires.
pub trait SetUp: Game {
   /// Registers the game's initial hooks. Called once, by `Host::new`, before `play`. Does nothing by default.
   fn set_up(&mut self, _state: &mut State<Self>) {}
}

/// A game whose setup can fail (loading its data, say). What `Host::try_new` requires.
pub trait TrySetUp: SetUp {
   /// Why setting up failed. `Debug`, so that `set_up` can include it in its panic message.
   type Error: Debug + 'static;

   /// Registers the game's initial hooks, or fails. Called once, by `Host::try_new` (or by `Host::new`, through
   /// `set_up`), before `play`.
   fn try_set_up(&mut self, state: &mut State<Self>) -> Result<(), Self::Error>;
}

/// A game that can fail to set up can still be passed to `Host::new`, which panics if it does.
impl<G: TrySetUp> SetUp for G {
   fn set_up(&mut self, state: &mut State<Self>) {
      self.try_set_up(state)
         .unwrap_or_else(|error| panic!("Failed to set up '{}' game: {error:?}", type_name::<G>()));
   }
}

// In `posturn::host`:

impl<G: SetUp> Host<G> {
   /// Sets up the game, panicking if that fails, and hosts it.
   pub fn new(game: G) -> Self;
}

impl<G: TrySetUp> Host<G> {
   /// Sets up the game and hosts it, or returns why setting up failed. On failure, the game value is dropped, and
   /// with it the handles of any hooks it registered.
   pub fn try_new(game: G) -> Result<Self, G::Error>;
}
```
<!-- SPDX-SnippetEnd -->

- **Setup can't be skipped by mistake.** `Host::new` can't tell by itself whether a game implements `SetUp` (that
  would need specialization), so it requires it. A constructor that accepted any `Game` would silently skip the setup
  of a game that has one.
- **One way to set up per game.** A game that implements both `SetUp` and `TrySetUp` conflicts with the blanket impl
  (`E0119`). A game's own crate can still implement `SetUp` for its own type, since the orphan rules guarantee that
  no other crate can implement `TrySetUp` for it.
- **`TrySetUp` requires `SetUp`,** which the blanket impl provides, so a game only ever implements one of the two.
  The cycle is fine for the trait solver, and code generic over `G: TrySetUp` can call `set_up` as well as
  `try_set_up`.
- **Whether setup can fail is the game's choice.** A game whose setup always succeeds implements `SetUp`, with no
  `Result` to unwrap. One that can fail implements `TrySetUp`: `Host::try_new` hands the error to the host
  application, which can show it and carry on, and `Host::new` panics with a message naming the game type and the
  error.

## What `Host::new` does

`Host::new<G: SetUp>(game: G) -> Host<G>`:

1. Creates an empty `State<G>` by value.
2. Calls `game.set_up(&mut state)`. The game registers its initial hooks, and can keep their handles in its own
   fields.
3. Moves the game value into the `State`.
4. Moves the `State` into an `Rc<RefCell<State<G>>>`. From then on it is only borrowed through the `RefCell`,
   under [the borrowing rule](./host.md#the-borrowing-rule).
5. Creates the game's one and only `game::Ctx<G>`, wrapping a clone of that `Rc`. The `Host` keeps the other `Rc`.
6. Calls `G::play` with it, and pins and boxes the future inside the `Host`. Nothing is polled until the first
   [`step()`](./driving.md).

`Host::try_new` does the same, but calls `game.try_set_up(&mut state)` in step 2, and returns its error, if any,
before going on. Steps 3 to 6 are shared, in a private `Host::from_raw_parts(game, state)` that both constructors
call.

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In `Host::new`:
let mut state = State::new();
game.set_up(&mut state);
state.game = Some(game);
let state = Rc::new(RefCell::new(state));
let play = Box::pin(G::play(game::Ctx(Rc::clone(&state))));
```
<!-- SPDX-SnippetEnd -->

## Borrowing the game

**Decided:** the game value is the state the game shares with the host application. `Host::new` moves it into the
`State`, right after `set_up`, and the `State` into its one `RefCell`. From then on it is borrowed **mutably
through the game's `game::Ctx`**, and **immutably through the `Host`** and through the `host::Ctx` that event handlers
receive, under [the borrowing rule](./host.md#the-borrowing-rule):

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
impl<G: Game> game::Ctx<G> {
   /// `Ref::map` of a borrow of the whole `State`; `game_mut` likewise, with `RefMut::map`.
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
// In an event handler:
let turn = ctx.game().turn;
```
<!-- SPDX-SnippetEnd -->

- **`play` takes no `self`.** If it held `&mut self` for the whole game, the UI couldn't borrow the game in between,
  and nothing could stop it trying except a runtime panic. Through `ctx.game_mut()`, each borrow lasts only until the
  next suspension, and holding one across an `.await` is a compile error (`E0502`), and so is holding
  `host.game()` across `step()`.
- **`set_up` still takes `&mut self`.** It runs before the game is shared, so it changes the game directly; no context
  exists yet that could borrow it.
- **The game outlives `play`.** It stays in the `State` after the game ends, so the UI can show its final state.
- **The UI sees what the game's fields let it see.** Every field is readable by the UI through `game()`, subject to
  Rust's own visibility: a private field can only be read from the game's own module. State the UI should never see
  lives in `play`'s locals instead.
- **One `RefCell` for the whole `State`.** Two overlapping borrows on the game side, one of them mutable, panic.
  That is rarely a problem, since a borrow normally lasts one statement; a game made of parts that need borrowing
  independently can split its state into [modules](../../modules.md) instead, once they exist. A borrow of the game
  value can never collide with `posturn`'s own: see [the borrowing rule](./host.md#the-borrowing-rule).

## `State`

The `State<G>` holds all shared state (its fields are
listed under [Inside the `State`](./host.md#inside-the-state)). It's mostly internal to the `Host`: the user only
ever sees it as `&mut State<Self>` during `set_up`, where its job is registering the game's initial hooks. (With the
optional `module` feature, it also inserts the game's [modules](../../modules.md#inserting-modules) there.)

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
impl<G: Game> State<G> {
   /// Registers a hook for a phase type, and returns the handle that keeps it registered. See "Phases and hooks".
   pub fn on_phase<P: Phase, F>(&mut self, priority: P::Priority, hook: F) -> Handle where
      F: AsyncFn(&mut game::Ctx<G>, P, phase::Next<P, G>) -> P::Output + 'static;
}
```
<!-- SPDX-SnippetEnd -->

**Hooks are not restricted to setup.** Registering during setup is just the earliest chance; the game can register
more at any time through `game::Ctx` (see [Phases and hooks](./phases.md#hooks-form-a-chain)). A hook the game
registers during setup keeps its [handle](./events.md#handles) in a field of the game value, which lives exactly as
long as the game. Event handlers are never registered here: they belong to the UI, which
registers them on the `Host` ([Handing control to the UI](./ui_handlers.md)).

`set_up` only _borrows_ the `State`, and the game is `'static`, so it can't keep the borrow in one of its fields for
`play` to use; trying to fails to compile with "lifetime may not live long enough".

## Why set up separately?

**Decided:** setting up and playing are separate methods, called in that order, on separate traits. `set_up` runs while
the game is still a plain value, before anything else can see it, and `play` once it is shared. `play` needs a
`game::Ctx`, which can't exist until the game value is in the `State`, so `Host::new` creates it in between, exactly
once. Whatever `set_up` leaves in the game's fields is there for `play`, through `ctx.game()`. A game with no hooks to
register up front implements `SetUp` with an empty body.

**`play` is an `async fn` in a trait** (stable since Rust 1.75). The `async_fn_in_trait` lint warns that callers can't
require its future to be `Send`; `posturn` never needs that, so the trait silences the lint where it is defined, and
implementors see nothing.

## Consequences

- **Everything that can see the game is generic over the game type.** `Play`'s `Event` and `Input` associated types
  are gone, replaced by individual [event types](./events.md) (and [phase types](./phases.md)). What
  remains is the game type itself: `Host<G>`, `State<G>`, `game::Ctx<G>`, `host::Ctx<'_, G>`, and
  `phase::Next<P, G>` all name it, so that `game()` returns a `G`, and `ctx.game_over(outcome)` takes a
  `G::Outcome`. The message traits and the resume handle don't depend on it.
- **Code that runs inside the game names the game, or is generic over it.** The RPG's helpers take
  `&mut game::Ctx<Rpg>`. A helper meant for any game, such as a reusable minigame or a mod's hooks, is generic:
  `async fn play<G: Game>(ctx: &mut game::Ctx<G>)`. It then can't name the game's fields, or call `game_over` unless it
  asks for `G: Game<Outcome = ..>`. (Generic code with state of its own is what [modules](../../modules.md) are
  for.)
- **State is shared through the game value.** Its fields can be read by the UI; `play`'s local variables are the
  game's only truly private state. See [Borrowing the game](#borrowing-the-game).
- **`handle_event` is gone.** Presenting events is done by the UI's [handlers](./ui_handlers.md), one per event type,
  and changing the game's behavior from the inside by [hooks](./phases.md).
- **Helpers that can suspend take `&mut game::Ctx`.** Sub-games compose naturally: a battle minigame is just another
  `async fn` that the overworld awaits with `battle::play(&mut ctx).await`, and can return a result of its own. The
  `&mut game::Ctx` in its signature tells the reader that it may suspend.
- **A game can't wrap another game.** `State<Wrapper<G>>` isn't a `State<G>`, so a wrapper's `set_up` can't
  hand its `State` to the game it wraps. A game that accepts mods installs them itself; see [A mod that overrides
  behavior](./example.md#a-mod-that-overrides-behavior) and [Open questions](./open_questions.md).
- **To start a new game, create a new `Host`** with `Host::new(game)` (or `Host::try_new(game)`) and a fresh game
  value.
