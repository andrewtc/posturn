<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# Events

The game talks to the host application through **events**. They are **purely host-facing**: emitting one hands control
straight to the host application (the UI, but just as well audio, networking, or logging), and the game waits there
until the host answers. Nothing inside the game handles them. Overriding the game's own behavior from the inside is the
job of [phases](./phases.md), a separate mechanism.

By convention, the examples in this plan name event types with an `Event` suffix (`PartyMovedEvent`,
`PartyInputEvent`), so it's obvious at every use which kind of type it is.

## Every event has a response

**Decided:** an **event** is something the game hands to the host: something that happened, which the host may want to
present, or a question the game can't continue without, typically a player's decision. Event types must be **declared
explicitly** by implementing the `Event` trait, so that only types designed to be events can be emitted (and not, say,
an arbitrary `Vec<HashSet<Widget>>`). Its associated `Response` is what the game receives back. Emitting one suspends
the game until the host answers it or lets it go, and returns the answer, if there is one:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
/// Declares a type as an event that the game can emit.
pub trait Event: Any + Debug {
   /// What `ctx.emit(..)` resolves to, in `Some`. `()` for an event that only tells the host something.
   type Response: 'static;
}

/// The party moved one step.
#[derive(Debug)]
pub struct PartyMovedEvent { pub direction: Direction }
impl Event for PartyMovedEvent { type Response = (); }

ctx.emit(PartyMovedEvent { direction }).await; // -> Option<()>, once the UI has finished animating it.

/// The game needs to know what the party does next.
#[derive(Debug)]
pub struct PartyInputEvent;
impl Event for PartyInputEvent { type Response = PartyInput; }

// The game can't go on without a decision, so it insists on one.
match ctx.emit(PartyInputEvent).await.expect("the UI should answer `PartyInputEvent`") {
   PartyInput::Move { direction } => { /* ... */ }
   PartyInput::Rest { hours } => { /* ... */ }
   PartyInput::UseItem { item_idx } => { /* ... */ }
}
```
<!-- SPDX-SnippetEnd -->

**Decided: every event is `Any` and `Debug`.** `Any` asks for nothing beyond `'static`, and is what lets the host
[downcast](#eventunhandled) an event nobody handles. `Debug` lets it log one without knowing its type. It is usually
derived, which prints the event's name and its contents; a game with hidden information can write its own. `Display`
isn't required, since it can't be derived. The `Response` needs neither.

An event has **at most one handler** at a time, registered on the `Host`, which answers it through a resume handle:
`resume.with(response)`, or `resume.with_default()` when the `Response` implements `Default`. Or the handler lets it go
unanswered, with `resume.ignore()` or by dropping the handle. An event with no handler comes back from `Host::step()` instead, with
its resume handle (see [Events nobody handles](#events-nobody-handles)). The game gets `Some(response)` for an answer,
and `None` when nobody answered, so **the game decides what an unanswered event means**. An event that only tells the host something has `type Response = ();`. See [Handing
control to the UI](./ui_handlers.md).

This solves [input bloat](../input_bloat.md), [null input](../null_input.md), and [events vs.
input](../events_vs_input.md): every event has its own response type, an event that needs nothing back says so with
`()`, and `emit` hands the game exactly the type it asked for, or `None`. `emit` takes `&mut game::Ctx`, which is what
makes holding a borrow of the game across it a [compile error](./host.md#the-borrowing-rule).

### One kind of message

**Decided: there is one kind of message, not two.** Earlier drafts kept _events_ (broadcasts, with any number of
prioritized listeners and no response) apart from _requests_ (one handler, and a response). A `Response` type covers
both, since a notification is just an event whose response is `()`. The merge costs one thing: **one handler per
event.** A UI that presents an event in several places (a log line, a sound, a walk animation) fans it out from its one
handler.

In exchange there is one trait, one registration method, one resume handle, and one status.

### One type, one role

**Decided:** a type should be _either_ an `Event` _or_ a `Phase`, never both. Nothing in the design breaks if a type
implements both traits (each has entirely separate definitions and handles, so `ctx.emit(x)` and `ctx.run(x, ..)` would
simply go their separate ways), and stable Rust can't forbid it without negative trait bounds. But they would share a
name while having unrelated handlers and hooks, which is confusing to read and easy to get wrong. The documentation for
both traits will discourage it, and recommend separate types instead (e.g. `PartyMovedEvent` as the event and
`MovePhase` as the phase).

## Handles

**Decided:** registering anything returns an **RAII handle**, of one type shared by the whole crate: `game::Handle`
(re-exported by the prelude). `on_event` and [`on_phase`](./phases.md#hooks-form-a-chain) both return one. **The
handle owns what it registered:** it holds the only strong `Rc` to the handler or hook, and the `State` only refers to
it through a `Weak`. So **dropping the handle unregisters it**, and drops its closure straight away (or, if it is
running at that moment, as soon as that call returns). There is no way to give a handle up: a registration lasts
exactly as long as whoever owns its handle.

- **UI handlers** keep their handles in the part of the UI that presents the event, such as the screen it belongs to;
  see [Registering at any time](./ui_handlers.md#registering-at-any-time).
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
  the end of the statement, and the handler with it. The fix is to keep the handle.
- **Handles aren't generic, and there is only one kind.** A `Handle` names neither the type it was registered for nor
  whether it holds a handler or a hook, so one `Vec<Handle>` can hold all of a screen's or a game's handles.
- **Dropping a handle is always safe.** It only drops an `Rc`, and never borrows the `State`, so it can happen
  anywhere: inside a hook (including the hook being unregistered), inside a handler, or while the `State` itself is
  being dropped (for example, the handles in the game value when the game ends). A handle that outlives its `Host` keeps
  only its own registration alive, and dropping it frees that.
- **Handles are neither `Clone` nor `Send`.** There is exactly one per registration.

## Events nobody handles

**Decided: an event with no handler comes back from `step()`.** If no live handler is registered for it, `emit`
suspends the game just as if a handler had kept the resume handle, and that `step()` returns
`Step::Unhandled(unhandled)`. The [`event::Unhandled`](#eventunhandled) holds the event itself, by value, together with
its `event::Resume`. The host application handles it inline, in the same `match` it already uses for the step:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
loop {
   match host.step() {
      Step::Unhandled(unhandled) => unhandled
         .on(|_: PartyInputEvent, resume| ui.borrow_mut().prompt_party_action(resume))
         .on(|event: PartyMovedEvent, resume| ui.borrow_mut().start_walk_animation(event.direction, resume))
         .otherwise(|other| log::debug!("nobody presents {other:?}")), // Dropped: the game gets `None`.
      Step::Waiting => {}
      Step::GameOver => break,
   }
   ui.borrow_mut().update_and_render(&host.game().overworld);
}
```
<!-- SPDX-SnippetEnd -->

- **Handlers come first.** `step()` only returns an event that has no live handler. A UI can register handlers for
  the events it presents everywhere (a message log, say), and handle the rest inline.
- **Dropping the `Unhandled` lets the event go.** The `event::Resume` inside it drops too, so `emit` resolves to `None`
  at the next `step()`, as if a handler had called `ignore()`. A host application that doesn't care about an event, or
  any event, writes `Step::Unhandled(_) => {}`.
- **Keeping the `Unhandled` holds the game,** exactly as a handler that keeps its `event::Resume` does, and so does
  keeping the `event::Resume` taken out of it. Every later `step()` returns `Step::Waiting` until the `Resume` is
  answered or dropped, or the `Unhandled` is dropped with the `Resume` still inside.
- **Tests and headless harnesses read events in order.** A test steps the game, checks each event as it comes back,
  and answers it, without registering a handler per event type or sharing state with one through an
  `Rc<RefCell<..>>`.

### `event::Unhandled`

**Decided:** `event::Unhandled` isn't generic: it holds the event and its `event::Resume<E>` in one box, as a private
`event::Suspension<E>` behind the private trait `AnySuspension`. Rust's patterns match values, not types, so the host application finds out which event it is by
downcasting, one type at a time. `on` does that in a chain that reads like a `match`:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
/// `posturn::event::Unhandled`. An event that no handler was registered for, returned by `Host::step()` in
/// `Step::Unhandled`. Dropping it lets the event go unanswered. Its `Debug` prints the event, for example
/// `Unhandled(PartyMovedEvent { direction: North })`.
#[derive(Debug)]
pub struct Unhandled(Box<dyn AnySuspension>);

/// Private. An event the game is suspended on, and the handle that resumes it.
struct Suspension<E: Event>(E, Resume<E>);

/// Prints only the event.
impl<E: Event> Debug for Suspension<E> {
   fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { self.0.fmt(f) }
}

/// Private. A `Suspension<E>` with its `E` erased.
trait AnySuspension: Any + Debug {}
impl<E: Event> AnySuspension for Suspension<E> {}

impl Unhandled {
   /// For `emit`.
   pub(crate) fn new<E: Event>(event: E, resume: Resume<E>) -> Self { Self(Box::new(Suspension(event, resume))) }

   /// Whether the event is an `E`.
   pub fn is<E: Event>(&self) -> bool {
      let any: &dyn Any = &*self.0; // Upcasts `dyn AnySuspension`, stable since Rust 1.86.
      any.is::<Suspension<E>>()
   }

   /// The event and its resume handle, if the event is an `E`. Otherwise hands `self` back, to try another type.
   pub fn downcast<E: Event>(self) -> Result<(E, Resume<E>), Self> {
      if !self.is::<E>() { return Err(self) }
      let any: Box<dyn Any> = self.0;
      let Suspension(event, resume) = *any.downcast().expect("`is` checked the type");
      Ok((event, resume))
   }

   /// Calls `f` with the event and its resume handle if the event is an `E`, inferred from the type of `f`'s first
   /// parameter. Chain more `on`s to try other types.
   pub fn on<E: Event, R>(self, f: impl FnOnce(E, Resume<E>) -> R) -> Match<R> { Match(Err(self)).on(f) }
}

/// `posturn::event::Match`. A chain of `on`s: what the one that matched returned, or the event, if none has yet.
/// Dropping it before any has matched lets the event go unanswered.
pub struct Match<R>(Result<R, Unhandled>);

impl<R> Match<R> {
   /// Like `Unhandled::on`, but only if no earlier `on` matched.
   pub fn on<E: Event>(self, f: impl FnOnce(E, Resume<E>) -> R) -> Self {
      Match(self.0.or_else(|unhandled| unhandled.downcast::<E>().map(|(event, resume)| f(event, resume))))
   }

   /// What the `on` that matched returned. If none did, calls `f` with the event.
   pub fn otherwise(self, f: impl FnOnce(Unhandled) -> R) -> R { self.0.unwrap_or_else(f) }
}
```
<!-- SPDX-SnippetEnd -->

- **`AnySuspension` is what makes `Debug` work.** A `dyn Any` prints as `Any { .. }`, whatever is inside. `dyn Event` isn't an
  option: it would have to name one `Response`, and it would leave the `event::Resume` in a box of its own.
- **`Unhandled: Debug` also lets a test `unwrap()` a `downcast`,** and a failure prints the event that came instead.
- **The event comes by value.** No handler, and nothing else, ever sees it, so the host application may keep it.
- **At most one `on` runs,** the first whose event type matches. Its closure owns the `event::Resume`, and may answer
  it, store it, or drop it, just as a handler may.
- **`otherwise` is optional.** The set of event types is open, so no chain is exhaustive. Without an `otherwise`, an
  event that no `on` matched drops with the chain, and the game gets `None`. A test that expects to see every event
  ends the chain with an `otherwise` that panics, printing it with `{other:?}`.

### What `None` means to the game

**Decided: an unanswered event resolves to `None`.** If the event's `event::Resume` goes unanswered (with `ignore()`,
or by being dropped, by a handler or with its `Unhandled`), `emit` returns `None` once the game is polled again. This
is not an error: the game decides what it means.

- **A notification nobody presents** is usually fine, so the game ignores the `Option<()>`. A UI therefore only
  answers the events it presents or decides, and a headless test harness or AI player only the ones it cares about.
- **A decision nobody made** can fall back to a default (`unwrap_or`), end the game with
  [`game_over`](./driving.md#ending-the-game), or panic with `expect`, naming what was missing, if the game can't do
  without it.
- **`Option<T>` responses are rarely needed.** "No answer" is already `None`, so a `Response` of `Option<T>` would make
  `emit` return `Option<Option<T>>`. Answering "nothing" is what `ignore()` is for.

## Definitions

**Decided:** each event type's registration lives in a **definition**, stored in the `State`: `event::Def<E, G>`
refers to the event's one **handler** (`event::Handler<E, G>`), if any, which holds its callback, the host
application's `Fn` with its type erased. Both are generic over the game type `G` too, because every callback receives
a `host::Ctx<'_, G>`.

**Decided: handles own registrations; nothing else does.** Each handler lives in exactly one `Rc`, held by its
[handle](#handles). The definition only holds a `Weak` to it, so a handler whose handle has been dropped simply fails
to upgrade.

The `State` stores every definition in one `HashMap`, `defs_by_type`, keyed by the **definition's own type**
(`TypeId::of::<event::Def<E, G>>()`), as `Box<dyn Any>`. Dispatch downcasts to the concrete `Def<E, G>`, so the real
`Event` and `Response` types appear throughout. Only an event with no handler is ever boxed, in an
[`event::Unhandled`](#eventunhandled) (see [Storing definitions](./host.md#storing-definitions)).

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In `posturn::event` (all private except `Event`, `Resume`, `Unhandled` and `Match`):

/// The definition of event `E`.
struct Def<E: Event, G: Game> {
   /// The one handler, if it is registered. Dead once its handle drops.
   handler: Weak<Handler<E, G>>,
}

/// The registered handler, owned by its `Handle`.
struct Handler<E: Event, G: Game> {
   callback: Box<Callback<E, G>>,
}

/// A handler's callback, with the type of its closure erased. `Fn`, not `FnMut`, so that it can be called through the
/// shared `Rc` its handler lives in; state it needs to change belongs in the UI's own state.
type Callback<E, G> = dyn Fn(host::Ctx<'_, G>, &E, Resume<E>);
```
<!-- SPDX-SnippetEnd -->

### Registration

`Host::on_event` (`&mut self`) boxes the host application's callback, then borrows the `State` mutably, gets or
creates `E`'s definition, downcasts it with `downcast_mut::<event::Def<E, G>>()`, and inserts the new handler. It
**panics if the event already has a live handler**, naming the event type:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
impl<E: Event, G: Game> event::Def<E, G> {
   fn insert(&mut self, callback: Box<Callback<E, G>>) -> Handle {
      if self.handler.strong_count() > 0 {
         panic!("event `{}` already has a handler; drop its `Handle` first", type_name::<E>());
      }
      let handler = Rc::new(Handler { callback });
      self.handler = Rc::downgrade(&handler);
      Handle(handler) // The only strong `Rc`, erased to `Rc<dyn Any>`.
   }
}

// In `posturn::game`:

/// Returned by `on_event` and `on_phase`. Owns what it registered: dropping it unregisters it.
#[must_use = "dropping the handle unregisters immediately"]
pub struct Handle(
   /// The only strong reference to the handler or hook. Never read: it only keeps it alive.
   pub(crate) Rc<dyn Any>,
);
```
<!-- SPDX-SnippetEnd -->

**Decided: one `Handle` for the whole crate**, in `posturn::game`, next to the `State` it registers into. Every
handle holds nothing but an `Rc<dyn Any>`, so separate `event::Handle` and `phase::Handle` types would be identical.
One newtype, whose field is `pub(crate)` so that each module's `insert` can build it directly, keeps the API smaller
and lets one `Vec<Handle>` hold handles of every kind.

`Handle` needs no `Drop` impl: dropping its `Rc` is all that unregistering takes. A dead handler's `Weak` simply stops
upgrading, which is what lets the next `on_event` take its place. Dropping a handle borrows nothing, and `posturn`
never holds a borrow of the `State` across an `.await` or a callback, so registering from the UI between steps can
never find it borrowed (see [the borrowing rule](./host.md#the-borrowing-rule)).

How the game hands an event to its handler, and waits for the answer, is covered in [Handing control to the
UI](./ui_handlers.md#under-the-hood).
