<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# Modules

> 🚧 **Deferred.** Modules are an optional part of `v0.4`, implemented only after the rest of the library
> ([the plan](./next_turn/plan.md)) works with `Game` alone. The rest of the plan doesn't use modules, and its diagrams
> leave them out.

A **module** is a piece of game state, published so that the host application can inspect it, such as an
`OverworldModule` holding the level and party position, or a `BattleModule` holding the current battle.

Without modules, a game shares its state through the [game value](./next_turn/plan/games.md#borrowing-the-game)
itself: the game borrows it mutably through its `game::Ctx`, and the host application immutably through the `Host`
and the `host::Ctx` its callbacks receive. That is all a game like `TicTacToe` needs. Modules are for games composed of
parts that should stay apart:

- **Each module has its own `RefCell`**, so independent modules can be borrowed at the same time. The game value is one
  `RefCell`: two overlapping borrows of it, one of them mutable, panic.
- **A module doesn't need to know the game.** A minigame or a mod written for any `G: Game` can't name the game's
  fields, but it can insert and borrow modules of its own.
- **Optional state is optional.** `try_borrow` lets code work with a module that only some games, or some mods,
  insert.

## The `module` feature

**Decided:** modules are behind an optional Cargo feature, `module`, which is not enabled by default. The whole of
`posturn::module` is gated on it (`#[cfg(feature = "module")] pub mod module;`), and so is everything else that only
exists for modules:

| Item | Where | Gated how |
| --- | --- | --- |
| `Module`, `module::Borrow`, `module::BorrowMut`, the sealing trait | `posturn::module` | the whole module |
| `module::Map` | `posturn::module` | the whole module |
| `impl module::Borrow` for `Registry`, `game::Ctx`, `host::Ctx`, and `Host`; `impl module::BorrowMut` for `Registry` and `game::Ctx` | `posturn::module` | the whole module |
| `Registry::insert` | `posturn::game` | `#[cfg(feature = "module")]` on the method |
| `Registry`'s `modules: module::Map` field | `posturn::game` | `#[cfg(feature = "module")]` on the field |
| The prelude's `Module`, `Borrow as _`, and `BorrowMut as _` | `posturn::prelude` | `#[cfg(feature = "module")]` on the `use` |

Keeping the trait impls inside `posturn::module` means the other modules never mention it: only the `Registry`'s field
and its `insert` method need a `cfg` of their own. Events, requests, phases, and the game value work the same with or
without the feature.

## The `Module` trait

This builds on the work-in-progress `module` patch:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
/// A piece of composable game state, published so that the host application can inspect it.
pub trait Module: Any + 'static {
   /// The name of the module, used in diagnostics (e.g. "module `..` is already borrowed"). Defaults to the type's
   /// name; override it for something shorter or friendlier.
   fn name(&self) -> &str { std::any::type_name::<Self>() }
}

/// Most modules need nothing more than this:
impl Module for OverworldModule {}
```
<!-- SPDX-SnippetEnd -->

- **One instance per type.** Modules are keyed by `TypeId`.
- **Each module has its own `RefCell`**, so independent modules can be borrowed at the same time.
- **Registered only during [setup](./next_turn/plan/games.md)**, through `Registry::insert`. The set of modules is
  fixed before the game starts, so a module that only matters part of the time (say, a `BattleModule`) is inserted up
  front in an empty state, e.g. with `current_battle: None`.
- **A missing module panics** with a message naming the type (as in the patch), unless it is looked up with
  `try_borrow` / `try_borrow_mut`, which return `None` instead. **Decided.**

## Inserting modules

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
impl<G: Game> Registry<G> {
   /// Registers a module. Panics if a module of the same type was already inserted.
   #[cfg(feature = "module")]
   pub fn insert<M: Module>(&mut self, module: M);
}

// In `set_up`:
registry.insert(OverworldModule::new(level, party));
registry.insert(BattleModule::default()); // No battle in progress yet, but the module exists from the start.
```
<!-- SPDX-SnippetEnd -->

**Modules can only be inserted during setup, and the compiler enforces it,** twice over:

- `set_up` only _borrows_ the `Registry`, and the game is `'static`, so it can't keep the borrow in one of its fields
  for `play` to use. Trying to (for example, to insert a module later in the game) fails to compile with "lifetime
  may not live long enough".
- After setup, `Host::new` moves the `Registry` into an `Rc`, which never hands out `&mut`. **That move freezes the
  modules:** no staging map is needed, and neither `Host` nor `game::Ctx` has an `insert` method.

Because the module map never changes after setup, borrowing a module returns a `Ref` straight out of a fixed
`HashMap`. **No `unsafe` is needed.**

## Looking up modules

**Decided:** every type that can see modules offers the **same interface**, through two traits:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In `posturn::module`:

/// Read access to modules. Implemented by `Registry`, `game::Ctx`, `host::Ctx`, and `Host`.
pub trait Borrow: sealed::Sealed {
   /// Panics if no module of type `M` was registered.
   fn borrow<M: Module>(&self) -> Ref<'_, M>;
   /// Returns `None` if no module of type `M` was registered.
   fn try_borrow<M: Module>(&self) -> Option<Ref<'_, M>>;
   fn module<M: Module + Copy>(&self) -> M { *self.borrow::<M>() }
   fn clone_module<M: Module + Clone>(&self) -> M { self.borrow::<M>().clone() }
}

/// Write access to modules. Implemented by `Registry` and `game::Ctx` only.
pub trait BorrowMut: Borrow {
   fn borrow_mut<M: Module>(&self) -> RefMut<'_, M>;
   fn try_borrow_mut<M: Module>(&self) -> Option<RefMut<'_, M>>;
}
```
<!-- SPDX-SnippetEnd -->

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
let overworld = ctx.borrow::<OverworldModule>();      // Ref<'_, OverworldModule>
let mut battle = ctx.borrow_mut::<BattleModule>();    // RefMut<'_, BattleModule> (game::Ctx / Registry only)
let time = ctx.module::<GameClock>();                 // M: Copy
let party = ctx.clone_module::<Party>();              // M: Clone
let mods = ctx.try_borrow::<ModSettings>();           // Option<Ref<'_, ModSettings>>: may not be registered

let overworld = host.borrow::<OverworldModule>();     // from the UI, between steps (read-only)
```
<!-- SPDX-SnippetEnd -->

- **`try_` means "may be missing", not "may be borrowed".** Unlike `RefCell::try_borrow`, the `try_` variants only
  handle a module that was never registered, which is useful for optional modules (e.g. one that only some games,
  or some mods, insert). A conflicting borrow of the same module still panics, like `borrow` does.
- **No runtime cost.** The traits are only used with concrete types (or as `impl module::Borrow` bounds), so their
  generic methods are resolved and monomorphized at compile time, exactly like inherent methods. Generic methods do
  make the traits unusable as `dyn module::Borrow`, which nothing needs.
- **Sealed.** Both traits have a private supertrait whose one method returns the `&module::Map`, and all the provided
  methods are written in terms of it. Users can't implement the traits themselves; otherwise they could wrap a
  read-only `host::Ctx`, hand back its modules, and gain write access through `module::BorrowMut`.
- **Functions that only read** can take `&impl module::Borrow`, which accepts any of the four (including `&host`), or a
  `host::Ctx<'_, G>`.
- **The traits must be in scope to call their methods,** which `use posturn::prelude::*;` takes care of. Their names,
  `module::Borrow` and `module::BorrowMut`, match `std::borrow::Borrow` and `std::borrow::BorrowMut`, so the prelude
  imports them anonymously (`pub use crate::module::{Borrow as _, BorrowMut as _};`): their methods become available
  without either name being brought into scope. Code that names a trait, e.g. in a bound, writes it module-qualified:
  `&impl module::Borrow`.

```mermaid
%%{init: {"class": {"nodeSpacing": 25, "rankSpacing": 20}}}%%
classDiagram
    direction TB

    %% Layout: the order of declarations and the direction of each arrow (e.g. `A <.. B` instead of `B ..> A`, which
    %% means the same thing) were tuned by measuring rendered variants for size and edge crossings. Reordering lines
    %% or flipping arrows here can change the layout noticeably.

    class Module {
        <<trait>>
        +name() str = type_name
    }

    class Borrow {
        <<sealed trait>>
        +borrow~M~() Ref~M~
        +try_borrow~M~() Option~Ref~M~~
        +module~M: Copy~() M
        +clone_module~M: Clone~() M
    }

    class BorrowMut {
        <<sealed trait>>
        +borrow_mut~M~() RefMut~M~
        +try_borrow_mut~M~() Option~RefMut~M~~
    }

    Borrow ..> Module : looks up
    Borrow <|-- BorrowMut : extends

    style Module fill:#2e5e30,stroke:#7fd082,stroke-width:2px,color:#ffffff
    style Borrow fill:#2e5e30,stroke:#7fd082,stroke-width:2px,color:#ffffff
    style BorrowMut fill:#2e5e30,stroke:#7fd082,stroke-width:2px,color:#ffffff
```

- **`Module`** (trait, extends `Any`). One instance per type, stored in the `Registry` as a `RefCell<dyn Module>` keyed
  by its own type, and downcast after lookup. Its only method, `name()`, is for diagnostics and defaults to the type
  name, so `impl Module for MyModule {}` is usually enough. A module is also a natural place for the game to keep the
  handles of hooks that should last the whole game (see [Handles in modules](#handles-in-modules)).
- **`module::Borrow`** (sealed trait). Read access: `borrow`, `try_borrow`, `module`, `clone_module`. Implemented by
  `Registry`, `game::Ctx`, `host::Ctx`, and `Host`, so all of them look up modules the same way.
- **`module::BorrowMut`** (sealed trait, extends `module::Borrow`). Write access: `borrow_mut`, `try_borrow_mut`.
  Implemented by `Registry` and `game::Ctx` only.

### The UI only reads

**Decided:** the UI's access to modules is **read-only**, like its access to the game value. `Host` and `host::Ctx`
implement `module::Borrow` but not `module::BorrowMut`, and `Host` never exposes its `&Registry`. All changes to game
state happen inside the game (its `play` and its hooks), so modules always reflect the rules of the game. State that
belongs purely to the UI (cursor position, selected menu item, camera) lives in the UI, not in a module.

### The borrowing rule

**Decided:** the [borrowing rule](./next_turn/plan/host.md#the-borrowing-rule) covers module borrows exactly as it
covers borrows of the game value: module borrows take `&self`, on every type, and everything that suspends the game
(or steps it) takes `&mut self`. Each of these violations is rejected:

| Violation | Result |
| --- | --- |
| Game holds `ctx.borrow_mut::<M>()` across `ctx.emit(..).await` (or `ctx.submit(..)`) | `E0502`: cannot borrow `ctx` as mutable because it is also borrowed as immutable |
| Hook holds `ctx.borrow::<M>()` across `next.forward(ctx, phase).await` | `E0502` on `*ctx` |
| UI holds `host.borrow::<M>()` across `host.step()` | `E0502` on `host` |

The same goes for a `&game::Ctx` passed to a helper as `&impl module::Borrow`, if it is still alive at a suspension.

What remains a runtime check: conflicting borrows of the **same** module within one synchronous stretch (e.g.
`borrow_mut::<A>()` twice with no `await` in between) still panic, like any `RefCell`. A module that itself holds an
`Rc<RefCell<..>>` can of course smuggle state around; that is out of scope.

## Handles in modules

Modules live exactly as long as the game, so they are a natural home for [handles](./next_turn/plan/events.md#handles):

- **Hooks that last the whole game** can keep their handles in a module, for example a `RulesModule`.
- **Hooks that last until something in the game changes** can keep their handles in a module too, on the object that
  represents that something, so the game can drop them when it changes:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
/// The party's status effects. Each effect owns the handles of the hooks that implement it.
pub struct StatusModule { pub poison: Option<Poison> }
impl Module for StatusModule {}

pub struct Poison { _on_move: Handle }

// While the party is poisoned, every step costs health.
let on_move = ctx.on_phase(Priority::Rules, async |ctx: &mut game::Ctx<Rpg>, phase: MovePhase, next| {
   ctx.borrow_mut::<OverworldModule>().damage_party(1);
   next.forward(ctx, phase).await
});
ctx.borrow_mut::<StatusModule>().poison = Some(Poison { _on_move: on_move });

// Later, curing the poison drops the `Poison`, and with it the handle, which unregisters the hook.
ctx.borrow_mut::<StatusModule>().poison = None;
```
<!-- SPDX-SnippetEnd -->

Handles stored in a module are dropped with the `Host`, while the `Registry` itself is being dropped. That is always
safe: dropping a handle never borrows the `Registry`.

## Storing modules

With the feature enabled, the `Registry` has one more field:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In `posturn::game`:
pub struct Registry<G: Game> {
   /// One module per type, keyed by the module's own type: `TypeId::of::<M>()`. Fixed after setup, so `borrow` can
   /// hand out a `Ref<'_, M>` straight from the map.
   #[cfg(feature = "module")]
   modules: module::Map,
   // ...and the fields described under "Inside the `Registry`".
}

// In `posturn::module`:

/// The modules map on its own, without the game type: what `module::Borrow` reads from.
pub(crate) struct Map(HashMap<TypeId, Box<RefCell<dyn Module>>>);
```
<!-- SPDX-SnippetEnd -->

`Module: Any`, so a module can be stored as `dyn Module` and still be downcast:

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// Registry::insert (setup only):
let previous = self.modules.insert(TypeId::of::<M>(), Box::new(RefCell::new(module))); // coerces to dyn Module
// A duplicate panics, naming the module with `name()`, a trait call that needs no downcast.

// Behind `module::Borrow`:
let cell = self.modules.get(&TypeId::of::<M>()).expect("module not registered");
Ref::map(cell.borrow(), |m| (m as &dyn Any).downcast_ref::<M>().unwrap())
```
<!-- SPDX-SnippetEnd -->

- **Trait upcasting.** `m as &dyn Any` upcasts `&dyn Module` to `&dyn Any`, stable since Rust 1.86, one release past
  the core's MSRV (see [To revisit](#to-revisit)). The downcast always succeeds because the map is keyed by
  `TypeId::of::<M>()`. `borrow_mut` is the same with `RefMut::map`.
- **Keyed by the module's own type** (`M`), unlike a definition, which is keyed by the event, request, or phase type
  it is for.
- **No outer `RefCell`.** The map never changes after setup, and each module keeps a `RefCell` of its own, so that
  independent modules can be borrowed at the same time. (Wrapping the whole map in one `RefCell` instead would mean
  holding it for as long as any module is borrowed; per-module `Ref`s would then need `unsafe`.)
- **Why a `HashMap`, not a `HashSet` of trait objects?** A set would have to hash and compare entries by their
  `TypeId`, which means borrowing each module's `RefCell` to ask for it (and panicking if an unrelated module is
  mutably borrowed), and looking an entry up by `TypeId` would need a local wrapper type implementing
  `Borrow<TypeId>`. Keeping the `TypeId` as the map's key avoids both, with the same guarantees.

## Implementation steps

These come after every step of the [core implementation](./next_turn/plan/implementation.md), once `examples/tui`
plays a full game without modules. The core already adds the feature (`module = []` in `Cargo.toml`'s `[features]`,
not in `default`), and gates `pub mod module;` on it.

1. **`posturn::module`** (`module.rs`): the `Module` trait (building on the `module` patch); the private `Map`; the
   sealed `module::Borrow` / `module::BorrowMut` traits, with the sealing trait's one method returning `&Map`; and
   their impls for `Registry`, `game::Ctx`, `host::Ctx`, and `Host` (read) and `Registry` and `game::Ctx` (write),
   downcasting via trait upcasting.
2. **`posturn::game`:** the gated `modules` field of `Registry`, and the gated `Registry::insert` (panics on a
   duplicate type, naming it with `Module::name`).
3. **`posturn::prelude`:** re-export `Module`, and import `module::Borrow` and `module::BorrowMut` anonymously (`as
   _`), all gated.
4. **CI:** build and test both with and without `--features module`.
5. **Tests** (all gated):
   - Panic on inserting the same module type twice during setup; panic on borrowing a module that was never
     inserted, naming its type.
   - `try_borrow` / `try_borrow_mut` return `None` for a module that was never registered.
   - Two different modules can be borrowed mutably at the same time.
   - A module inserted during setup is seen by `game::Ctx`, `host::Ctx`, and `Host`; changes from the game are seen by
     the UI between steps; modules can still be read after the game ends or is poisoned.
   - Handles stored in a module are dropped with the `Host` without panicking.
   - **Compile-fail tests** (doc tests marked `compile_fail`) for each violation of the borrowing rule above, for
     calling `borrow_mut` on a `host::Ctx` or a `Host`, for implementing `module::BorrowMut` outside the crate, and
     for calling `insert` from `play` or a hook.

## To revisit

Questions to settle before modules are implemented:

- **The game value as a module.** The core stores the game value in a field of its own, reached with `game()` and
  `game_mut()`. Should `borrow::<G>()` find it too, with the feature on, through a blanket `impl<G: Game> Module for G`?
- **Mods with state.** A mod that [installs itself](./next_turn/plan/example.md#a-mod-that-overrides-behavior) into a
  game can't add fields to the game value, but with the feature it can insert a module of its own.
- **Generic minigames.** A minigame written for any `G: Game` could keep its state in a module of its own, rather than
  needing a field in every game that uses it.
- **The MSRV.** The trait upcasting above needs Rust 1.86, and the core only needs 1.85. Either the crate's
  `rust-version` goes up to 1.86 when the feature lands, or the map stores modules as `Box<dyn Any>`, as the core
  stores definitions, and `insert` records each module's `name()` beside it for diagnostics.
