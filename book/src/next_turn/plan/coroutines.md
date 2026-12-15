<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# Under the hood

`posturn` builds its coroutine protocol directly on Rust's `async fn`. `.await` is the yield point and the game's
future is the state machine. No dependencies are needed.

**Only events yield to the host.** [Phases](./phases.md) are ordinary `async` calls inside the game, and everything on
this page concerns `emit` alone.

**Decided:** what the game is doing is recorded in one place, the **[status](#the-games-status)** of its
[`State`](./host.md#inside-the-state): not started, in progress, waiting on an event's handler, over (with what
the game ended with), or poisoned. There is no separate pending state per event. `emit` sets the status before calling
the handler; the resume handle holds a clone of the `State`'s `Rc`, and never borrows it; and `Host::step()` reads the
status and the `Rc`'s [strong count](#the-strong-count) to decide whether to poll.

| | |
| --- | --- |
| Who is called | the event's handler, if it has one |
| What it gets | an `event::Resume<E, G>` |
| How the UI lets the game continue | `resume.with(response)` or `resume.with_default()` answers; `resume.ignore()`, or dropping it, doesn't |
| What flows back | `Option<E::Response>`: `Some` for an answer, `None` for no handler or no answer |
| Can it go wrong? | no: the game decides what an unanswered event means |
| Status while waiting | `Waiting { event_name }` |
| What the game awaits | the strong count falling back to its baseline, then the response, if any, in a slot shared with the `Resume` |

(The resume handle is not the [registration handle](./events.md#handles), `game::Handle`, which keeps a handler
alive. A resume handle keeps the _game_ waiting.)

## The game's status

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In `posturn::game`:

/// What the game is doing, as far as `Host::step()` is concerned. Read with `Host::status()`; only `posturn` changes it.
#[non_exhaustive]
pub enum Status<G: Game> {
   /// `step()` has never been called: the game has been set up, but hasn't run at all. The first `step()` sets
   /// `InProgress`.
   NotStarted,
   /// Running, or ready to run: `step()` polls the game.
   InProgress,
   /// Waiting for the handler of an event to answer it, or to let it go.
   Waiting {
      /// `std::any::type_name` of the event, for diagnostics.
      event_name: &'static str,
   },
   /// The game is over, with what it ended with: the `Outcome` that `play` returned, or that it handed to
   /// `ctx.game_over(outcome)`. The `step()` in which it ends returns `Poll::Ready(())`; any later one panics.
   Over(G::Outcome),
   /// Something went wrong; every later `step()` panics. Carries no message: see below.
   Poisoned,
}

// In the `State<G>`, behind its one `RefCell`:

status: Status<G>,
```
<!-- SPDX-SnippetEnd -->

**Decided: `Over` carries what the game ended with.** While the game is over there is always an outcome, and while it
isn't there never is, so the outcome belongs inside `Over`, not in a slot of its own that is empty until then. Its type
is the game's [`Outcome`](./games.md#three-ways-to-end-or-not), whichever way the game ended.

**Decided: the resume handle is generic over the game.** It holds an `Rc<RefCell<State<G>>>`, so `event::Resume<E, G>`
names the game type too. A handler closure has it inferred; UI code that stores a resume handle names it, as in
`event::Resume<BattleStartedEvent, Rpg>`.

**Decided: the status is public, and read-only.** `game::Status<G>` is a `pub enum`, and
`Host::status(&self) -> Ref<'_, game::Status<G>>` borrows it, so the UI can show what the game is doing (waiting for
which event; over, and how) without keeping track of it itself. Only `posturn` changes the status: the UI gets a
`Ref`, never a `RefMut`.

- **It is `#[non_exhaustive]`,** so that adding a variant later (say, for [simultaneous
  input](./future_work.md)) isn't a breaking change. A UI's `match` on it ends with a `_` arm.
- **`is_game_over()`, `is_poisoned()`, `borrow_outcome()`, and `outcome()` stay,** as shorthands for the
  common questions. Each one borrows the status only for as long as it runs, except `borrow_outcome()`, whose `Ref`
  is the status's.
- **Holding the `Ref` is safe.** It borrows the whole `State`, but only shared, and everything that could need it
  mutably on the UI side takes `&mut Host`, so the compiler stops the UI from holding it across a step or a
  registration. The resume handle never borrows the `State`, so answering or dropping it while the `Ref` is alive is
  fine.

`Host::step()` checks it before polling:

| Status | `step()` |
| --- | --- |
| `NotStarted` | sets `InProgress`, then polls the game |
| `InProgress` | polls the game |
| `Waiting`, with the resume handle still alive | returns `Poll::Pending` without polling |
| `Waiting`, with the resume handle gone | sets `InProgress`, then polls the game |
| `Over` | panics: the game is over |
| `Poisoned` | panics with one fixed message |

**Who changes it:**

- `Host::new` (or `Host::try_new`) sets `NotStarted`, and the first `step()` sets `InProgress`. Nothing sets
  `NotStarted` again.
- `emit` sets `Waiting`. If the resume handle is already gone by the time the handler returns, it sets `InProgress`
  again itself and carries on without suspending.
- `step()` sets `InProgress` once the strong count shows that the resume handle is gone, and then polls. The resume
  handle itself never touches the status.
- [`ctx.game_over(outcome)`](./driving.md#ending-the-game) sets `Over(outcome)`, which nothing changes again.
  (`step()` checks for it right after polling, so the `step()` in which the game ends returns `Poll::Ready(())`
  instead of panicking.)
- `step()` sets `Over` itself, with the `Outcome`, when the game future returns one.
- `step()`'s guard sets `Poisoned` if a panic unwinds out of the game (see [When something
  panics](./driving.md#when-something-panics)). So does `step()` itself, just before it panics, if the game returns
  `Pending` while the status is still `InProgress`: the game awaited a future that `posturn` didn't create, which
  nothing will ever wake.

**Decided: one message for every poisoned game.** Whatever poisoned it, `step()` panics with:

> The game is poisoned and cannot be continued. HINT: Is the game awaiting a future that will never return?

A panic in the game has already reported its own message on its way out of the `step()` it happened in, so repeating
it adds nothing; a foreign future leaves the game waiting forever, which the hint names.

Phases never touch the status.

## The strong count

**Decided: `step()` tells whether the resume handle is alive from the strong count of the `State`'s `Rc`.** Exactly
three kinds of owner ever hold that `Rc`:

- the `Host`;
- the `game::Ctx`, inside the game future, for as long as the game future exists;
- the live `event::Resume`, if there is one.

So while the game is suspended, the **baseline** is 2, and `step()` polls a `Waiting` game only once the count is back
to it. Nothing counts anything by hand, and the resume handle has no `Drop` impl of its own: dropping it just drops an
`Rc`.

- **The baseline lives in one place,** a crate-private constant, `RC_BASELINE`, with a comment listing the owners
  above; both `step()` and `emit`'s own wait read it. Any new owner of the `Rc` has to be added there, or `step()`
  would wait forever.
- **Registration handles never hold the `Rc`** (see [Inside the `State`](./host.md#inside-the-state)): a held
  handler's handle would otherwise keep the game waiting, and one stored in the game value would be a cycle.
- **A resume handle keeps the `State` alive.** If the UI keeps one after dropping the `Host`, the game value lives
  until it drops that too. Nothing else happens: there is no `Host` left to step the game.

## `event::Resume`

An event ends in one of two ways: an answer, or none. The answer travels through a slot that `emit` creates and shares
with the `event::Resume`: the [strong count](#the-strong-count) only says whether to poll, while the slot carries the
`E::Response`, fully typed, or stays empty. The slot is outside the `State` on purpose: a UI may answer while it holds
`host.game()`, so answering must not borrow the `State`.

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
/// `posturn::event::Resume`. Handed to the handler registered with `Host::on_event`. Neither `Clone` nor `Copy`.
pub struct Resume<E: Event, G: Game> {
   /// Counted by `step()`; never borrowed. Only `emit` creates a `Resume`, from the `game::Ctx`'s own `Rc`.
   _state: Rc<RefCell<State<G>>>,
   /// Shared with `emit`, which takes the response out once the game is polled again.
   response: Rc<Cell<Option<E::Response>>>,
}

impl<E: Event, G: Game> Resume<E, G> {
   /// Answers the event: `emit` resolves to `Some(response)`. Consumes the resume handle, so an event is answered at
   /// most once, and dropping it lets the game continue.
   ///
   /// Returns `Err(response)`, handing it back, if the game future that emitted the event is gone (its `Host` was
   /// dropped, for example after "New Game"), since nothing is left to receive it.
   pub fn with(self, response: E::Response) -> Result<(), E::Response> {
      // `emit` holds the slot's other `Rc` for as long as the game future exists.
      if Rc::strong_count(&self.response) == 1 { return Err(response) }
      self.response.set(Some(response));
      Ok(())
   }

   /// Answers the event with `E::Response::default()`: `()` for a notification.
   pub fn with_default(self) -> Result<(), E::Response> where E::Response: Default {
      self.with(Default::default())
   }

   /// Lets the event go unanswered: `emit` resolves to `None`. The same as dropping the resume handle, but explicit.
   pub fn ignore(self) {}
}

// In `emit`, once `step()` polls the game again: an empty slot means the handler let the event go unanswered.
let response: Option<E::Response> = slot.take();
```
<!-- SPDX-SnippetEnd -->

```mermaid
%%{init: {"class": {"nodeSpacing": 10, "rankSpacing": 20}}}%%
classDiagram
    direction TB

    %% Generics that nest, or contain `()` or `[]`, are written with HTML entities (`#lt;`, `#gt;`, `#40;`, `#41;`,
    %% `#91;`, `#93;`): Mermaid misreads nested `~T~` generics as Markdown strikethrough, and treats any member
    %% containing `()` as a method.
    %% Arrows: a filled diamond (`*--` or `--*`, on the owner's side) is ownership through an `Rc`; a hollow one
    %% (`o--` or `--o`) is a `Weak` reference, which keeps nothing alive.
    %% Layout: the order of declarations and the direction of each arrow (e.g. `A <.. B` instead of `B ..> A`, which
    %% means the same thing) were tuned by measuring rendered variants for size and edge crossings. Reordering lines
    %% or flipping arrows here can change the layout noticeably.

    class Def["-Def#lt;E, G#gt;"] {
        -handler: Weak#lt;Handler#lt;E, G#gt;#gt;
    }

    class Handler["-Handler#lt;E, G#gt;"] {
        -callback: Box#lt;Callback#lt;E, G#gt;#gt;
    }

    class Callback["-Callback#lt;E, G#gt;"] {
        <<type = dyn Fn>>
        #40;host::Ctx#lt;'_, G#gt;, &E, Resume#lt;E, G#gt;#41;
    }

    class Resume["Resume#lt;E, G#gt;"] {
        -_state: Rc#lt;RefCell#lt;State#lt;G#gt;#gt;#gt;
        -response: Rc#lt;Cell#lt;Option#lt;E::Response#gt;#gt;#gt;
        +with(response: E::Response) Result#lt;#40;#41;, E::Response#gt;
        +with_default() Result#lt;#40;#41;, E::Response#gt;
        +ignore()
    }

    class Status["game::Status#lt;G#gt;"] {
        <<enum>>
        NotStarted
        InProgress
        Waiting
        Over#40;G::Outcome#41;
        Poisoned
    }

    Def "1" o-- "0..1" Handler : the one
    Handler --> Callback : holds
    Callback ..> Resume : receives
    Resume ..> Status : keeps Waiting while alive

    style Resume fill:#1e4f7a,stroke:#6cb4f0,stroke-width:2px,color:#ffffff
    style Def fill:#112d46,stroke:#6cb4f0,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
    style Handler fill:#112d46,stroke:#6cb4f0,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
    style Callback fill:#112d46,stroke:#6cb4f0,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
    style Status fill:#6b2a4f,stroke:#f08cc0,stroke-width:2px,color:#ffffff
```

The resume handle is neither `Clone` nor `Send`: there is exactly one per `emit`.

### Handles that outlive their `Host`

**Decided:** any handle can outlive its game, for example when the UI starts a new game while still holding the old
turn's prompt, or a screen that still holds its handles. A registration handle keeps alive only its own registration;
a resume handle also keeps the old `State` alive, but with no `Host` left, nothing steps it, so nothing breaks:

| Leftover handle | What happens |
| --- | --- |
| `event::Resume` dropped, or `ignore()` | drops its `Rc`, which frees the old `State` |
| `resume.with(response)` or `with_default()` | returns `Err(response)`: the response is handed back instead of being silently discarded |
| `Handle` dropped | frees its handler or hook; the definition that referred to it is already gone |

The `Result` from `with` and `with_default` is `#[must_use]`, so a UI that doesn't care writes
`let _ = resume.with(response);` (or `.ok()`); one that does can, say, discard a stale prompt.

## The no-op waker

`Host::step()` polls with `Waker::noop()` (stable since Rust 1.85, the MSRV). Wakeups are meaningless here: the caller
always knows when to poll again, namely after answering or dropping its `event::Resume`.

## Why not `genawaiter`?

`genawaiter` gave `v0.3` one `Yield` type and one `Resume` type per coroutine. That restriction is the root of
[input bloat](../input_bloat.md). With a fresh, typed response slot for every `emit`, every event has its own
response type, `()` for one that only notifies, and the public API no longer needs `Coroutine`, `GeneratorState`, or
`pin_mut!`.
