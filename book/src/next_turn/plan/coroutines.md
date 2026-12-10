<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# Under the hood

`posturn` builds its coroutine protocol directly on Rust's `async fn`. `.await` is the yield point and the game's
future is the state machine. No dependencies are needed.

**Only events and requests yield to the host.** [Phases](./phases.md) are ordinary `async` calls inside the game, and
everything on this page concerns `emit` and `submit` alone.

**Decided:** what the game is doing is recorded in one place, the **[status](#the-games-status)** of its
[`Registry`](./host.md#inside-the-registry): not started, in progress, paused at an event, waiting for a request, over
(with what the game ended with), or poisoned.
There is no separate pending state per message. `emit` and `submit` set the status before calling the callbacks; each
resume handle holds a `Weak` to the status and updates it when it is dropped or used; and `Host::step()` reads it to
decide whether to poll.

**Decided:** pausing for an **event** and pausing for a **request** are implemented separately, each with its own
resume handle and its own status. They differ enough that sharing one generic mechanism would only blur them:

| | Event | Request |
| --- | --- | --- |
| Who is called | every listener, in priority order | the one handler |
| What each callback gets | its own `event::Resume<E, G>` | a `request::Resume<R, G>` |
| How the UI lets the game continue | **every** resume handle is **dropped** | `resume.with(value)` answers |
| What flows back | nothing | an `R::Response` |
| Can it go wrong? | no: every drop is fine | yes: dropping it unused abandons the request |
| Status while waiting | `Paused { event_name, resume_count }` | `Waiting { request_name }` |
| What the game awaits | the status turning back to `InProgress` | the response, in a slot shared with the `Resume` |

Both resume handles are named `Resume`; each lives in its own module, so the plan always writes them module-qualified:
`event::Resume` and `request::Resume`.

(The resume handles are not the [registration handles](./events.md#handles), `game::Handle`, which keep a listener
or handler alive. A resume handle keeps the _game_ waiting.)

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
   /// Paused at an event, until every listener has dropped its `event::Resume`.
   Paused {
      /// `std::any::type_name` of the event, for diagnostics.
      event_name: &'static str,
      /// How many `event::Resume`s are still alive.
      resume_count: usize,
   },
   /// Waiting for the handler of a request to answer it with `request::Resume::with`.
   Waiting {
      /// `std::any::type_name` of the request, for diagnostics.
      request_name: &'static str,
   },
   /// The game is over, with what it ended with: the `Outcome` that `play` returned, or that it handed to
   /// `ctx.game_over(outcome)`. The `step()` in which it ends returns `Poll::Ready(())`; any later one panics.
   Over(G::Outcome),
   /// Something went wrong; every later `step()` panics. Carries no message: see below.
   Poisoned,
}

// In the `Registry<G>`:

/// Shared with every resume handle, each of which holds a `Weak` to it.
status: Rc<RefCell<Status<G>>>,
```
<!-- SPDX-SnippetEnd -->

**Decided: `Over` carries what the game ended with.** While the game is over there is always an outcome, and while it
isn't there never is, so the outcome belongs inside `Over`, not in a slot of its own that is empty until then. Its type
is the game's [`Outcome`](./games.md#three-ways-to-end-or-not), whichever way the game ended.

**Decided: the resume handles are generic over the game.** Carrying the outcome makes `Status` generic, and each
resume handle holds a `Weak<RefCell<Status<G>>>`, so `event::Resume<E, G>` and `request::Resume<R, G>` name the game
type too. A listener or handler closure has it inferred; UI code that stores a resume handle names it, as in
`event::Resume<BattleStartedEvent, Rpg>`.

**Decided: the status is public, and read-only.** `game::Status<G>` is a `pub enum`, and
`Host::status(&self) -> Ref<'_, game::Status<G>>` borrows it, so the UI can show what the game is doing (paused at
which event, with how many resume handles still alive; waiting for which request; over, and how) without keeping
track of it itself. Only `posturn` changes it: the UI gets a `Ref`, never a `RefMut`.

- **It is `#[non_exhaustive]`,** so that adding a variant later (say, for [simultaneous
  input](./future_work.md)) isn't a breaking change. A UI's `match` on it ends with a `_` arm.
- **`is_game_over()`, `is_poisoned()`, `borrow_outcome()`, and `outcome()` stay,** as shorthands for the
  common questions. Each one borrows the status only for as long as it runs, except `borrow_outcome()`, whose `Ref`
  is the status's.
- **Drop the `Ref` before the game can move on.** `step()` takes `&mut self`, so the compiler already stops the UI
  from holding it across a step. But dropping a resume handle, or answering one with `with`, changes the status
  too, through its own `Weak`, which the compiler can't see: doing either while a `Ref` from `status()` (or
  `borrow_outcome()`) is alive panics with a `BorrowMutError`. Read the status, drop the `Ref`, then act on it.

`Host::step()` checks it before polling:

| Status | `step()` |
| --- | --- |
| `NotStarted` | sets `InProgress`, then polls the game |
| `InProgress` | polls the game |
| `Paused` or `Waiting` | returns `Poll::Pending` without polling |
| `Over` | panics: the game is over |
| `Poisoned` | panics with one fixed message |

**Who changes it:**

- `Host::new` (or `Host::try_new`) sets `NotStarted`, and the first `step()` sets `InProgress`. Nothing sets
  `NotStarted` again.
- `emit` sets `Paused`, and each `event::Resume` counts `resume_count` down when it is dropped. The last one sets
  `InProgress`.
- `submit` sets `Waiting`, and `request::Resume::with` sets `InProgress`.
- A `request::Resume` dropped without being used sets `Poisoned`: the request was abandoned.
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
it adds nothing; an abandoned request and a foreign future both leave the game waiting forever, which the hint names.

Phases never touch the status. Each of `posturn`'s own borrows of the `RefCell` lasts one statement, and none is held
across a callback or an `.await`, so a resume handle can always update it, even from inside a callback, as long as
the UI isn't holding a `Ref` from `Host::status()` at the time (see above).

## Events: `event::Resume`

An event carries no value; the only question is whether every listener is done with it. The status counts the
`event::Resume`s that are still alive: creating one counts up, and dropping one counts down.

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
/// `posturn::event::Resume`. Handed to each listener registered with `Host::on_event`. Has no methods: dropping it
/// lets the game continue, once every other listener's `Resume` has been dropped too.
pub struct Resume<E: Event, G: Game> {
   /// The `Registry`'s status. Dies with the `Registry`, which holds the only strong `Rc`.
   status: Weak<RefCell<Status<G>>>,
   _event: PhantomData<fn(E)>,
}

impl<E: Event, G: Game> Resume<E, G> {
   /// Only `emit` creates one, while the status is `Paused`.
   fn new(status: &Rc<RefCell<Status<G>>>) -> Self {
      if let Status::Paused { resume_count, .. } = &mut *status.borrow_mut() {
         *resume_count += 1;
      }
      Resume { status: Rc::downgrade(status), _event: PhantomData }
   }
}

impl<E: Event, G: Game> Drop for Resume<E, G> {
   fn drop(&mut self) {
      // If the `Host` is gone, nobody is waiting any more.
      let Some(cell) = self.status.upgrade() else { return };
      let mut status = cell.borrow_mut();
      if let Status::Paused { resume_count, .. } = &mut *status {
         *resume_count -= 1;
         if *resume_count == 0 {
            *status = Status::InProgress;
         }
      }
   }
}
```
<!-- SPDX-SnippetEnd -->

"Play an animation, then continue" is therefore just: whatever owns the animation owns the `event::Resume`, and drops
it when the animation finishes. A listener that doesn't need to pause for an event drops it inside the callback.

```mermaid
%%{init: {"class": {"nodeSpacing": 25, "rankSpacing": 20}}}%%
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
        -listeners: Vec#lt;Weak#lt;Listener#lt;E, G#gt;#gt;#gt;
        -freeze() Box#lt;#91;Weak#lt;Listener#lt;E, G#gt;#gt;#93;#gt;
    }

    class Listener["-Listener#lt;E, G#gt;"] {
        -priority: E::Priority
        -callback: Box#lt;Callback#lt;E, G#gt;#gt;
    }

    class Callback["-Callback#lt;E, G#gt;"] {
        <<type = dyn Fn>>
        #40;host::Ctx#lt;'_, G#gt;, &E, Resume#lt;E, G#gt;#41;
    }

    class Resume["Resume#lt;E, G#gt;"] {
        -status: Weak#lt;RefCell#lt;Status#lt;G#gt;#gt;#gt;
        drop() counts down
    }

    class Status["game::Status#lt;G#gt;"] {
        <<enum>>
        NotStarted
        InProgress
        Paused
        Waiting
        Over#40;G::Outcome#41;
        Poisoned
    }

    Listener "*" --o "1" Def : sorted
    Resume ..> Status : counts Paused up, then down
    Callback <-- Listener : holds
    Resume <.. Callback : receives one each

    style Resume fill:#1e4f7a,stroke:#6cb4f0,stroke-width:2px,color:#ffffff
    style Def fill:#112d46,stroke:#6cb4f0,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
    style Listener fill:#112d46,stroke:#6cb4f0,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
    style Callback fill:#112d46,stroke:#6cb4f0,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
    style Status fill:#6b2a4f,stroke:#f08cc0,stroke-width:2px,color:#ffffff
```

## Requests: `request::Resume`

A request ends in exactly one way, an answer, and it can be abandoned. The answer travels through a slot that `submit`
creates and shares with the `request::Resume`: the status only says whether to poll, while the slot carries the
`R::Response`, fully typed.

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
/// `posturn::request::Resume`. Handed to the handler registered with `Host::on_request`.
pub struct Resume<R: Request, G: Game> {
   /// The `Registry`'s status. Dies with the `Registry`.
   status: Weak<RefCell<Status<G>>>,
   /// Shared with `submit`, which takes the response out once the game is polled again.
   response: Rc<Cell<Option<R::Response>>>,
   /// Set by `with`, so that `drop` can tell an answered request from an abandoned one.
   answered: bool,
}

impl<R: Request, G: Game> Resume<R, G> {
   /// Answers the request. Consumes the resume handle, so a request is answered at most once.
   ///
   /// Returns `Err(value)`, handing the value back, if the `Host` that made the request has been dropped (for
   /// example, after "New Game"), since no game is left to receive it.
   pub fn with(mut self, value: R::Response) -> Result<(), R::Response> {
      self.answered = true;
      let Some(status) = self.status.upgrade() else { return Err(value) };
      self.response.set(Some(value));
      *status.borrow_mut() = Status::InProgress;
      Ok(())
   }
}

impl<R: Request, G: Game> Drop for Resume<R, G> {
   fn drop(&mut self) {
      // An unused resume handle abandons the request. If the `Host` is gone, nobody is waiting, so it's harmless.
      if self.answered { return }
      let Some(status) = self.status.upgrade() else { return };
      *status.borrow_mut() = Status::Poisoned;
   }
}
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

    class Def["-Def#lt;R, G#gt;"] {
        -handler: Weak#lt;Handler#lt;R, G#gt;#gt;
    }

    class Handler["-Handler#lt;R, G#gt;"] {
        -callback: Box#lt;Callback#lt;R, G#gt;#gt;
    }

    class Callback["-Callback#lt;R, G#gt;"] {
        <<type = dyn Fn>>
        #40;host::Ctx#lt;'_, G#gt;, &R, Resume#lt;R, G#gt;#41;
    }

    class Resume["Resume#lt;R, G#gt;"] {
        -status: Weak#lt;RefCell#lt;Status#lt;G#gt;#gt;#gt;
        -response: Rc#lt;Cell#lt;Option#lt;R::Response#gt;#gt;#gt;
        -answered: bool
        +with(value: R::Response) Result#lt;#40;#41;, R::Response#gt;
        drop() abandons unless answered
    }

    class Status["game::Status#lt;G#gt;"] {
        <<enum>>
        NotStarted
        InProgress
        Paused
        Waiting
        Over#40;G::Outcome#41;
        Poisoned
    }

    Def "1" o-- "0..1" Handler : the one
    Handler --> Callback : holds
    Callback ..> Resume : receives
    Resume ..> Status : sets InProgress or Poisoned

    style Resume fill:#7a3e14,stroke:#f0a060,stroke-width:2px,color:#ffffff
    style Def fill:#46230b,stroke:#f0a060,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
    style Handler fill:#46230b,stroke:#f0a060,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
    style Callback fill:#46230b,stroke:#f0a060,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
    style Status fill:#6b2a4f,stroke:#f08cc0,stroke-width:2px,color:#ffffff
```

Neither resume handle is `Clone` or `Send`: there is exactly one per listener or handler call.

### Handles that outlive their `Host`

**Decided:** any handle can outlive its game, for example when the UI starts a new game while still holding the old
turn's prompt, or a screen that still holds its handles. Each handle keeps alive only its own registration (or, for a
`request::Resume`, its response slot), never the `Registry`, so nothing breaks:

| Leftover handle | What happens |
| --- | --- |
| `event::Resume` dropped | its `Weak` to the status no longer upgrades, so it does nothing |
| `request::Resume` dropped | likewise; there is no game left to abandon the request of, so this is **not** an error |
| `resume.with(value)` | returns `Err(value)`: the value is handed back instead of being silently discarded |
| `Handle` dropped | frees its listener, handler, or hook; the definition that referred to it is already gone |

The `Result` from `with` is `#[must_use]`, so a UI that doesn't care writes `let _ = resume.with(value);` (or `.ok()`);
one that does can, say, discard a stale prompt.

## The no-op waker

`Host::step()` polls with `Waker::noop()` (stable since Rust 1.85, the MSRV).
Wakeups are meaningless here: the caller always knows when to poll again, namely after dropping an `event::Resume` or
answering a `request::Resume`.

## Why not `genawaiter`?

`genawaiter` gave `v0.3` one `Yield` type and one `Resume` type per coroutine. That restriction is the root of
[input bloat](../input_bloat.md). With a fresh, typed response slot for every request, every request has its own
response type, events carry no response at all, and the public API no longer needs `Coroutine`, `GeneratorState`, or
`pin_mut!`.
