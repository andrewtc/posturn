<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# Events and requests

The game talks to the host application through two kinds of message, which are deliberately kept apart. Both are
**purely host-facing**: sending one hands control straight to the host application (the UI, but just as well audio,
networking, or logging), and the game waits there until the host lets it continue. Nothing inside the game listens to
them. Overriding the game's own behavior from the inside is the job of [phases](./phases.md), a separate mechanism.

By convention, the examples in this plan name event types with an `Event` suffix (`PartyMovedEvent`) and request types
with a `Request` suffix (`PartyInputRequest`), so it's obvious at every use which kind of message a type is.

## Events are broadcasts

**Decided:** an **event** is something that happened in the game that the host may want to present. Event types must
be **declared explicitly** by implementing the `Event` trait, so that only types designed to be events can be emitted
(and not, say, an arbitrary `Vec<HashSet<Widget>>`). Emitting one suspends the game until every listener has let
it continue (for example, once the UI has finished animating it), and returns nothing:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
/// Declares a type as an event that the game can emit.
pub trait Event: 'static {
   /// Orders this event's listeners: the greatest runs first. Use `()` if only registration order should matter.
   type Priority: Ord + 'static;
}

/// The party moved one step.
pub struct PartyMovedEvent { pub direction: Direction }
impl Event for PartyMovedEvent { type Priority = (); }

ctx.emit(PartyMovedEvent { direction }).await; // -> ()
```
<!-- SPDX-SnippetEnd -->

An event can have **any number of listeners**, all registered on the `Host`. Emitting it calls **every one of them,
synchronously and in order**, then waits until all of them have let the game continue. See [Handing control to the
UI](./ui_handlers.md).

## Requests expect a response

**Decided:** a **request** asks the host for something the game can't continue without, typically a player's decision.
A request type implements `Request`, whose associated `Response` is what the game receives:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
pub trait Request: 'static {
   /// What `ctx.submit(..)` resolves to.
   type Response: 'static;
}

/// The game needs to know what the party does next.
pub struct PartyInputRequest;
impl Request for PartyInputRequest { type Response = PartyInput; }

match ctx.submit(PartyInputRequest).await {
   PartyInput::Move { direction } => { /* ... */ }
   PartyInput::Rest { hours } => { /* ... */ }
   PartyInput::UseItem { item_idx } => { /* ... */ }
}
```
<!-- SPDX-SnippetEnd -->

A request has **exactly one handler** at a time, registered on the `Host`, which answers it through a resume handle.
Since there is only ever one, `Request` has no `Priority`. See [Handing control to the UI](./ui_handlers.md).

Together these solve [input bloat](../input_bloat.md), [null input](../null_input.md), and
[events vs. input](../events_vs_input.md): every request has its own response type, events need no response at all,
and the two can never be confused. Both `emit` and `submit` take `&mut game::Ctx`, which is what makes holding a borrow
of the game across them a [compile error](./host.md#the-borrowing-rule).

### One type, one role

**Decided:** a type should be _either_ an `Event`, a `Request`, _or_ a `Phase`, never more than one. Nothing in the
design breaks if a type implements several of the traits (each kind has entirely separate definitions, handles, and
futures, so `ctx.emit(x)`, `ctx.submit(x)`, and `ctx.run(x, ..)` would simply go their separate ways), and stable Rust
can't forbid it without negative trait bounds. But they would share a name while having unrelated listeners, which is
confusing to read and easy to get wrong. The documentation for all three traits will discourage it, and recommend
separate types instead (e.g. `PartyMovedEvent` as the event and `MovePhase` as the phase).

## Priorities

**Decided:** every event listener is registered with a **priority**, whose type is the event's associated `Priority`
(any `Ord` type). Priorities decide the order in which an event's listeners are called (see [Ordering](#ordering)).
[Phase hooks](./phases.md#priorities) are ordered the same way, by their phase's own `Priority`; the two are
unrelated, since listeners and hooks are never sorted together.

**`()` is a valid priority**, and the usual one for events. An event whose listeners should be ordered by registration
alone uses `type Priority = ();`, and registers every listener with `()`. All of its listeners then have equal
priority, so the most recently registered runs first.

A UI that does care about the order can name its layers in an enum. Deriving `Ord` on an enum orders its variants by
declaration, so the variant declared last runs first:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
/// Who sees an event first: the message log, then the HUD, then the map view.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer { Map, Hud, Log }

impl Event for PartyDamagedEvent { type Priority = Layer; }
```
<!-- SPDX-SnippetEnd -->

**Why `Ord`, not `PartialOrd`?** Inserting a listener before the first one of equal or lower priority would still
produce a valid order for a `PartialOrd` priority. But two _incomparable_ priorities would be ordered by whichever was
registered first, the opposite of the newest-first rule for equal priorities, and harder to predict. Requiring `Ord`
keeps the rule simple: every pair of listeners is ordered by priority, then by registration.

## Ordering

**Decided:** an event's listeners are called in order of **priority, greatest first**. **Among equal priorities, the
most recently registered is called first.**

Since every listener is called within the same `step()`, before the game waits on any of them, the order only decides
what happens _first_: which listener starts its animation, writes its log line, or queues its sound before the others.
No listener can hold back, change, or swallow the event for the listeners after it.

## Handles

**Decided:** registering anything returns an **RAII handle**, of one type shared by the whole crate: `game::Handle`
(re-exported by the prelude). `on_event`, `on_request`, and [`on_phase`](./phases.md#hooks-form-a-chain) all return one.
**The handle owns what it registered:** it holds the only strong `Rc` to the listener, handler, or hook, and the
`Registry` only refers to it through a `Weak`. So **dropping the handle unregisters it**, and drops its closure straight
away (or, if it is running at that moment, as soon as that call returns). There is no way to give a handle up: a
registration lasts exactly as long as whoever owns its handle.

- **UI listeners and handlers** keep their handles in the part of the UI that presents the message, such as the
  screen it belongs to; see [Registering at any time](./ui_handlers.md#registering-at-any-time).
- **Hooks that last the whole game** keep their handles **in a field of the [game value](./games.md)**. It lives
  exactly as long as the game, so the handles do too.
- **Hooks that last until something in the game changes** keep their handles in the game value too, on the object that
  represents that something, as `Poison` does below, so the game can drop them when it changes.
- **Hooks that last as long as something else** keep their handles in whatever represents that thing: a field of a
  struct, or a local variable in an `async fn` that only hooks a phase while it runs.

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In the RPG's game value, `Rpg` (see "Example: an RPG"):
pub struct Rpg {
   pub overworld: Overworld,
   pub effects: Effects,
   // ...
}

/// The party's status effects. Each effect owns the handles of the hooks that implement it.
pub struct Effects { pub poison: Option<Poison> }

pub struct Poison { _on_move: Handle }

// While the party is poisoned, every step costs health.
let on_move = ctx.on_phase(Priority::Rules, async |ctx: &mut game::Ctx<Rpg>, phase: MovePhase, next| {
   ctx.game_mut().overworld.damage_party(1);
   next.forward(ctx, phase).await
});
ctx.game_mut().effects.poison = Some(Poison { _on_move: on_move });

// Later, curing the poison drops the `Poison`, and with it the handle, which unregisters the hook.
ctx.game_mut().effects.poison = None;
```
<!-- SPDX-SnippetEnd -->

- **Handles are `#[must_use]`.** Writing `host.on_event(..);` on its own warns, because the handle would be dropped at
  the end of the statement, and the listener with it. The fix is to keep the handle.
- **Handles aren't generic, and there is only one kind.** A `Handle` names neither the type it was registered for
  nor whether it holds a listener, a handler, or a hook, so one `Vec<Handle>` can hold all of a screen's or a game's
  handles.
- **Dropping a handle is always safe.** It only drops an `Rc`, and never borrows the `Registry`, so it can happen
  anywhere: inside a hook (including the hook being unregistered), inside a listener, or while the `Registry` itself is
  being dropped (for example, the handles in the game value when the game ends). A handle that outlives its `Host` keeps
  only its own registration alive, and dropping it frees that.
- **Handles are neither `Clone` nor `Send`.** There is exactly one per registration.

## Messages nobody receives

- **An event with no listeners completes immediately. Decided.** An event is a broadcast; if nobody is listening,
  there is nothing to wait for, and `emit` simply returns `()` without yielding to the host. A UI therefore only
  registers listeners for the events it actually presents, such as the ones it animates. The same goes for an event
  whose listeners all let it continue straight away.
- **A request with no handler panics. Decided.** The game can't continue without a response, so `submit` panics with
  a message naming the request type. It doesn't wait for a handler to turn up: a missing handler is a bug in the UI,
  and is easiest to find at the point where it is first needed.

## Definitions

**Decided:** each message type's registrations live in a **definition**, stored in the `Registry`:

- **`event::Def<E, G>`** refers to the event's **listeners** in one sorted list. Each listener
  (`event::Listener<E, G>`) holds its priority and its callback, the host application's `Fn` with its type erased.
- **`request::Def<R, G>`** refers to the request's one **handler** (`request::Handler<R, G>`), if any, which holds its
  callback.

All of them are generic over the game type `G` too, because every callback receives a `host::Ctx<'_, G>`.

**Decided: handles own registrations; nothing else does.** Each listener or handler lives in exactly one `Rc`, held by
its [handle](#handles). Definitions only hold `Weak`s to it, so a listener whose handle has been dropped simply fails to
upgrade, and is skipped.

The `Registry` stores every definition in one `HashMap`, `defs_by_type`, keyed by the **definition's own type**
(`TypeId::of::<event::Def<E, G>>()` or `TypeId::of::<request::Def<R, G>>()`), as `Box<dyn Any>`. Dispatch downcasts
to the concrete
`Def<E, G>` / `Def<R, G>`, so the real `Event`, `Request`, and `Response` types appear throughout, and no message is
ever boxed as `dyn Any` (see [Storing definitions](./host.md#storing-definitions)).

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In `posturn::event` (all private except `Event` and `Resume`):

/// The definition of event `E`.
struct Def<E: Event, G: Game> {
   /// Sorted: greatest priority first; among equal priorities, the most recently registered first.
   listeners: Vec<Weak<Listener<E, G>>>,
}

/// One registered listener, owned by its `Handle`.
struct Listener<E: Event, G: Game> {
   priority: E::Priority,
   callback: Box<Callback<E, G>>,
}

/// A listener's callback, with the type of its closure erased. `Fn`, not `FnMut`, so that it can be called through the
/// shared `Rc` its listener lives in; state it needs to change belongs in the UI's own state.
type Callback<E, G> = dyn Fn(host::Ctx<'_, G>, &E, Resume<E, G>);

// In `posturn::request` (all private except `Request` and `Resume`):

/// The definition of request `R`.
struct Def<R: Request, G: Game> {
   /// The one handler, if it is registered. Dead once its handle drops.
   handler: Weak<Handler<R, G>>,
}

/// The registered handler, owned by its `Handle`.
struct Handler<R: Request, G: Game> {
   callback: Box<Callback<R, G>>,
}

type Callback<R, G> = dyn Fn(host::Ctx<'_, G>, &R, Resume<R, G>);
```
<!-- SPDX-SnippetEnd -->

### Registration

`Host::on_event` boxes the host application's callback, then borrows `defs_by_type` mutably, gets or creates `E`'s
definition, downcasts it with `downcast_mut::<event::Def<E, G>>()`, and inserts the new listener. `Host::on_request`
does the same for `R`, but **panics if the request already has a live handler**, naming the request
type:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
impl<E: Event, G: Game> event::Def<E, G> {
   fn insert(&mut self, priority: E::Priority, callback: Box<Callback<E, G>>) -> Handle {
      // Forget listeners whose handles were dropped since the last registration. Nothing is dropped between here and
      // the end of `insert`, so every `upgrade` below succeeds.
      self.listeners.retain(|listener| listener.strong_count() > 0);

      // Before the first listener of equal or lower priority: the newest of equals runs first.
      let at = self.listeners.iter()
         .position(|listener| listener.upgrade().is_some_and(|listener| listener.priority <= priority))
         .unwrap_or(self.listeners.len());
      let listener = Rc::new(Listener { priority, callback });
      self.listeners.insert(at, Rc::downgrade(&listener));
      Handle(listener) // The only strong `Rc`, erased to `Rc<dyn Any>`.
   }
}

impl<R: Request, G: Game> request::Def<R, G> {
   fn insert(&mut self, callback: Box<Callback<R, G>>) -> Handle {
      if self.handler.strong_count() > 0 {
         panic!("request `{}` already has a handler; drop its `Handle` first", type_name::<R>());
      }
      let handler = Rc::new(Handler { callback });
      self.handler = Rc::downgrade(&handler);
      Handle(handler)
   }
}

// In `posturn::game`:

/// Returned by `on_event`, `on_request`, and `on_phase`. Owns what it registered: dropping it unregisters it.
#[must_use = "dropping the handle unregisters immediately"]
pub struct Handle(
   /// The only strong reference to the listener, handler, or hook. Never read: it only keeps it alive.
   pub(crate) Rc<dyn Any>,
);
```
<!-- SPDX-SnippetEnd -->

**Decided: one `Handle` for the whole crate**, in `posturn::game`, next to the `Registry` it registers into. Every
handle holds nothing but an `Rc<dyn Any>`, so separate `event::Handle`, `request::Handle`, and `phase::Handle` types
would be identical. One newtype, whose field is `pub(crate)` so that each module's `insert` can build it directly, keeps
the API smaller and lets one `Vec<Handle>` hold handles of every kind.

`Handle` needs no `Drop` impl: dropping its `Rc` is all that unregistering takes. An event listener's `Weak` stays in
the definition until the next registration for the same event type prunes it; until then, dispatch skips it. A dead
request handler's `Weak` simply stops upgrading, which is what lets the next `on_request` take its place. Nothing
borrows `defs_by_type` across an `.await` or a callback, so dropping handles from inside a callback, or
registering from the UI between steps, can never find one borrowed.

How the game hands an event or request to these listeners and handlers, and waits for them, is covered in [Handing
control to the UI](./ui_handlers.md#under-the-hood).
