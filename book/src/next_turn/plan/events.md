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
pub trait Event: 'static {
   /// What `ctx.emit(..)` resolves to, in `Some`. `()` for an event that only tells the host something.
   type Response: 'static;
}

/// The party moved one step.
pub struct PartyMovedEvent { pub direction: Direction }
impl Event for PartyMovedEvent { type Response = (); }

ctx.emit(PartyMovedEvent { direction }).await; // -> Option<()>, once the UI has finished animating it.

/// The game needs to know what the party does next.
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

An event has **at most one handler** at a time, registered on the `Host`, which answers it through a resume handle:
`resume.with(response)`, or `resume.with_default()` when the `Response` implements `Default`. Or the handler lets it go
unanswered, with `resume.ignore()` or by dropping the handle. The game gets `Some(response)` for an answer, and `None`
when nobody answered, so **the game decides what an unhandled event means** (see [Events nobody
handles](#events-nobody-handles)). An event that only tells the host something has `type Response = ();`. See [Handing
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

**Decided: an unhandled event resolves to `None`.** If the event has no handler, `emit` returns `None` straight away,
without yielding to the host. If its handler lets the `event::Resume` go unanswered (with `ignore()`, or by dropping
it), `emit` returns `None` once the game is polled again. Neither is an error: the game decides what it means.

- **A notification nobody presents** is usually fine, so the game ignores the `Option<()>`. A UI therefore only
  registers handlers for the events it presents or answers, and a headless test harness or AI player only for the ones
  it cares about.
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
`Event` and `Response` types appear throughout, and no event is ever boxed as `dyn Any` (see [Storing
definitions](./host.md#storing-definitions)).

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In `posturn::event` (all private except `Event` and `Resume`):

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
type Callback<E, G> = dyn Fn(host::Ctx<'_, G>, &E, Resume<E, G>);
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
