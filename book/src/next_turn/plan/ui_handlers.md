<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# Handing control to the UI

The UI cannot `await` inside the game coroutine: it lives _outside_ the coroutine and is the thing that drives it. So
what receives the game's [events and requests](./events.md) is not `async`. Each one is a plain callback that receives
the message and a **resume handle**. The UI stores the resume handle, carries on rendering and reading input across as
many frames as it needs, and eventually uses it to let the game continue.

These callbacks run outside the game, in the host application that owns the `Host`. The UI is the most common example,
and the one this page uses, but a callback can just as well play a sound, send a message over the network, or write a
log. Callbacks for events are **listeners**; the callback for a request is its **handler**.

## `on_event` and `on_request`

**Decided:** the UI registers listeners and handlers on the `Host`, and only there. Each registration returns a
[handle](./events.md#handles) that keeps it registered. Events and requests each get their own kind of resume handle:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
let mut host = Host::new(Rpg::from_save(&save)); // Host<Rpg>

// Events: any number of listeners, each with a priority. The callback gets the event by reference, and an
// `event::Resume<E, G>`.
let walk = host.on_event((), |ctx: host::Ctx<'_, Rpg>, ev: &PartyMovedEvent, resume: event::Resume<_, _>| {
   ui.borrow_mut().start_walk_animation(ev.direction, resume); // Continues when the animation drops it.
});

// Requests: one handler, with no priority. The callback gets the request by reference, and a `request::Resume<R, G>`.
let prompt = host.on_request(|ctx: host::Ctx<'_, Rpg>, req: &PartyInputRequest, resume| {
   ui.borrow_mut().prompt_party_action(resume); // Later: let _ = resume.with(PartyInput::Rest { hours });
});
```
<!-- SPDX-SnippetEnd -->

- `on_event<E: Event>(&self, priority: E::Priority, F) -> Handle`, where the callback is
  `F: Fn(host::Ctx<'_, G>, &E, event::Resume<E, G>) + 'static`.
- `on_request<R: Request>(&self, F) -> Handle`, where the callback is `F: Fn(host::Ctx<'_, G>, &R, request::Resume<R,
  G>) + 'static`. **It panics if `R` already has a handler** whose handle is still alive.

The game can't register either: `Registry` and `game::Ctx` have no `on_event` or `on_request`. To change what happens
around an event or request from inside the game, the game puts the code that sends it in a [phase](./phases.md), and
hooks that.

**Decided: listeners and handlers are `Fn`, not `FnMut`.** A callback doesn't keep state of its own: game state belongs
in the [game value](./games.md#borrowing-the-game), and UI state in the UI's own shared state (the `ui` above, whose
`Rc::borrow_mut` only needs `&self`). This also lets `posturn` call a callback through the shared `Rc` it lives in,
without wrapping it in a `RefCell`.

**Decided: callbacks receive the message by reference.** The UI only looks at a message; it never changes it. That way
the same event can be handed to every listener in turn. A UI that needs part of the message later (say, the direction
of a walk animation) copies or clones that part.

**Decided:** every callback also receives a read-only [`host::Ctx`](./host.md#gamectx-and-hostctxa-g), so it can read
the game value with `ctx.game()` (for example, to find out what an animation should show) without going through shared
UI state. This is safe: when a callback runs, the game is parked at an `emit` or `submit`, both of which hold `&mut
game::Ctx`, so the game holds no borrow of its value. The `host::Ctx` can't escape the callback, because of its
lifetime.

Callbacks are `'static` and can't capture the `Host`, so the UI state they need is typically shared with the UI loop
through an `Rc<RefCell<..>>` (the `ui` above).

Each resume handle is generic over its message type. Waiting for an event and waiting for a request are implemented
separately, each with its own resume handle and status; see [Under the hood](./coroutines.md).

### `event::Resume`

- **Every listener gets its own `event::Resume`.** All of an event's listeners are called back-to-back when the game
  emits it, and **the game continues once every one of their `event::Resume`s has been dropped**, in any order.
- **`event::Resume` has no methods. Dropping it is how a listener lets the game continue.** This makes "play an
  animation, then continue" trivial: whatever owns the animation owns the `event::Resume` and drops it when finished.
  A listener that doesn't need to pause the game simply drops it in its callback.
- Dropping an `event::Resume` can never be an error, since there is no response to forget.

### `request::Resume<R, G>`

- **`resume.with(value) -> Result<(), R::Response>` answers the request,** with the type the game's
  `ctx.submit(..).await` resolves to, and lets the game continue with it. It consumes the resume handle, so a request
  is answered at most once. If the `Host` has since been dropped (e.g. after "New Game"), it returns `Err(value)`
  instead; see [Handles that outlive their `Host`](./coroutines.md#handles-that-outlive-their-host).
- **Dropping a `request::Resume<R, G>` without answering is an error.** The drop abandons the request and poisons the
  game; the next `step()` panics with the [poisoned-game message](./coroutines.md#the-games-status). (`Drop` itself does
  not panic, because panicking during an unwind aborts the process.) Once the `Host` is gone there is no next `step()`,
  so dropping a leftover `request::Resume` is harmless.

There is no way to pass a request on: with only one handler, there is nobody to pass it to.

### How a request travels

```mermaid
%%{init: {"flowchart": {"nodeSpacing": 10, "rankSpacing": 40}}}%%
flowchart TD

    %% Layout: the order of node declarations and edges was tuned by measuring rendered variants for size and edge
    %% crossings. Reordering lines here can change the layout noticeably.

    Submit(["game: ctx.submit(req).await"])
    Lookup{"submit: a handler whose<br/>handle is still held?"}
    Unhandled["panic: no handler<br/>for the request"]
    Host["handler gets &req and a<br/>request::Resume; the game suspends"]
    Poisoned["Host poisoned; next step() panics:<br/>Resume dropped without being used"]
    Answered["answered: the response is<br/>stored until the next poll"]
    Done(["game: submit resolves<br/>to the response"])

    Submit --> Lookup
    Lookup -- "none" --> Unhandled
    Lookup -- "yes" --> Host
    Host -- "resume.with(value)" --> Answered
    Host -- "Resume dropped unused" --> Poisoned
    Answered --> Done

    style Submit fill:#2e5e30,stroke:#7fd082,stroke-width:2px,color:#ffffff
    style Done fill:#2e5e30,stroke:#7fd082,stroke-width:2px,color:#ffffff
    style Lookup fill:#7a3e14,stroke:#f0a060,stroke-width:2px,color:#ffffff
    style Answered fill:#7a3e14,stroke:#f0a060,stroke-width:2px,color:#ffffff
    style Host fill:#4b2e6b,stroke:#b48cf0,stroke-width:2px,color:#ffffff
    style Unhandled fill:#5c1f1f,stroke:#f07070,stroke-width:2px,color:#ffffff
    style Poisoned fill:#5c1f1f,stroke:#f07070,stroke-width:2px,color:#ffffff
```

Green is the game itself, orange is `posturn`'s request machinery, purple is the host application, and red is a panic.
If the game wants a chance to answer before the UI is asked, it [wraps the request in a
phase](./phases.md#making-a-request-overridable).

## Several listeners, one handler

**Decided:** there can be **any number of listeners** per event type, called in [priority
order](./events.md#ordering), and **at most one handler** per request type.

- **Several listeners can present one event at the same time.** For example, a message log writes its line and drops
  its `Resume` straight away, while the map view plays the walk animation and holds the game until it finishes.
- **A request's handler is replaced by dropping its handle first.** A screen that takes over a request from another
  (say, a debug console that answers input requests while it's open) has the old handle dropped, then registers its
  own; when it closes, the old screen registers again. Registering a second handler while the first is still alive
  panics, so two parts of the UI can never both think they answer the same request.

## Registering at any time

**Decided:** the UI can register and unregister listeners and handlers **at any time**, including between any two
`step()`s. Each stays registered for as long as the UI keeps its [handle](./events.md#handles), so the natural owner of
a handle is the part of the UI that presents the message. For example, each screen owns the handles for the messages
it presents, and switching screens drops the old one, unregistering everything it registered:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
/// Presents the battle for as long as it's open.
struct BattleScreen {
   /// Its listeners' and handlers' handles, of both kinds.
   handles: Vec<Handle>,
   // ...
}

impl BattleScreen {
   fn open(host: &Host<Rpg>, ui: &Rc<RefCell<Ui>>) -> Self;
}
```
<!-- SPDX-SnippetEnd -->

A listener meant to last as long as the `Host`, such as a message log, keeps its handle wherever the UI keeps the
`Host` itself, for example in the same struct.

**Registering happens between steps.** A callback can't register or unregister anything itself: it can't reach the
`Host`, only a `host::Ctx`. When something it sees calls for new handlers (say, a `BattleStartedEvent`, after which the
game will make battle requests), it **keeps its `event::Resume`**, which holds the game at that event. The UI loop then
registers the new handlers between steps, and only afterwards drops the `Resume`, so the game can't make a battle
request before something is there to answer it. The [worked example](./example.md#the-ui) does exactly this.

A UI therefore registers handlers for the requests the game can make before the first `step()` that could make them,
usually right after `Host::new`. A *missing* handler still can't be detected up front, because `posturn` can't know
which requests the game will make; it remains a [clear panic](./events.md#messages-nobody-receives) naming the request
type when the game first makes it. A UI doesn't need a listener for every event, only for the ones it presents.

## Resuming early

A callback may use its resume handle immediately, inside the callback: drop the `event::Resume`, or call `with` on the
`request::Resume`. In that case the game never actually suspends there: its future is ready on the first poll, and the
game carries on within the same `step()`. This is useful for UIs (or headless test harnesses, or AI players) that can
answer synchronously. An event whose listeners all drop their `Resume`s at once, like an event with no listeners at
all, never yields to the host.

## Under the hood

`emit` and `submit` look up the message's [definition](./events.md#definitions), set the `Registry`'s
[status](./coroutines.md#the-games-status) to say what the game is waiting on, call the callbacks, and then wait for
the resume handles to set it back to `InProgress`:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
impl<G: Game> game::Ctx<G> {
   pub async fn emit<E: Event>(&mut self, event: E) {
      // Freeze a copy of the listeners, so that `defs_by_type` isn't borrowed while they run.
      let Some(listeners) = self.registry().defs_by_type.borrow().get(&TypeId::of::<event::Def<E, G>>())
         .map(|def| def.downcast_ref::<event::Def<E, G>>().unwrap().freeze()) else { return };

      *self.registry().status.borrow_mut() = Status::Paused { event_name: type_name::<E>(), resume_count: 0 };

      // `emit` holds a `Resume` of its own while it calls the listeners, so that a listener dropping its `Resume`
      // straight away can't bring the count to zero before the next listener gets one.
      let own = event::Resume::<E, G>::new(&self.registry().status);

      // Call every listener, each with its own `Resume`. One whose handle was dropped in the meantime (by an earlier
      // listener, say) no longer upgrades, and is skipped.
      for listener in listeners.iter().filter_map(Weak::upgrade) {
         // One more outstanding:
         (listener.callback)(self.host_ctx(), &event, event::Resume::new(&self.registry().status));
      }
      drop(own); // If every listener has already dropped its `Resume`, the status is `InProgress` again.

      // Wait until it is; if it already is, this doesn't yield at all.
      poll_fn(|_| match *self.registry().status.borrow() {
         Status::InProgress => Poll::Ready(()),
         _ => Poll::Pending,
      }).await
   }

   pub async fn submit<R: Request>(&mut self, request: R) -> R::Response {
      let handler = self.registry().defs_by_type.borrow().get(&TypeId::of::<request::Def<R, G>>())
         .and_then(|def| def.downcast_ref::<request::Def<R, G>>().unwrap().handler.upgrade());
      let Some(handler) = handler else {
         panic!("no handler is registered for request `{}`", type_name::<R>());
      };

      *self.registry().status.borrow_mut() = Status::Waiting { request_name: type_name::<R>() };
      let response = Rc::new(Cell::new(None));
      (handler.callback)(self.host_ctx(), &request, request::Resume::new(&self.registry().status, &response));
      drop(handler); // The handler may be unregistered while the game waits.

      // Ready as soon as `with` has filled the slot, possibly inside the handler. An abandoned request never fills
      // it: the status is `Poisoned`, so `step()` panics instead of polling again.
      poll_fn(|_| response.take().map_or(Poll::Pending, Poll::Ready)).await
   }
}
```
<!-- SPDX-SnippetEnd -->

The `Host` checks the status in [`step()`](./driving.md) to tell whether polling would make progress, and whether
the game is poisoned. See [Under the hood](./coroutines.md) for the status and the resume handles themselves.
