<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# Handing control to the UI

The UI cannot `await` inside the game coroutine: it lives _outside_ the coroutine and is the thing that drives it. So
what receives the game's [events](./events.md) is not `async`. Each event's **handler** is a plain callback that
receives the event and a **resume handle**. The UI stores the resume handle, carries on rendering and reading input
across as many frames as it needs, and eventually uses it to answer the event, or to let it go unanswered, which lets
the game continue.

Handlers run outside the game, in the host application that owns the `Host`. The UI is the most common example, and
the one this page uses, but a handler can just as well play a sound, send a message over the network, or write a log.

## `on_event`

**Decided:** the UI registers handlers on the `Host`, and only there. Each registration returns a
[handle](./events.md#handles) that keeps it registered:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
let mut host = Host::new(Rpg::from_save(&save)); // Host<Rpg>

// The handler gets the event by reference, and an `event::Resume<E>`. This event's `Response` is `()`.
let walk = host.on_event(|ctx: host::Ctx<'_, Rpg>, ev: &PartyMovedEvent, resume: event::Resume<_>| {
   ui.borrow_mut().start_walk_animation(ev.direction, resume); // Later: let _ = resume.with_default();
});

// This one's `Response` is a `PartyInput`.
let prompt = host.on_event(|ctx: host::Ctx<'_, Rpg>, _: &PartyInputEvent, resume| {
   ui.borrow_mut().prompt_party_action(resume); // Later: let _ = resume.with(PartyInput::Rest { hours });
});
```
<!-- SPDX-SnippetEnd -->

- `on_event<E: Event>(&mut self, F) -> Handle`, where the callback is
  `F: Fn(host::Ctx<'_, G>, &E, event::Resume<E>) + 'static`. **It panics if `E` already has a handler** whose
  handle is still alive.

The game can't register one: `State` and `game::Ctx` have no `on_event`. To change what happens around an event from
inside the game, the game puts the code that emits it in a [phase](./phases.md), and hooks that.

**Decided: handlers are `Fn`, not `FnMut`.** A handler doesn't keep state of its own: game state belongs in the [game
value](./games.md#borrowing-the-game), and UI state in the UI's own shared state (the `ui` above, whose
`Rc::borrow_mut` only needs `&self`). This also lets `posturn` call a handler through the shared `Rc` it lives in,
without wrapping it in a `RefCell`.

**Decided: handlers receive the event by reference.** The UI only looks at an event; it never changes it. A UI that
needs part of the event later (say, the direction of a walk animation) copies or clones that part.

**Decided:** every handler also receives a read-only [`host::Ctx`](./host.md#gamectx-and-hostctxa-g), so it can read
the game value with `ctx.game()` (for example, to find out what an animation should show) without going through shared
UI state. This is safe: when a handler runs, the game is parked at an `emit`, which holds `&mut game::Ctx`, so the game
holds no borrow of its value. The `host::Ctx` can't escape the handler, because of its lifetime.

Handlers are `'static` and can't capture the `Host`, so the UI state they need is typically shared with the UI loop
through an `Rc<RefCell<..>>` (the `ui` above).

### `event::Resume`

- **`resume.with(response) -> Result<(), ResumeError<E>>` answers the event,** and lets the game continue: its
  `ctx.emit(..).await` resolves to `Some(response)`. It consumes the resume handle, so an event is
  answered at most once. It never borrows the `State`, so the UI can answer while it holds `host.game()`. If the
  `Host` has since been dropped (e.g. after "New Game"), it returns the response in an `event::ResumeError`
  instead; see [Handles that outlive their `Host`](./coroutines.md#handles-that-outlive-their-host).
- **`resume.with_default()` answers with `E::Response::default()`,** and exists only when the `Response` implements
  `Default`. For an event whose `Response` is `()`, it's how the handler says "presented": "play an animation, then
  continue" is just whatever owns the animation owning the `event::Resume`, and calling `with_default()` when the
  animation finishes.
- **`resume.ignore()` lets the event go unanswered.** It consumes the resume handle without a response, and the game's
  `emit` resolves to `None`. Dropping the handle does exactly the same; `ignore()` says so explicitly.
- **`event::Resume` is neither `Clone` nor `Copy`.** There is exactly one per `emit`, so an event is answered at most
  once, by its one handler.
- **Dropping an `event::Resume` is never an error.** It has no `Drop` impl: the empty response slot is how `emit` tells
  that nobody answered. What an unanswered event means is up to the game; see [Events nobody
  handles](./events.md#events-nobody-handles).

There is no way to pass an event on: with only one handler, there is nobody to pass it to.

### How an event travels

```mermaid
%%{init: {"flowchart": {"nodeSpacing": 10, "rankSpacing": 40}}}%%
flowchart TD

    %% Layout: the order of node declarations and edges was tuned by measuring rendered variants for size and edge
    %% crossings. Reordering lines here can change the layout noticeably.

    Emit(["game: ctx.emit(event).await"])
    Lookup{"emit: a handler whose<br/>handle is still held?"}
    Unhandled["no handler: the game suspends;<br/>step() returns Step::Unhandled<br/>with the event and its Resume"]
    Host["handler gets &event and an<br/>event::Resume; the game suspends"]
    Ignored(["game: emit resolves<br/>to None"])
    Answered["answered: the response is<br/>stored until the next poll"]
    Done(["game: emit resolves<br/>to Some(response)"])

    Emit --> Lookup
    Lookup -- "none" --> Unhandled
    Unhandled -- "downcast, then<br/>resume.with(response)" --> Answered
    Unhandled -- "dropped" --> Ignored
    Lookup -- "yes" --> Host
    Host -- "resume.with(response)<br/>or with_default()" --> Answered
    Host -- "resume.ignore()<br/>or dropped" --> Ignored
    Answered --> Done

    style Emit fill:#2e5e30,stroke:#7fd082,stroke-width:2px,color:#ffffff
    style Done fill:#2e5e30,stroke:#7fd082,stroke-width:2px,color:#ffffff
    style Lookup fill:#7a3e14,stroke:#f0a060,stroke-width:2px,color:#ffffff
    style Answered fill:#7a3e14,stroke:#f0a060,stroke-width:2px,color:#ffffff
    style Host fill:#4b2e6b,stroke:#b48cf0,stroke-width:2px,color:#ffffff
    style Unhandled fill:#4b2e6b,stroke:#b48cf0,stroke-width:2px,color:#ffffff
    style Ignored fill:#2e5e30,stroke:#7fd082,stroke-width:2px,color:#ffffff
```

Green is the game itself, orange is `posturn`'s event machinery, and purple is the host application.
If the game wants a chance to answer before the UI is asked, it [wraps the event in a
phase](./phases.md#making-an-event-overridable).

## One handler per event

**Decided:** there is **at most one handler** per event type.

- **One handler can present an event in several places.** For example, the handler for `PartyMovedEvent` writes the
  message log's line and starts the walk animation, handing the `event::Resume` to the animation, which answers when it
  finishes.
- **A handler is replaced by dropping its handle first.** A screen that takes over an event from another (say, a debug
  console that answers input events while it's open) has the old handle dropped, then registers its own; when it
  closes, the old screen registers again. Registering a second handler while the first is still alive panics, so two
  parts of the UI can never both think they answer the same event.

## Registering at any time

**Decided:** the UI can register and unregister handlers **at any time**, including between any two `step()`s. Each
stays registered for as long as the UI keeps its [handle](./events.md#handles), so the natural owner of a handle is the
part of the UI that presents the event. For example, each screen owns the handles for the events it presents, and
switching screens drops the old one, unregistering everything it registered:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
/// Presents the battle for as long as it's open.
struct BattleScreen {
   /// Its handlers' handles.
   handles: Vec<Handle>,
   // ...
}

impl BattleScreen {
   fn open(host: &mut Host<Rpg>, ui: &Rc<RefCell<Ui>>) -> Self;
}
```
<!-- SPDX-SnippetEnd -->

A handler meant to last as long as the `Host`, such as a message log's, keeps its handle wherever the UI keeps the
`Host` itself, for example in the same struct.

**Registering happens between steps.** A handler can't register or unregister anything itself: it can't reach the
`Host`, only a `host::Ctx`. When an event calls for new handlers (say, a `BattleStartedEvent`, after which the game will
emit battle events), its handler **keeps the `event::Resume` unanswered**, which holds the game at that event. The UI
loop then registers the new handlers between steps, and only afterwards answers, so the game can't emit a battle event
before something is there to handle it (it would come back from `step()` unhandled instead). The [worked example](./example.md#the-ui) does exactly
this.

A UI therefore registers handlers for the events the game can emit before the first `step()` that could emit them,
usually right after `Host::new`, or handles them inline when `step()` returns them. An event emitted with no handler
isn't an error: it [comes back from `step()`](./events.md#events-nobody-handles), and if the UI drops it, the game gets
`None` and decides what that means.

## Answering early

A handler may answer immediately, inside the callback, with `with(response)` or `with_default()`, or let the event go
with `ignore()`. In that case the game
never actually suspends there: its future is ready on the first poll, and the game carries on within the same
`step()`. This is useful for UIs (or headless test harnesses, or AI players) that can answer synchronously, and for
notifications the UI doesn't present.

## Under the hood

`emit` looks up the event's [definition](./events.md#definitions), sets the `State`'s
[status](./coroutines.md#the-games-status) to say what the game is waiting on, releases the `State`, calls the
handler, and then [waits, by being polled](./coroutines.md#waiting-by-polling), until the resume handle is gone, before
taking the response, if there is one. An event with no handler goes into the status instead, for `step()` to
hand to the host application:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
impl<G: Game> game::Ctx<G> {
   pub async fn emit<E: Event>(&mut self, event: E) -> Option<E::Response> {
      // The game owns the response slot. The `Resume` holds nothing but a `Weak` to it.
      let slot = Rc::new(Cell::new(None));
      let resume = event::Resume(Rc::downgrade(&slot));

      // Find the handler. The borrow of the `State` ends with the statement, before the handler is called.
      let handler = self.0.borrow().defs_by_type.get(&TypeId::of::<event::Def<E, G>>())
         .and_then(|def| def.downcast_ref::<event::Def<E, G>>().unwrap().handler.upgrade());
      match handler {
         Some(handler) => {
            self.0.borrow_mut().status = Status::Waiting;
            (handler.callback)(self.host_ctx(), &event, resume);
            drop(handler); // The handler may be unregistered while the game waits.
         }
         // Nobody handles it: `step()` swaps this for `Waiting`, and returns the event in `Step::Unhandled`.
         None => self.0.borrow_mut().status = Status::Unhandled(event::Unhandled::new(event, resume)),
      }

      // Ready on the first poll if the handler answered or let go inside the callback; otherwise `Pending` at every
      // poll until the `Resume` is gone. An unhandled event is always `Pending` at first: its `Resume` is in the status.
      poll_fn(|_| if Rc::weak_count(&slot) > 0 { Poll::Pending } else { Poll::Ready(()) }).await;
      self.0.borrow_mut().status = Status::InProgress;
      slot.take() // Empty if the handler let the event go unanswered.
   }
}
```
<!-- SPDX-SnippetEnd -->

The `Host` checks the status in [`step()`](./driving.md) to tell whether the game is over or poisoned, and, after
polling, whether a `Pending` came from `emit`, and with an event nobody handles. See [Under the hood](./coroutines.md)
for the status and the resume handle itself.
