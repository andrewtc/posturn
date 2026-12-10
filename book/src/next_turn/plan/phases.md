<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# Phases and hooks

[Events and requests](./events.md) only ever reach the host application. The game's own code needs a different
mechanism to be changed **from the inside**: by its rules, by optional rules, or by mods. That mechanism is the
**phase**.

**Decided:** a **phase** is a named section of game code that others can override, middleware-style. The game runs a
phase with `ctx.run(phase, body)`, where `body` is the phase's default behavior. **Hooks** registered for that phase
type wrap the body: each one can change the phase before passing it on, run code before or after the rest, or replace
the body entirely.

**Decided: phases never yield to the host by themselves.** Running a phase, walking its hooks, and reaching its body
happen entirely inside the game, within the same `step()`. A hook or a body _can_ still suspend the game, but only
indirectly, the same way any game code does: by emitting an event or submitting a request through its `game::Ctx`.

By convention, the examples in this plan name phase types with a `Phase` suffix (`MovePhase`), like `Event` and
`Request` types.

## The `Phase` trait

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
/// Declares a type as a phase: a section of game code that hooks can override.
pub trait Phase: 'static {
   /// What running the phase produces, e.g. whether a move succeeded. Use `()` if it produces nothing.
   type Output;
   /// Orders this phase's hooks: the greatest runs first. Use `()` if only registration order should matter.
   type Priority: Ord + 'static;
}

/// The party takes one step. Hooks may change the direction, add effects, or stop the move.
pub struct MovePhase { pub direction: Direction }
impl Phase for MovePhase {
   type Output = ();
   type Priority = Priority; // The game's own `Priority`, below.
}
```
<!-- SPDX-SnippetEnd -->

A phase value carries everything its hooks and its body need to know, and is passed down the chain **by value**, so a
hook can modify or replace it before passing it on.

## Running a phase

**Decided:** the game runs a phase with `game::Ctx::run`, giving it the phase value and the phase's **body**, an async
function or async closure:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
impl<G: Game> game::Ctx<G> {
   /// Runs `phase` through its hooks, greatest priority first, and finally through `body`, unless a hook overrides it.
   pub async fn run<P: Phase>(
      &mut self,
      phase: P,
      body: impl AsyncFnOnce(&mut game::Ctx<G>, P) -> P::Output + 'static,
   ) -> P::Output;
}

// In the game:
ctx.run(MovePhase { direction }, move_party).await;

/// The body of `MovePhase`: what a move does when no hook overrides it.
async fn move_party(ctx: &mut game::Ctx<Rpg>, phase: MovePhase) {
   if ctx.game_mut().overworld.try_move(phase.direction) {
      ctx.emit(PartyMovedEvent { direction: phase.direction }).await; // The UI animates the walk.
   }
}
```
<!-- SPDX-SnippetEnd -->

- **The body is the innermost link of the chain.** With no hooks registered, `run` simply calls it.
- **The body is `'static`.** It is boxed and carried down the chain together with the hooks, which can't name its
  type, so it can't borrow the caller's locals. That costs little: everything the body needs either travels in the
  phase value (which hooks may change on the way) or lives in the game value.
- **`run` takes `&mut game::Ctx`,** like `emit` and `submit`. A phase doesn't yield to the host by itself, but its hooks
  and its body may, so holding a borrow of the game across `ctx.run(..)` is a [compile
  error](./host.md#the-borrowing-rule) too.

## Hooks form a chain

**Decided:** a **hook** is an `AsyncFn` that receives the context, the phase by value, and a `phase::Next<P, G>` for the
rest of the chain, and returns the phase's `Output`. Hooks are registered with a [priority](#priorities) through
`Registry` (during [setup](./games.md)) or `game::Ctx` (at any time during the game), and registering one returns a
[handle](./events.md#handles) that keeps it registered:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In `impl SetUp for Rpg`:
fn set_up(&mut self, registry: &mut Registry<Self>) {
   // The game's own rules. The game value lives as long as the game, so the handle it keeps keeps the hook registered
   // for good.
   self.handles.push(registry.on_phase(Priority::Rules, advance_clock));
}

async fn advance_clock(
   ctx: &mut game::Ctx<Rpg>, phase: MovePhase, next: phase::Next<MovePhase, Rpg>,
) {
   // Code before the rest of the chain...
   ctx.game_mut().overworld.time_of_day += GameDuration::minutes(1);

   // Defer to the rest of the chain, like calling the base implementation of a `virtual` fn.
   next.forward(ctx, phase).await;

   // ...and code after it, which may emit events, submit requests, or run other phases.
   evaluate_triggers(ctx).await;
}
```
<!-- SPDX-SnippetEnd -->

The same method exists on `Registry` and `game::Ctx`, and takes `&self`, since registering never suspends the game:

- `on_phase<P: Phase>(&self, priority: P::Priority, F) -> Handle` with
  `F: AsyncFn(&mut game::Ctx<G>, P, phase::Next<P, G>) -> P::Output + 'static`, where `G` is the game type.

The `Host` has no `on_phase`. Hooks receive `&mut game::Ctx`, and with it [write access](./host.md#the-ui-only-reads) to
the game value, which the UI never gets.

Because `phase::Next<P, G>` knows `P::Output` from the `Phase` impl, a hook written as an `async fn` only names the
phase type and the game: `next: phase::Next<MovePhase, Rpg>`. In closures both are inferred. The game is there because
a hook receives the `game::Ctx<G>`, with which it can [end the game](./driving.md#ending-the-game). A hook meant
for any game (a mod's, say) is generic over it: `next: phase::Next<MovePhase, G>`, with `G: Game`. `AsyncFn` needs
Rust 1.85.

A hook can:

- **Modify or replace** the phase before passing it on with `next.forward(ctx, phase)`.
- **Post-process** the output: run code after `next.forward(..)` returns, and change the value before returning it.
- **Override** the rest of the chain, body included, by not calling `next` at all and returning an output of its own.
  If the body is what would have emitted an event or submitted a request, the UI never sees it.
- **`await` anything that takes `&mut game::Ctx`**, including emitting events, submitting requests, running other phases
  (or the same phase again), or running a whole minigame.
- **Register or unregister hooks,** including for its own phase type. A hook registered while a phase is on its way
  down its chain only sees later runs; see [Definitions and dispatch](#definitions-and-dispatch).

`forward` consumes the `Next`, so the rest of the chain runs at most once per hook invocation.

**Decided: hooks are `AsyncFn`, not `AsyncFnMut`.** A hook doesn't keep state of its own: game state belongs in the
[game value](./games.md#borrowing-the-game). This lets `posturn` call a hook through the shared `Rc` it lives in,
without a `RefCell` that a hook running its own phase again (directly or through another phase) would find already
borrowed.

### Making a request overridable

Requests go [straight to the host](./events.md#requests-expect-a-response), so the game's code can't intercept one.
A game that wants mods (or its own rules) to answer some requests without asking the player wraps the request in a
phase whose body submits it:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
/// The party decides what to do next. By default, the player is asked.
pub struct ChooseActionPhase;
impl Phase for ChooseActionPhase {
   type Output = PartyInput;
   type Priority = Priority;
}

let input = ctx.run(ChooseActionPhase, async |ctx: &mut game::Ctx<Rpg>, _| {
   ctx.submit(PartyInputRequest).await
}).await;
```
<!-- SPDX-SnippetEnd -->

A hook for `ChooseActionPhase` that returns an input of its own (an AI-controlled party, say) overrides the body, so
the request is never submitted. The [worked example](./example.md#a-mod-that-overrides-behavior) does this.

## Priorities

**Decided:** every hook is registered with a **priority**, whose type is the phase's associated `Priority` (any `Ord`
type). Priorities decide the order of a phase's hooks (see [Ordering](#ordering)). [Event
listeners](./events.md#priorities) are ordered the same way, by their event's own `Priority`; the two are unrelated,
since hooks and listeners are never sorted together.

**`()` is a valid priority.** A phase whose hooks should be ordered by registration alone uses `type Priority = ();`,
and registers every hook with `()`. All of its hooks then have equal priority, so the most recently registered runs
first, like a plain stack of overrides.

A game typically defines one priority type for all of its phases, naming the layers it's built from. Deriving `Ord` on
an enum orders its variants by declaration, so the variant declared last runs first:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
/// Who sees a phase first: mods, then the game's own rules, then the body.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
   Rules,
   Mods,
}
```
<!-- SPDX-SnippetEnd -->

**Why `Ord`, not `PartialOrd`?** Inserting a hook before the first one of equal or lower priority would still produce
a valid order for a `PartialOrd` priority. But two _incomparable_ priorities would be ordered by whichever was
registered first, the opposite of the newest-first rule for equal priorities, and harder to predict. Requiring `Ord`
keeps the rule simple: every pair of hooks is ordered by priority, then by registration. A game that wants
floating-point priorities can wrap them in a newtype whose `Ord` uses `f32::total_cmp`.

## Ordering

**Decided:** a phase's hooks run in order of **priority, greatest first**. **Among equal priorities, the most recently
registered runs first.** Within one priority, registering a hook therefore wraps the existing behavior, and it decides
whether to `forward` into it, like a stack of overrides. Across priorities, the priority type decides which layer
wraps which. The body always comes last.

"Runs first" means outermost: the first hook sees the phase first, and decides whether and when the rest of the chain
sees it. With the `Priority` enum above, a mod's hooks wrap the game's rules, and the rules wrap the body.

Newest-first within a priority suits hooks that come and go during the game. A hook registered for the length of a
cutscene or a status effect intercepts the phase at its priority, and gives control back simply by having its handle
dropped.

A richer way to state ordering (dependencies between the hooks of different rules and mods, expressed through a builder
or a procedural macro) is [future work](./future_work.md).

## Definitions and dispatch

**Decided:** each phase type's hooks live in a **definition**, `phase::Def<P, G>`, which refers to them in one sorted
list. Each **hook** (`phase::Hook<P, G>`) holds its priority and its callback, the user's `AsyncFn` with its type
erased.

**Decided:** each run of a phase is tracked by one **chain**, created by `run`: a frozen copy of the definition's list,
the index of the next hook to try, and the body. Unlike the old message chains, nothing else needs to share it (no host
callback waits on it), so the chain is **owned by the `Next`** and moves with it from hook to hook. There is no `Rc`
around it and no `Cell` inside it.

**Decided: handles own hooks; nothing else does.** Each hook lives in exactly one `Rc`, held by its
[handle](./events.md#handles). Definitions and chains only hold `Weak`s to it, so a hook whose handle has been dropped
simply fails to upgrade, wherever it is referred to, and is skipped.

The `Registry` stores definitions in one `HashMap`, `defs_by_type`, keyed by the **definition's own type**
(`TypeId::of::<Def<P, G>>()`), as `Box<dyn Any>`.
Dispatch downcasts to the concrete `Def<P, G>`, so the real `Phase`
and `Output` types appear throughout (see [Storing definitions](./host.md#storing-definitions)).

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In `posturn::phase` (all private except `Phase` and `Next`):

/// The definition of phase `P`.
struct Def<P: Phase, G: Game> {
   /// Sorted: greatest priority first; among equal priorities, the most recently registered first.
   hooks: Vec<Weak<Hook<P, G>>>,
}

/// One registered hook, owned by its `Handle`.
struct Hook<P: Phase, G: Game> {
   priority: P::Priority,
   callback: Box<dyn Callback<P, G>>,
}

/// A hook, with the type of its closure erased, so that its type depends only on `P`. A trait rather than a `dyn Fn`
/// alias, because the future borrows the callback: `call` can name that borrow's lifetime, which an `Fn` signature
/// can't.
trait Callback<P: Phase, G: Game> {
   /// Boxing the future is what lets a hook's `next.forward(..)` recurse. The future borrows the callback, which
   /// `forward` keeps alive while it runs.
   fn call<'a>(&'a self, ctx: &'a mut game::Ctx<G>, phase: P, next: Next<P, G>) -> LocalBoxFuture<'a, P::Output>;
}

impl<P: Phase, G: Game, F: AsyncFn(&mut game::Ctx<G>, P, Next<P, G>) -> P::Output + 'static> Callback<P, G> for F {
   fn call<'a>(&'a self, ctx: &'a mut game::Ctx<G>, phase: P, next: Next<P, G>) -> LocalBoxFuture<'a, P::Output> {
      Box::pin(self(ctx, phase, next))
   }
}

/// A phase's body, with the type of its closure erased. Called at most once, so `call` consumes it.
trait Body<P: Phase, G: Game> {
   fn call<'a>(self: Box<Self>, ctx: &'a mut game::Ctx<G>, phase: P) -> LocalBoxFuture<'a, P::Output>;
}

impl<P: Phase, G: Game, F: AsyncFnOnce(&mut game::Ctx<G>, P) -> P::Output + 'static> Body<P, G> for F {
   fn call<'a>(self: Box<Self>, ctx: &'a mut game::Ctx<G>, phase: P) -> LocalBoxFuture<'a, P::Output> {
      Box::pin((*self)(ctx, phase))
   }
}

/// One run of a phase on its way down its hooks. Owned by the `Next` that carries it.
struct Chain<P: Phase, G: Game> {
   /// A frozen copy of the definition's list, taken when the phase was run.
   hooks: Box<[Weak<Hook<P, G>>]>,
   /// The index of the next hook to try.
   next: usize,
   /// The innermost link, given to `run`.
   body: Box<dyn Body<P, G>>,
}

/// The rest of the chain, handed to each hook.
pub struct Next<P: Phase, G: Game> {
   chain: Chain<P, G>,
}

impl<P: Phase, G: Game> Next<P, G> {
   pub async fn forward(mut self, ctx: &mut game::Ctx<G>, phase: P) -> P::Output {
      while let Some(weak) = self.chain.hooks.get(self.chain.next) {
         // Its handle was dropped after the copy was taken: skip it. Otherwise, holding the `Rc` keeps the hook alive
         // while it runs, even if its handle is dropped in the meantime.
         let hook = weak.upgrade();
         self.chain.next += 1;
         if let Some(hook) = hook {
            // The hook decides for itself whether (and when) the rest of the chain runs.
            return hook.callback.call(ctx, phase, self).await;
         }
      }
      // The end of the chain: the body runs.
      self.chain.body.call(ctx, phase).await
   }
}
```
<!-- SPDX-SnippetEnd -->

### Dispatch

`ctx.run(phase, body)`:
1. Borrows the `Registry`'s `defs_by_type` and looks up `TypeId::of::<Def<P, G>>()`.
2. If there is a definition, calls `def.downcast_ref::<Def<P, G>>().unwrap()` to get the `&Def<P, G>`, and **freezes a
   copy of its list** (the `Vec` of `Weak`s, cloned into a boxed slice). With no definition, the list is empty. The
   map's borrow ends here, before any hook runs.
3. Boxes the body, and puts both into a fresh `Chain`, wrapped in a `Next`.
4. Calls `next.forward(ctx, phase)`, and returns what it returns.

`forward` walks the chain from its index, in one loop:

- it **skips** hooks whose `Weak` no longer upgrades, because their handles were dropped;
- it **hands over** to the first live hook, passing it the same `Next`, whose chain now points past it, and returns
  whatever that hook returns. The list is copied once per `run`, not once per hook;
- it **calls the body** when no hooks are left.

Nothing in this loop yields to the host. The only `.await`s are on hooks and the body, which suspend only if they
emit, submit, or run something that does.

The types involved, and who keeps what alive while a phase is on its way:

```mermaid
%%{init: {"class": {"nodeSpacing": 10, "rankSpacing": 20}}}%%
classDiagram
    direction TB

    %% Generics that nest, or contain `()` or `[]`, are written with HTML entities (`#lt;`, `#gt;`, `#40;`, `#41;`,
    %% `#91;`, `#93;`): Mermaid misreads nested `~T~` generics as Markdown strikethrough, and treats any member
    %% containing `()` as a method.
    %% Arrows: a filled diamond (`*--` or `--*`, on the owner's side) is ownership; a hollow one (`o--` or `--o`) is a
    %% `Weak` reference, which keeps nothing alive.
    %% Layout: the order of declarations and the direction of each arrow (e.g. `A <.. B` instead of `B ..> A`, which
    %% means the same thing) were tuned by measuring rendered variants for size and edge crossings. Reordering lines
    %% or flipping arrows here can change the layout noticeably.

    class Def["-Def#lt;P, G#gt;"] {
        -hooks: Vec#lt;Weak#lt;Hook#lt;P, G#gt;#gt;#gt;
        -freeze() Box#lt;#91;Weak#lt;Hook#lt;P, G#gt;#gt;#93;#gt;
    }

    class Chain["-Chain#lt;P, G#gt;"] {
        -hooks: Box#lt;#91;Weak#lt;Hook#lt;P, G#gt;#gt;#93;#gt;
        -next: usize
        -body: Box#lt;dyn Body#lt;P, G#gt;#gt;
    }

    class Next["Next#lt;P, G#gt;"] {
        -chain: Chain~P~
        +forward(&mut game::Ctx#lt;G#gt;, phase) P::Output
    }

    class Callback["-Callback#lt;P, G#gt;"] {
        <<trait, impl for every AsyncFn>>
        +call(&mut game::Ctx#lt;G#gt;, phase, Next#lt;P, G#gt;) LocalBoxFuture
    }

    class Hook["-Hook#lt;P, G#gt;"] {
        -priority: P::Priority
        -callback: Box#lt;dyn Callback#lt;P, G#gt;#gt;
    }

    class Body["-Body#lt;P, G#gt;"] {
        <<trait, impl for every AsyncFnOnce>>
        +call(Box~Self~, &mut game::Ctx#lt;G#gt;, phase) LocalBoxFuture
    }

    Next ..> Callback : calls, passing itself
    Body <.. Next : calls at the end
    Chain --* Next : owns and walks
    Next ..> Hook : upgrades
    Chain "1" o-- "*" Hook : frozen
    Body --* Chain : owns
    Def ..> Chain : run() freezes a copy into

    style Next fill:#6b5514,stroke:#e8c45a,stroke-width:2px,color:#ffffff
    style Def fill:#3a2e0b,stroke:#e8c45a,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
    style Hook fill:#3a2e0b,stroke:#e8c45a,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
    style Chain fill:#3a2e0b,stroke:#e8c45a,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
    style Callback fill:#3a2e0b,stroke:#e8c45a,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
    style Body fill:#3a2e0b,stroke:#e8c45a,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
```

**The copy is a snapshot.** Changes to a definition made while a phase is on its way down its chain affect that run as
follows:

- **A hook registered mid-run isn't in the copy,** so it only sees later runs. Registering never disturbs a run in
  progress.
- **A hook whose handle drops mid-run is skipped,** if the run hasn't reached it yet. Dropping the handle frees the
  hook, so its `Weak` in every copy fails to upgrade.
- **A hook that is already running finishes normally**, even if its own handle is dropped while it runs: `forward`
  holds an upgraded `Rc` for the length of the call, so the hook (and its callback) is freed when the call returns.

### Registration

`Registry::on_phase` and `game::Ctx::on_phase` box the user's `AsyncFn` as a `Box<dyn Callback<P, G>>`. Then each
borrows `defs_by_type` mutably, gets or creates `P`'s definition, downcasts it with `downcast_mut::<Def<P, G>>()`, and
inserts the new hook:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
impl<P: Phase, G: Game> Def<P, G> {
   fn insert(&mut self, priority: P::Priority, callback: Box<dyn Callback<P, G>>) -> Handle {
      // Forget hooks whose handles were dropped since the last registration. Nothing is dropped between here and the
      // end of `insert`, so every `upgrade` below succeeds.
      self.hooks.retain(|hook| hook.strong_count() > 0);

      // Before the first hook of equal or lower priority: the newest of equals runs first.
      let at = self.hooks.iter()
         .position(|hook| hook.upgrade().is_some_and(|hook| hook.priority <= priority))
         .unwrap_or(self.hooks.len());
      let hook = Rc::new(Hook { priority, callback });
      self.hooks.insert(at, Rc::downgrade(&hook));
      Handle(hook) // The only strong `Rc`, erased to `Rc<dyn Any>`.
   }
}

// `Handle` is the crate-wide `game::Handle`; see "Handles".
```
<!-- SPDX-SnippetEnd -->

Dropping the [handle](./events.md#handles) is all that unregistering takes. Its hook's `Weak` stays in the
definition until the next registration for the same phase type prunes it; until then, dispatch skips it. Nothing
borrows `defs_by_type` across an `.await` or a hook call, so registering from inside a hook can never find it
borrowed.
