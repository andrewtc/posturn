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
[`State`](./host.md#inside-the-state): not started, in progress, waiting on an event, handing over an event nobody
handles, over (with what the game ended with), or poisoned. There is no separate pending state per event. `emit` sets the status before calling
the handler, and back once the resume handle is gone, which it [checks every time it is
polled](#waiting-by-polling). `Host::step()` reads the status to tell whether the game is over or poisoned, and
otherwise polls; afterwards, it takes out an event nobody handles, if there is one.

| | |
| --- | --- |
| Who is called | the event's handler, if it has one; otherwise `Host::step()` returns the event to the host application |
| What it gets | an `event::Resume<E>`, with the event (by reference to a handler, by value in an `event::Unhandled`) |
| How the UI lets the game continue | `resume.with(response)` or `resume.with_default()` answers; `resume.ignore()`, or dropping it, doesn't |
| What flows back | `Option<E::Response>`: `Some` for an answer, `None` for no answer |
| Can it go wrong? | no: the game decides what an unanswered event means |
| Status while waiting | `Waiting` |
| What the game awaits | the `Resume` being gone, then the response, if any, from the slot it shared with `emit` |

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

/// What the game is doing, as far as `Host::step()` is concerned, and whatever is only valid while it does it.
pub(crate) enum Status<G: Game> {
   /// `step()` has never been called: the game has been set up, but hasn't run at all. The first `step()` sets
   /// `InProgress`.
   NotStarted,
   /// Running, or ready to run: `step()` polls the game.
   InProgress,
   /// Waiting for an event to be answered, or let go, by its handler or by the host application.
   Waiting,
   /// The game emitted an event that has no handler. Never outlives a `step()`, which swaps it for `Waiting` and
   /// returns the event in `Step::Unhandled`.
   Unhandled(event::Unhandled),
   /// The game is over, with what it ended with: the `Outcome` that `play` returned, or that it handed to
   /// `ctx.game_over(outcome)`. The `step()` in which it ends returns `Step::GameOver`; any later one panics.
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

**Decided: `Unhandled` carries the event nobody handles.** `emit` hands that event to `step()` through the `State`
they share, since polling the game future returns only `Pending`. The event is there exactly while the status is
`Unhandled`, so it belongs inside the variant, as the outcome belongs inside `Over`, and not in an `Option` that some
statuses would have to leave empty. The variant holds an `event::Unhandled`, not the `Box<dyn AnySuspension>` inside it:
`step()` returns it as it is, and `Suspension` and `AnySuspension` stay private to `posturn::event`.

**Decided: the resume handle isn't generic over the game.** It holds only its response slot, never the `State`, so it
is `event::Resume<E>`. UI code that stores one names only the event, as in `event::Resume<BattleStartedEvent>`.

**Decided: the status is private.** `game::Status<G>` is `pub(crate)`, an implementation detail of `posturn`. Its
variants hold what is only valid in one state, some of it, like an event on its way to `step()`, nothing a UI could
use. Handing out a `Ref` to it would also keep the whole `State`'s `RefCell` borrowed for as long as the UI looked at
it. The UI asks the `Host` instead:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
impl<G: Game> Host<G> {
   /// Whether the last `step()` left the game waiting for an event to be answered, or let go.
   pub fn is_waiting(&self) -> bool;
   /// Whether the game has ended.
   pub fn is_game_over(&self) -> bool;
   /// Whether the game is poisoned, so that every later `step()` panics.
   pub fn is_poisoned(&self) -> bool;
}
```
<!-- SPDX-SnippetEnd -->

- **None of them holds a borrow.** Each reads the status and returns a plain value. Only
  [`borrow_outcome()`](./driving.md#ending-the-game) returns a `Ref`, because an `Outcome` may not be `Copy`.
- **They say how the last `step()` left the game.** Answering or dropping a resume handle doesn't touch the status, so
  `is_waiting()` stays `true` until the next `step()` polls the game.
- **The status doesn't say which event the game waits on.** Whoever holds the resume handle was given the event with
  it, and an [`event::Unhandled`](./events.md#eventunhandled) prints its event with `Debug`, so an `otherwise` can log an
  event that nothing handled.

`Host::step()` checks it before polling, and after:

| Status | `step()` |
| --- | --- |
| `NotStarted` | sets `InProgress`, then polls the game |
| `InProgress` | polls the game |
| `Waiting` | polls the game: `emit` returns `Pending` at once while the resume handle is alive, and carries on once it is gone |
| `Unhandled` | set only while polling: the same `step()` swaps it for `Waiting`, and returns the event |
| `Over` | panics: the game is over |
| `Poisoned` | panics with one fixed message |

**Who changes it:**

- `Host::new` (or `Host::try_new`) sets `NotStarted`, and the first `step()` sets `InProgress`. Nothing sets
  `NotStarted` again.
- `emit` sets `Waiting`, and `InProgress` again once it finds the resume handle gone: straight away if the handler
  answered or let go inside the callback, without suspending, or at a later poll. The resume handle itself never
  touches the status.
- For an event with no handler, `emit` sets `Unhandled`, with the event and its resume handle inside. That always
  suspends the game, and `step()` swaps the status for `Waiting` as it takes the event out. From then on it is like any
  other wait.
- [`ctx.game_over(outcome)`](./driving.md#ending-the-game) sets `Over(outcome)`, which nothing changes again.
  (`step()` checks for it right after polling, so the `step()` in which the game ends returns `Step::GameOver`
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

## Waiting by polling

**Decided: `step()` doesn't decide whether the game can continue. It polls, and `emit` decides.** `emit` owns
a response slot, `Rc<Cell<Option<E::Response>>>`, and the `event::Resume` holds a `Weak` to it, and nothing else. While
the game waits, every poll reaches `emit`'s own check of the slot's weak count:

- **1:** the `Resume` is still alive, so `emit` returns `Pending`, and the status stays `Waiting`;
- **0:** the `Resume` is gone, answered or not, so `emit` sets `InProgress` and takes what is in the slot.

So `step()` polls whenever the game is neither over nor poisoned, and tells the two kinds of `Pending` apart by the
status: `Waiting` means a handler or the UI still holds the resume handle, `Unhandled` that `emit` has just handed over
an event nobody handles, and `InProgress` that the game awaited something `posturn` didn't create.

- **Nothing counts the owners of the `State`.** Only the `Host` and the `game::Ctx` hold the `State`'s `Rc`. The resume
  handle holds only a `Weak` to its slot, and registration handles only their own handler or hook (see [Inside the
  `State`](./host.md#inside-the-state)), so neither can keep the game waiting, or form a cycle through the game value.
- **The resume handle has no `Drop` impl.** Dropping it just drops its `Weak`, which is what `emit` sees.
- **Polling while waiting is cheap.** Each `step()` goes down through the phases the game is in to `emit`'s check, and
  comes back `Pending`: no game code runs, and nothing is borrowed. The UI can call `step()` every frame without
  tracking the resume handle itself.

## `event::Resume`

An event ends in one of two ways: an answer, or none. The answer travels through a slot that `emit` creates and owns,
and that the `event::Resume` refers to through a `Weak`. Each side can tell whether the other is gone: `emit` from the
slot's weak count, and the `Resume` because `upgrade()` fails. The slot's contents are the `E::Response`, fully typed, or
nothing. The slot is outside the `State` on purpose: a UI may answer while it holds
`host.game()`, so answering must not borrow the `State`.

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
/// `posturn::event::Resume`. Handed to the handler registered with `Host::on_event`. Neither `Clone` nor `Copy`.
///
/// Holds only a `Weak` to the response slot. `emit` owns the slot, and reads it once this handle is gone. Only `emit`
/// creates a `Resume`.
pub struct Resume<E: Event>(pub(crate) Weak<Cell<Option<E::Response>>>);

impl<E: Event> Resume<E> {
   /// Answers the event: `emit` resolves to `Some(response)`. Consumes the resume handle, so an event is answered at
   /// most once, and dropping it lets the game continue.
   ///
   /// Returns the response in a `ResumeError` if the game is no longer waiting for it, for example because its `Host`
   /// was dropped after "New Game".
   pub fn with(self, response: E::Response) -> Result<(), ResumeError<E>> {
      // `emit` holds the slot's only `Rc`, so the slot lives exactly as long as the game waits for it.
      match self.0.upgrade() {
         Some(slot) => {
            slot.set(Some(response));
            Ok(())
         }
         None => Err(ResumeError(response)),
      }
   }

   /// Answers the event with `E::Response::default()`: `()` for a notification.
   pub fn with_default(self) -> Result<(), ResumeError<E>> where E::Response: Default {
      self.with(Default::default())
   }

   /// Lets the event go unanswered: `emit` resolves to `None`. The same as dropping the resume handle, but explicit.
   pub fn ignore(self) {}
}

/// `posturn::event::ResumeError`. The game is no longer waiting for this response. The field hands it back.
pub struct ResumeError<E: Event>(pub E::Response);

/// Prints the event's type, for example `ResumeError(my_game::MoveEvent { .. })`, so the response needn't be `Debug`.
impl<E: Event> Debug for ResumeError<E> {
   fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
      f.debug_tuple("ResumeError").field(&format_args!("{} {{ .. }}", type_name::<E>())).finish()
   }
}

impl<E: Event> Display for ResumeError<E> {
   fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
      write!(f, "The game is no longer waiting for a response to {}. HINT: Was its Host dropped?", type_name::<E>())
   }
}

impl<E: Event> Error for ResumeError<E> {}

// In `emit`, at each poll: a weak count of 0 means the `Resume` is gone. An empty slot means it went unanswered.
poll_fn(|_| if Rc::weak_count(&slot) > 0 { Poll::Pending } else { Poll::Ready(()) }).await;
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
        #40;host::Ctx#lt;'_, G#gt;, &E, Resume#lt;E#gt;#41;
    }

    class Resume["Resume#lt;E#gt;"] {
        ~0: Weak#lt;Cell#lt;Option#lt;E::Response#gt;#gt;#gt;
        +with(response: E::Response) Result#lt;#40;#41;, ResumeError#lt;E#gt;#gt;
        +with_default() Result#lt;#40;#41;, ResumeError#lt;E#gt;#gt;
        +ignore()
    }

    class Status["-game::Status#lt;G#gt;"] {
        <<enum>>
        NotStarted
        InProgress
        Waiting
        Unhandled#40;event::Unhandled#41;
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
    style Status fill:#3c1a2d,stroke:#f08cc0,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
```

The resume handle is neither `Clone` nor `Send`: there is exactly one per `emit`.

**Decided: a failed answer returns a `ResumeError<E>`, not the bare response.** `unwrap()` needs the error to be `Debug`,
which a response needn't be, and a bare response wouldn't say what went wrong. `ResumeError` is generic over the event
rather than the response, so that its message can name the event. It says only that the `emit` that asked is gone,
usually because its `Host` was dropped. It doesn't mean that the game is poisoned: `host.is_poisoned()` tells that.

### Handles that outlive their `Host`

**Decided:** any handle can outlive its game, for example when the UI starts a new game while still holding the old
turn's prompt, or a screen that still holds its handles. A registration handle keeps alive only its own registration,
and a resume handle nothing at all. Nothing steps the old game, so nothing breaks:

| Leftover handle | What happens |
| --- | --- |
| `event::Resume` dropped, or `ignore()` | nothing: the slot and the old `State` went with the `Host` |
| `resume.with(response)` or `with_default()` | returns `Err(ResumeError(response))`: the response is handed back instead of being silently discarded |
| `Handle` dropped | frees its handler or hook; the definition that referred to it is already gone |

The `Result` from `with` and `with_default` is `#[must_use]`, so a UI that doesn't care writes
`let _ = resume.with(response);` (or `.ok()`); one that does can, say, discard a stale prompt.

## The no-op waker

`Host::step()` polls with `Waker::noop()` (stable since Rust 1.85). Wakeups are meaningless here: the caller
always knows when to poll again, namely after answering or dropping its `event::Resume`.

## Why not `genawaiter`?

`genawaiter` gave `v0.3` one `Yield` type and one `Resume` type per coroutine. That restriction is the root of
[input bloat](../input_bloat.md). With a fresh, typed response slot for every `emit`, every event has its own
response type, `()` for one that only notifies, and the public API no longer needs `Coroutine`, `GeneratorState`, or
`pin_mut!`.
