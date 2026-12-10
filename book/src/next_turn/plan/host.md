<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# `Host` and contexts

**Decided:** all shared state lives in one [`Registry`](#inside-the-registry): the **game value**, a
[definition](./events.md#definitions) for each event and request type (its UI listeners or handler), a
[definition](./phases.md#definitions-and-dispatch) for each phase type (its sorted hooks), and the game's
[status](./coroutines.md#the-games-status) (not started, in progress, paused at an event, waiting for a request, over
with what the game ended with, or poisoned). During setup it is edited directly through `&mut Registry`;
afterwards it is moved into an `Rc` and reached through handles. None of these types is ever `Send` or `Sync`.

**Decided:** `Registry` lives in `posturn::game`, with the [`Game` trait](./games.md), the game's context `game::Ctx`,
and the registration [`Handle`](./events.md#handles). `Host` and the host's context `host::Ctx` live in `posturn::host`.
(The optional `posturn::module` is described in [Modules](../../modules.md).)

**Decided:** `Registry`, `game::Ctx`, `host::Ctx`, and `Host` are generic over the game type `G: Game`, so that each of
them can hand out the [game value](./games.md#borrowing-the-game) as a `G`, and so that
[`ctx.game_over(outcome)`](./driving.md#ending-the-game) and `host.outcome()` deal in the game's own `G::Outcome`,
checked at compile time. So are the resume handles, which reach the `Registry`'s status. The message traits (`Event`,
`Request`, `Phase`) are not. The definitions that hold listeners, handlers, and hooks are, privately, since every
callback receives a `host::Ctx<'_, G>` or a `game::Ctx<G>`.

| | `Registry<G>` | `game::Ctx<G>` | `host::Ctx<'a, G>` | `Host<G>` |
| --- | --- | --- | --- | --- |
| What it is | the hosted instance's state | the game's handle | a read-only view | the UI's handle |
| Who holds it | `set_up`, as `&mut Registry` | the game, by value | a listener or handler, for one call (`Copy`) | the UI |
| Created by | `Host::new` | `Host::new`, after setup (exactly one) | `posturn` only, for each listener and handler call | `Host::new(game)` |
| `Clone`? | no | no | yes (`Copy`) | no |
| Borrows the [game value](./games.md#borrowing-the-game) | no: `set_up` has `&mut self` instead | `game()`, `game_mut()` | `game()` | `game()` |
| Registers | hooks: `on_phase` (`&self`) | hooks: `on_phase` (`&self`) | nothing | listeners and handlers: `on_event`, `on_request` (`&self`) |
| Hands over control | — | `emit(ev)`, `submit(req)`, `game_over(outcome)` (`&mut self`) | — | `step()` (`&mut self`) |
| Runs phases | — | `run(phase, body)`, `next.forward(ctx, phase)` (`&mut self`) | — | — |


## `game::Ctx` and `host::Ctx<'a, G>`

**Decided:** the two contexts are named for **who holds them**, and each lives in that side's module: `game::Ctx`
next to `Registry`, and `host::Ctx` next to `Host`. The game holds the `game::Ctx`, which can read and write the game
value, emit, submit, and run phases. The host application's callbacks receive a `host::Ctx`, which can only read:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In `posturn::host`:

/// The read-only view of the game that the `Host` hands to every listener and handler. Cheap to copy; can't outlive
/// the call it was handed to.
pub struct Ctx<'a, G: Game>(&'a Registry<G>);

// By hand: `#[derive(Clone, Copy)]` would require `G: Copy`.
impl<G: Game> Clone for Ctx<'_, G> { fn clone(&self) -> Self { *self } }
impl<G: Game> Copy for Ctx<'_, G> {}

impl<'a, G: Game> Ctx<'a, G> {
   /// Borrows the game value, read-only, for as long as the call lasts at most.
   pub fn game(&self) -> Ref<'a, G>;
}

// In `posturn::game`:

impl<G: Game> Ctx<G> {
   /// For `emit` and `submit`, which hand one to each callback. Not public.
   pub(crate) fn host_ctx(&self) -> host::Ctx<'_, G>;
}
```
<!-- SPDX-SnippetEnd -->

**Decided: no public `ctx()`.** Only `posturn` creates a `host::Ctx`, so there is no `Registry::ctx()` or
`game::Ctx::ctx()`. `Host` has no `ctx()` either: it has a `game()` of its own. Code that only reads takes the part of
the game it needs, such as `&G` or `&Board`, which any of them can lend it for the length of the call:
`draw_board(&host.game().board)`.

### Who can create what

Only `posturn` creates a `host::Ctx`, when it calls a listener or handler. **Only `Host::new` (or `Host::try_new`)
creates a `game::Ctx`**, and only one. If any `&Registry` could produce a `game::Ctx`, there could be two of them, and
the compile-time borrowing rule below would no longer hold.

### The UI only reads

**Decided:** the UI's access to the game is **read-only**. `Host` and `host::Ctx` have `game()` but no `game_mut()`, and
`Host` never exposes its `&Registry`. All changes to game state happen inside the game (its `play` and its hooks), so
the game value always reflects the rules of the game. The UI's only way to influence the game is the one the game asks
for: answering a request through `request::Resume`. State that belongs purely to the UI (cursor position, selected menu
item, camera) lives in the UI, not in the game.

## The borrowing rule

**Decided:** the game must not hold a borrow of the game value across a suspension, and the UI must not hold one while
it steps the game. **The borrow checker enforces both.**

- `game()` and `game_mut()` take `&self`, on every type.
- On the game side, everything that can suspend takes `&mut game::Ctx`: `ctx.emit(..)` and `ctx.submit(..)` directly,
  and `ctx.run(..)` and `next.forward(ctx, ..)` through the hooks and bodies they call. A `Ref`/`RefMut` still alive at
  one of those is a compile error. Because `game::Ctx` is not `Clone` and only `Host::new` (or `try_new`) creates one,
  there is no second handle to borrow from instead.
- On the UI side, `host.step()` takes `&mut self`, so a `Ref` from `host.game()` that is still alive at the next
  `step()` is a compile error.
- A callback's `host::Ctx` is only lent for the call. When a callback runs, the game is parked at an `emit` or `submit`,
  both of which hold `&mut game::Ctx`, so the game holds no borrow of its own that `host_ctx.game()` could collide with.

Each of these violations is rejected:

| Violation | Result |
| --- | --- |
| Game holds `ctx.game_mut()` across `ctx.emit(..).await` (or `ctx.submit(..)`) | `E0502`: cannot borrow `ctx` as mutable because it is also borrowed as immutable |
| Hook holds `ctx.game()` across `next.forward(ctx, phase).await` | `E0502` on `*ctx` |
| UI holds `host.game()` across `host.step()` | `E0502` on `host` |
| Game emits inside `if let Some(winner) = ctx.game().board.winner() { .. }` | `E0502`: the `Ref` in an `if let`'s scrutinee lives until the end of its block, in both the 2021 and 2024 editions |
| Game clones `game::Ctx` to get around the rule | `E0599`: no method named `clone` |

The `if let` case is the easiest to run into. The fix is to finish with the borrow first:
`let winner = ctx.game().board.winner(); if let Some(winner) = winner { .. }`. A plain `if` is fine, since the
temporaries in its condition are dropped before its block runs.

What remains a runtime check: two overlapping borrows of the game value within one synchronous stretch, one of them
mutable (e.g. a `ctx.game()` still alive at a `ctx.game_mut()`, with no `await` in between), panic, like any `RefCell`.
The game value is one `RefCell`, so this is coarser than it would be with [modules](../../modules.md), each of which has
its own.

## Why both a `Host` and a `game::Ctx`?

`game::Ctx` can't be merged into `Host`: the game needs a handle that can write, emit, request, and run phases but can't
call `step()` on itself, and the game future (which `Host` owns) has to own that handle. Everything else is collapsed
into `Host`: there is no separate driver type.

## Inside the `Registry`

`game::Ctx<G>` and `Host<G>` are thin wrappers around a shared `Rc<Registry<G>>`; `host::Ctx` is a plain reference to
the same `Registry`:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In `posturn::game`:

/// The game's handle. Not `Clone`; only `Host::new` and `Host::try_new` create one.
pub struct Ctx<G: Game>(Rc<Registry<G>>);

// In `posturn::host`:

/// A read-only view of the game.
pub struct Ctx<'a, G: Game>(&'a Registry<G>);

pub struct Host<G: Game> {
   registry: Rc<Registry<G>>,
   /// The game future. Dropped, leaving `None`, once the game is over.
   play: Option<Pin<Box<dyn Future<Output = G::Outcome>>>>,
   // Poisoning and game over, with what the game ended with, are recorded in the `Registry`'s status, not here; see
   // "Driving the game".
}
```
<!-- SPDX-SnippetEnd -->

`Host::new` creates a `Registry` by value, lets the game [set itself up](./games.md#setting-up) through `&mut Registry`,
moves the game value into it, and then moves the `Registry` into an `Rc`. From then on, no one can get a
`&mut Registry` out of the shared `Rc`, and the compiler enforces it. Hooks, listeners, and handlers can still be
registered: registering one takes only `&self`, so `game::Ctx` and `Host` can keep registering them for the rest of the
game.

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In `posturn::game`:
pub struct Registry<G: Game> {
   /// The game value. `None` only while `set_up` runs, before `Host::new` moves the game in; never seen as `None` by
   /// `game()` or `game_mut()`, since no context exists yet.
   game: Option<RefCell<G>>,

   /// Every definition: at most one `event::Def<E, G>` per event type, one `request::Def<R, G>` per request type,
   /// and one `phase::Def<P, G>` per phase type, each keyed by its own type, e.g. `TypeId::of::<event::Def<E, G>>()`.
   defs_by_type: RefCell<HashMap<TypeId, Box<dyn Any>>>,

   /// Not started, in progress, paused at an event, waiting for a request, over (with what the game ended with), or
   /// poisoned. Shared with the resume handles, which hold `Weak`s to it. See "Under the hood".
   status: Rc<RefCell<Status<G>>>,

   // With the `module` feature, one more field: see "Modules".
}
```
<!-- SPDX-SnippetEnd -->

Notes:

- **One map holds every definition: `defs_by_type`, a `HashMap<TypeId, Box<dyn Any>>`.** Each definition is keyed by
  **its own type** (`TypeId::of::<event::Def<E, G>>()`, `TypeId::of::<request::Def<R, G>>()`, or
  `TypeId::of::<phase::Def<P, G>>()`), not by the message type, so a type that is both an event and a phase, say,
  still gets two independent definitions. Each entry's key is the type of the value stored under it, so every
  downcast after lookup succeeds (see [Storing definitions](#storing-definitions)).
- **What changes after setup:** the game value's contents, whenever the game writes to it; `defs_by_type` whenever the
  `Host` registers a listener or handler, or `Registry` or `game::Ctx` registers a hook; and `status` whenever the game
  starts, pauses or waits, continues, ends, or is poisoned.
- **One `RefCell` per field.** `game` is borrowed by users, under [the borrowing rule](#the-borrowing-rule). The others
  are only borrowed by `posturn`, briefly, and none of them across an `.await` or a callback: dispatch borrows
  `defs_by_type` only long enough to copy a definition's list (or upgrade its handler), and registration only long enough
  to insert into it. So registering a hook from inside a hook, or a listener from the UI between steps, never finds
  the map already borrowed, whatever the game value's borrows are doing.
- **Each `Def` refers to its registrations through `Weak`s** (each one's handle owns it); see
  [Events and requests](./events.md#definitions) and [Phases and hooks](./phases.md#definitions-and-dispatch).

### Storing definitions

**Decided: definitions are stored as `Box<dyn Any>`.** `event::Def<E, G>`, `request::Def<R, G>`, and
`phase::Def<P, G>` have different type parameters, so `defs_by_type` erases them, and `dyn Any` already provides the
`downcast_ref` and `downcast_mut` that dispatch and registration need. Nothing else is ever done with an erased
definition: every lookup happens in generic code that knows `E`, `R`, or `P`, and names it with
`std::any::type_name` wherever a panic message needs it. So `posturn` defines no trait of its own for definitions.

Dispatch downcasts the `Box<dyn Any>` to `&event::Def<E, G>` with `def.downcast_ref::<event::Def<E, G>>().unwrap()`,
to copy its list; registration downcasts it to `&mut event::Def<E, G>` with
`def.downcast_mut::<event::Def<E, G>>().unwrap()`, to insert into it. The `unwrap` never fails, because the value under
`TypeId::of::<event::Def<E, G>>()` is always an `event::Def<E, G>`: only the `Registry`'s own methods insert into the
map, and each inserts under its value's own type. After that, everything is fully typed: `emit`
hands each listener an `&E`, `submit` returns an `R::Response`, and `phase::Next<P, G>::forward` takes a `P` and
returns a `P::Output`, and no message is ever boxed.
