<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# Implementation steps

The crate is organized to match the [groups in the type diagram](./types.md): every public type lives in one of
`posturn::host`, `posturn::game`, `posturn::event`, or `posturn::phase`; the crate root only
re-exports. `posturn::prelude` re-exports what a game or UI typically needs.

**Decided: modules come last.** Everything on this page is built and tested without modules. The old `posturn::module`
is deleted in step 3, together with `Setup`, since the `State` and both contexts it held are replaced. Modules come
back as a new optional `module` feature that isn't in `default`, only once every step here is done: see
[Modules](../../modules.md).

**Naming** follows Clippy's `module_name_repetitions`: a type doesn't repeat its module's name, and is written
module-qualified wherever it is used outside its module (`event::Resume`, not `EventResume`; `phase::Next`, not
`NextPhase`). The exceptions are each module's namesake, `event::Event`, `phase::Phase`,
`host::Host`, and `game::Game`, which are re-exported from the crate root and the prelude. The crate enables the
lint (the namesakes don't trigger it).

1. **Remove `genawaiter`.** Drop the dependency, the `pub use genawaiter`, `Play`, and `Context`. Bump the version to
   `0.4.0` and `rust-version` to `1.86`.
2. **`posturn::game`, part 1** (`game.rs`): `Handle`, `pub struct Handle(pub(crate) Rc<dyn Any>)`, `#[must_use]`, with
   no `Drop` impl; and **the two message traits:** `event::Event` (with its `Response`, and no
   `Priority`) and `phase::Phase` (with its `Output` and `Priority`), each in its own file. (Built first as separate
   `Event` and `Request` traits; stage 3 merges `Request` into `Event` and deletes `request.rs`.)
3. **`posturn::game`, part 2** (`game.rs` and `game/state.rs`): the `Game` trait (`type Outcome`, and `async fn
   play(ctx)`, with `#[expect(async_fn_in_trait)]`); the `SetUp: Game` trait (`set_up` with an empty default body) and
   the `TrySetUp: SetUp` trait (`type Error: Debug + 'static`, and `try_set_up` returning `Result<(), Self::Error>`),
   with the blanket `impl<G: TrySetUp> SetUp for G` that panics on failure, naming the game type and the error. Together
   they replace `Setup` (`host/setup.rs` goes away). `Host`'s `Outcome` parameter becomes `Host<G: Game>`; `Host::new`
   (for `G: SetUp`) takes the game value in place of a `Setup`, and `Host::try_new` (for `G: TrySetUp`) is added, both
   through a private `from_raw_parts`. `posturn::module` is deleted, and so are the old `host/tests.rs` and
   `module/tests.rs`, which tested it; step 11 writes the new tests. Then `State<G: Game>`, with the fields from
   [Inside the `State`](./host.md#inside-the-state), all plain, since the whole `State` goes behind one
   `RefCell`: the game value, in `game: Option<G>` (`None` only while `set_up` runs); one
   `defs_by_type: HashMap<TypeId, Box<dyn Any>>` holding every definition, each keyed by its own type
   (`TypeId::of::<event::Def<E, G>>()`, and so on); and the `pub(crate)` `Status<G>` enum
   (`NotStarted`, `InProgress`, `Waiting`, `Unhandled(event::Unhandled)`, `Over` with the game's
   `G::Outcome`, `Poisoned`), in `status: Status<G>`. `Host` and `game::Ctx` hold `Rc<RefCell<State<G>>>`. Plus
   `on_phase` (`&mut self`, returning a handle).
4. **`posturn::game`, part 3** (`game/ctx.rs`): `game::Ctx<G: Game>`, the `Rc<RefCell<State<G>>>` newtype that
   replaces the old `CtxMut`, with `emit`, `run`, `game_over` (taking a `G::Outcome`, returning `!`), and
   `on_phase`, all `&mut self`; `game()` and `game_mut()` (`&self`, mapping a borrow of the `State` to the game
   value); and a `pub(crate)` `host_ctx()` for callbacks. Not
   `Clone`; constructible only inside the crate.
5. **`posturn::host`, part 1** (`host/ctx.rs`): the read-only `host::Ctx<'a, G>` view, a `&'a RefCell<State<G>>`
   that replaces the old `Ctx`, with `Clone` and `Copy` written by hand (deriving them would require `G: Copy`), and
   `game() -> Ref<'a, G>`.
6. **No `module` feature yet.** `posturn::module` was deleted in step 3, so there is nothing to gate. Until modules are
   rebuilt, the crate has no `module` feature, and CI builds and tests it as it is.
7. **`posturn::phase`, part 2:**
   - the private `phase::Callback<P, G>` trait, implemented for every `AsyncFn(&mut game::Ctx<G>, P, Next<P, G>) ->
     P::Output`;
   - the private `phase::Body<P, G>` trait, implemented for every `AsyncFnOnce(&mut game::Ctx<G>, P) -> P::Output +
     'static`;
   - `phase::Hook<P, G>` (a priority, and the callback in place);
   - `phase::Def<P, G>` (a sorted `Vec` of `Weak`s to hooks, with `insert`, which prunes dead entries and returns a
     `Handle` owning the hook's only strong `Rc`, and `freeze`);
   - the private `phase::Chain<P, G>` (a frozen boxed slice of `Weak`s, the index of the next hook, and the body), owned
     by `phase::Next<P, G>`, whose `forward(self, &mut game::Ctx<G>, P) -> P::Output` skips hooks whose `Weak` no longer
     upgrades, hands over to the next live hook, and calls the body at the end;
   - `game::Ctx::run`, which freezes the definition's list (or an empty one), and calls `forward`.
8. **`posturn::event`, part 2:**
   - `Event: Any + Debug`, in place of `Event: 'static`;
   - the private `event::Callback<E, G>` alias, `dyn Fn(host::Ctx<'_, G>, &E, Resume<E>)`, `event::Handler<E, G>`
     (the callback in place), and `event::Def<E, G>` (one `Weak` handler, with an `insert` that panics while the
     current handler is alive);
   - `event::Resume<E>` (nothing but a `Weak<Cell<Option<E::Response>>>` to `emit`'s slot; neither `Clone` nor `Copy`; no
     `Drop` impl), whose `with` fills the slot, or returns `Err(ResumeError(response))` once the game future is gone, and
     whose `with_default`, where `E::Response: Default`, calls `with(Default::default())`, and whose `ignore` drops it,
     leaving the slot empty;
   - `event::ResumeError<E>(pub E::Response)`, whose `Debug` and `Display` name the event's type, and which implements
     `Error`, none of them needing anything from the response;
   - the private `event::Suspension<E>(E, Resume<E>)`, whose `Debug` prints only the event, and the private trait
     `AnySuspension: Any + Debug`, with no methods, implemented for every `Suspension<E>`;
   - `event::Unhandled(Box<dyn AnySuspension>)`, deriving `Debug`, with a `pub(crate)` `new`, `is`, `downcast`, which
     hands `self` back on a mismatch, and `on`, which starts an `event::Match<R>`: a chain of
     further `on`s, ended by `otherwise` or by dropping it;
   - `game::Ctx::emit`, returning `Option<E::Response>`, which either sets `Waiting`, releases the `State`, and
     calls the handler or, with no live handler, sets `Status::Unhandled`; it then returns `Pending` at
     every poll while the slot's weak count shows the `Resume` alive, then sets `InProgress` and takes what is in
     the slot.
9. **`posturn::host`, part 2** (`host.rs`): `Host<G: Game>` with:
   - `new(game: G)`, for `G: SetUp`: runs `set_up` on a fresh `State`, moves the game value into it and it into an
     `Rc`, creates the `game::Ctx`, and boxes `G::play(ctx)`;
   - `try_new(game: G)`, for `G: TrySetUp`: the same, but runs `try_set_up`, and returns its error if it fails;
   - `game()`, mapping a borrow of the `State` to the game value (there is no `game_mut()`);
   - `on_event` (`&mut self`): boxes the callback, inserts it into its definition (creating the definition if
     needed), and returns a handle;
   - `is_waiting()`, which reads the status without handing out a borrow of it;
   - `Step::{Unhandled(event::Unhandled), Waiting, GameOver}`, public and `'static`;
   - `try_step` (returning `Result<Step, StepError>`, with `StepError::{Poisoned, GameOver}`, whose `Display` is the
     panic message), and `step`, which unwraps it; `try_step` reads the `State`'s status, with the
     not-started/poisoned/over/foreign-`Pending` rules from [Driving the game](./driving.md), setting `Over` with the
     outcome if the game returns, and returning `Step::GameOver` in the step the game ends; after a `Pending`, it
     swaps a `Status::Unhandled` for `Waiting` and returns its event, and otherwise returns `Step::Waiting`;
   - `is_game_over()`; `borrow_outcome()`, which borrows from `Over` with `Ref::filter_map`; and `outcome()`, which
     copies it out, only when `G::Outcome: Copy`;
   - poisoning: a drop guard in `step` that sets the status to `Poisoned` during an unwind, and `is_poisoned()`.
10. **`posturn::prelude`:** re-exports the types a game or UI typically names.
11. **Tests:**
   - Notification-only game (rewrite `RoShamBo`) completes with no handlers at all, and again with every
     `event::Resume` answered at once with `with_default()`.
   - Typed round trip through `Host::on_event`: `with(response)` gives the game `Some(response)`, and `ignore()`
     gives it `None`.
   - Hook ordering: greatest priority first; newest first among equal priorities; `next.forward` reaches lower hooks,
     and finally the body.
   - Phases: a phase with no hooks runs its body; a hook modifies the phase before forwarding; a hook post-processes
     the output; a hook that doesn't forward skips the body (and any event in it); a hook runs its own
     phase again; running a phase never changes the status.
   - Event handlers: registering a second handler while the first is alive panics, naming the event type;
     registering after dropping the first handle works.
   - One `Vec<Handle>` holds handles from `on_event` and `on_phase`.
   - Dropping a handle unregisters its hook or handler and drops its closure at once; a hook whose handle is dropped
     while it runs finishes normally, and is freed when it returns; the definition prunes it at the next
     registration.
   - Dropping a handle whose closure owns other handles unregisters those too, without panicking.
   - Mid-run: a hook registered while its phase is running doesn't see that run; one whose handle is dropped before
     the run reaches it is skipped.
   - Registering and unregistering hooks from inside a hook (including for the same phase type) doesn't panic.
   - Handles stored in the game value are dropped with the `Host` without panicking.
   - Event and phase definitions are independent, even for the same type.
   - `step()` returns `Step::Waiting` while a resume handle is held, without running any game code, and the game continues
     at the first `step()` after it is gone.
   - Answering or ignoring inside the callback doesn't suspend.
   - An event with no handler comes back from `step()` as `Step::Unhandled`, which downcasts to the event and its
     `Resume` only for the right type; answering it gives the game `Some(response)`, and dropping it, `None`; while
     its `Resume` is kept, `step()` returns `Step::Waiting`. Only the first `on` whose type matches runs; the game gets
     `None` if none matches, with or without an `otherwise`, and if the closure drops the `Resume`. An `event::Resume` ignored or dropped by a handler
     resolves to `None` once the game is polled again, and doesn't poison the game.
   - Panics: foreign `Pending`, `step()` after the game is over.
   - `ctx.game_over(outcome).await` from the game function, from a phase body, and from a hook: `step()` returns
     `Step::GameOver` that same step, nothing after it runs, `is_game_over()` is `true`, `outcome()` returns the
     outcome, and the game value can still be read.
   - The game value: what `set_up` leaves in it is there for `play`; `ctx.game_mut()` changes are seen by
     `host.game()` and by `ctx.game()` in an event handler; it is still readable after the game ends; two
     overlapping borrows of it, one of them mutable, panic.
   - A game with an empty `impl SetUp` gets the default `set_up`, which registers nothing.
   - A `TrySetUp` game: `Host::try_new` returns the error when `try_set_up` fails, and a `Host` when it succeeds;
     `Host::new` panics on the same failure, with a message naming the game type and the error.
   - A game whose `play` returns: `step()` returns `Step::GameOver` in the step it returns, `is_game_over()`
     is `true`, `outcome()` returns the value, and the game value can still be read.
   - A game that both returns and calls `game_over` reports either outcome through `outcome()`.
   - `borrow_outcome()` works for an `Outcome` that isn't `Copy`, and a `compile_fail` doctest shows that `outcome()`
     doesn't exist for one.
   - A game that never ends (`type Outcome = Infallible;`): `is_game_over()` stays `false`, and `borrow_outcome()` stays
     `None`.
   - `step()` on a new `Host` moves the status from `NotStarted` to `InProgress` before polling.
   - `is_waiting()` is `false` before the first `step()` and after the game ends, and `true` from the `step()` that
     returned `Step::Waiting` or `Step::Unhandled` until the `step()` that continues the game.
     Answering or dropping the resume handle while a `Ref` from `game()` is alive is fine.
   - `try_step()` returns `Err(StepError::GameOver)` after the step that ended the game, and `Err(StepError::Poisoned)`
     once the game is poisoned (including after a foreign `Pending`), where `step()` panics with the
     error's `Display` message; a panic inside the game still propagates out of `try_step()`.
   - A panicking hook or handler poisons the `Host`: `is_poisoned()` becomes `true`, the next `step()`
     panics with the poisoned-game message, and the game value can still be read.
   - After the `Host` is dropped, `event::Resume::with` and `with_default` return a `ResumeError` holding the
     response, which `unwrap()` accepts even if the response isn't `Debug`, and dropping a leftover `event::Resume` or
     `Handle` doesn't panic; dropping the `Host` frees the game value even while a resume handle is held.
   - `compile_fail`: holding `ctx.game_mut()` across `ctx.on_phase(..)`, and `host.game()` across
     `host.on_event(..)`.
   - A handle dropped straight away triggers the `#[must_use]` warning (a compile-fail doc test under
     `deny(unused_must_use)`).
   - **Compile-fail tests** (doc tests marked `compile_fail`) for each violation of the [borrowing
     rule](./host.md#the-borrowing-rule) (holding `ctx.game_mut()` across an `.await`, `host.game()` across `step()`,
     and `ctx.game()` in an `if let` scrutinee around an `.await`), for cloning `game::Ctx`, for capturing `State`
     in the game, for calling `game_mut` on a `host::Ctx` or a `Host`, and for an `AsyncFnMut` hook.
12. **Port `examples/tui`** (`TicTacToe`) and `RoShamBo` to the new API, each implementing `Game`, and keeping the state
    the UI draws in the game value. Neither needs modules.
13. **Docs:** README, crate docs, and update the [Where we are](../where_we_are.md) example in this book.

## Acceptance criteria

- No dependencies; no `Send`/`Sync` bounds or impls in the public API; no `unsafe`.
- The [worked example](./example.md), reduced to something self-contained, compiles and runs as a doc test.
- All tests above pass, without modules, including the compile-fail tests; `examples/tui` plays a full
  game.
