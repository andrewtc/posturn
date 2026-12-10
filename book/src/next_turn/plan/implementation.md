<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# Implementation steps

The crate is organized to match the [groups in the type diagram](./types.md): every public type lives in one of
`posturn::host`, `posturn::game`, `posturn::event`, `posturn::request`, or `posturn::phase`; the crate root only
re-exports. `posturn::prelude` re-exports what a game or UI typically needs.

**Decided: modules come last.** Everything on this page is built and tested without modules. The old `posturn::module`
is deleted in step 3, together with `Setup`, since the `Registry` and both contexts it held are replaced. Modules come
back as a new optional `module` feature that isn't in `default`, only once every step here is done: see
[Modules](../../modules.md).

**Naming** follows Clippy's `module_name_repetitions`: a type doesn't repeat its module's name, and is written
module-qualified wherever it is used outside its module (`event::Resume`, not `EventResume`; `phase::Next`, not
`NextPhase`). The exceptions are each module's namesake, `event::Event`, `request::Request`, `phase::Phase`,
`host::Host`, and `game::Game`, which are re-exported from the crate root and the prelude. The crate enables the
lint (the namesakes don't trigger it).

1. **Remove `genawaiter`.** Drop the dependency, the `pub use genawaiter`, `Play`, and `Context`. Bump the version to
   `0.4.0` and `rust-version` to `1.85`.
2. **`posturn::game`, part 1** (`game.rs`): `Handle`, `pub struct Handle(pub(crate) Rc<dyn Any>)`, `#[must_use]`, with
   no `Drop` impl; and **the three message traits:** `event::Event` (with its `Priority`),
   `request::Request` (with its `Response`, and no `Priority`), and `phase::Phase` (with its `Output` and `Priority`),
   each in its own file.
3. **`posturn::game`, part 2** (`game.rs` and `game/registry.rs`): the `Game` trait (`type Outcome`, and `async fn
   play(ctx)`, with `#[expect(async_fn_in_trait)]`); the `SetUp: Game` trait (`set_up` with an empty default body) and
   the `TrySetUp: SetUp` trait (`type Error: Debug + 'static`, and `try_set_up` returning `Result<(), Self::Error>`),
   with the blanket `impl<G: TrySetUp> SetUp for G` that panics on failure, naming the game type and the error. Together
   they replace `Setup` (`host/setup.rs` goes away). `Host`'s `Outcome` parameter becomes `Host<G: Game>`; `Host::new`
   (for `G: SetUp`) takes the game value in place of a `Setup`, and `Host::try_new` (for `G: TrySetUp`) is added, both
   through a private `from_raw_parts`. `posturn::module` is deleted, and so are the old `host/tests.rs` and
   `module/tests.rs`, which tested it; step 11 writes the new tests. Then `Registry<G: Game>`, with the fields from
   [Inside the `Registry`](./host.md#inside-the-registry): the game value, in `game: Option<RefCell<G>>` (`None` only
   while `set_up` runs); one `defs_by_type: RefCell<HashMap<TypeId, Box<dyn Any>>>` holding every definition, each keyed
   by its own type (`TypeId::of::<event::Def<E, G>>()`, and so on); and the public, `#[non_exhaustive]` `Status<G>` enum
   (`NotStarted`, `InProgress`, `Paused { event_name, resume_count }`, `Waiting { request_name }`, `Over` with the
   game's `G::Outcome`, `Poisoned`), in `status: Rc<RefCell<Status<G>>>`. Plus `on_phase` (`&self`, returning a handle).
4. **`posturn::game`, part 3** (`game/ctx.rs`): `game::Ctx<G: Game>`, the `Rc<Registry<G>>` newtype that replaces
   the old `CtxMut`, with `emit`, `submit`, `run`, `game_over` (taking a `G::Outcome`, returning `!`), `on_phase`,
   `game()` and `game_mut()` (borrowing the `Registry`'s game cell), and a `pub(crate)` `host_ctx()` for callbacks. Not
   `Clone`; constructible only inside the crate.
5. **`posturn::host`, part 1** (`host/ctx.rs`): the read-only `host::Ctx<'a, G>` view, a `&'a Registry<G>` that
   replaces the old `Ctx`, with `Clone` and `Copy` written by hand (deriving them would require `G: Copy`), and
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
8. **`posturn::event` and `posturn::request`, part 2:** for events,
   - the private `event::Callback<E, G>` alias, `dyn Fn(host::Ctx<'_, G>, &E, Resume<E, G>)`;
   - `event::Listener<E, G>` (a priority, and the callback in place) and `event::Def<E, G>` (sorted, with
     `insert` and `freeze`), like their `phase` counterparts;
   - `event::Resume<E, G>` (a `Weak` to the status; counts the status's `resume_count` up when created, and down when
     dropped, setting `InProgress` at zero);
   - `game::Ctx::emit`, which sets `Paused`, calls every live listener with its own `Resume` (holding one of
     its own meanwhile), and waits only if some are still alive.

   For requests,
   - the private `request::Callback<R, G>` alias, `request::Handler<R, G>`, and `request::Def<R, G>` (one
     `Weak` handler, with an `insert` that panics while the current handler is alive);
   - `request::Resume<R, G>` (a `Weak` to the status and a shared `Rc<Cell<Option<R::Response>>>` slot; `with` fills
     the slot and sets `InProgress`, and dropping it unused sets `Poisoned`);
   - `game::Ctx::submit`, which panics if there is no live handler, and otherwise sets `Waiting`, calls the
     handler, and waits for the slot to be filled.
9. **`posturn::host`, part 2** (`host.rs`): `Host<G: Game>` with:
   - `new(game: G)`, for `G: SetUp`: runs `set_up` on a fresh `Registry`, moves the game value into it and it into an
     `Rc`, creates the `game::Ctx`, and boxes `G::play(ctx)`;
   - `try_new(game: G)`, for `G: TrySetUp`: the same, but runs `try_set_up`, and returns its error if it fails;
   - `game()`, borrowing the `Registry`'s game cell (there is no `game_mut()`);
   - `on_event` and `on_request` (`&self`): box callbacks, insert them into their definitions (creating the
     definition if needed), and return handles;
   - `status()`, borrowing the `Registry`'s status read-only, as a `Ref<'_, game::Status<G>>`;
   - `try_step` (returning `Result<Poll<()>, StepError>`, with `StepError::{Poisoned, GameOver}`, whose `Display`
     is the panic message), and `step`, which unwraps it; `try_step` reads the `Registry`'s status, with the
     not-started/waiting/poisoned/
     foreign-`Pending` rules from [Driving the game](./driving.md), setting `Over` with the outcome if
     the game returns, and returning `Poll::Ready(())` in the step the game ends;
   - `is_game_over()`; `borrow_outcome()`, which borrows from `Over` with `Ref::filter_map`; and `outcome()`, which
     copies it out, only when `G::Outcome: Copy`;
   - poisoning: a drop guard in `step` that sets the status to `Poisoned` during an unwind, and `is_poisoned()`.
10. **`posturn::prelude`:** re-exports the types a game or UI typically names.
11. **Tests:**
   - Notification-only game (rewrite `RoShamBo`) completes with `event::Resume`s dropped immediately.
   - Typed request round trip through `Host::on_request`.
   - Hook ordering: greatest priority first; newest first among equal priorities; `next.forward` reaches lower hooks,
     and finally the body.
   - Phases: a phase with no hooks runs its body; a hook modifies the phase before forwarding; a hook post-processes
     the output; a hook that doesn't forward skips the body (and any event or request in it); a hook runs its own
     phase again; running a phase never changes the status.
   - Event listeners: all are called within one `step()`, in priority order (newest first among equals); the game
     waits until every `event::Resume` has dropped, in any order; a listener whose handle another listener dropped is
     skipped.
   - Request handlers: registering a second handler while the first is alive panics, naming the request type;
     registering after dropping the first handle works.
   - One `Vec<Handle>` holds handles from `on_event`, `on_request`, and `on_phase`.
   - Dropping a handle unregisters its hook or listener and drops its closure at once; a hook whose handle is dropped
     while it runs finishes normally, and is freed when it returns; the definition prunes it at the next
     registration.
   - Dropping a handle whose closure owns other handles unregisters those too, without panicking.
   - Mid-run: a hook registered while its phase is running doesn't see that run; one whose handle is dropped before
     the run reaches it is skipped.
   - Registering and unregistering hooks from inside a hook (including for the same phase type) doesn't panic.
   - Handles stored in the game value are dropped with the `Host` without panicking.
   - Event, request, and phase definitions are independent, even for the same type.
   - `step()` is a no-op while a resume handle is held.
   - Synchronous resume inside the callback doesn't suspend.
   - An event with no listeners completes without suspending.
   - Panics: request with no handler, abandoned `request::Resume` (and `is_poisoned()` is `true` straight after it is
     dropped), foreign `Pending`, `step()` after the game is over.
   - `ctx.game_over(outcome).await` from the game function, from a phase body, and from a hook: `step()` returns
     `Poll::Ready(())` that same step, nothing after it runs, `is_game_over()` is `true`, `outcome()` returns the
     outcome, and the game value can still be read.
   - The game value: what `set_up` leaves in it is there for `play`; `ctx.game_mut()` changes are seen by
     `host.game()` and by `ctx.game()` in a listener or handler; it is still readable after the game ends; two
     overlapping borrows of it, one of them mutable, panic.
   - A game with an empty `impl SetUp` gets the default `set_up`, which registers nothing.
   - A `TrySetUp` game: `Host::try_new` returns the error when `try_set_up` fails, and a `Host` when it succeeds;
     `Host::new` panics on the same failure, with a message naming the game type and the error.
   - A game whose `play` returns: `step()` returns `Poll::Ready(())` in the step it returns, `is_game_over()`
     is `true`, `outcome()` returns the value, and the game value can still be read.
   - A game that both returns and calls `game_over` reports either outcome through `outcome()`.
   - `borrow_outcome()` works for an `Outcome` that isn't `Copy`, and a `compile_fail` doctest shows that `outcome()`
     doesn't exist for one.
   - A game that never ends (`type Outcome = Infallible;`): `is_game_over()` stays `false`, and `borrow_outcome()` stays
     `None`.
   - `step()` on a new `Host` moves the status from `NotStarted` to `InProgress` before polling.
   - `host.status()` reports `NotStarted` before the first `step()`, `Paused` with the event's name and the number of
     `event::Resume`s still held (counting down as they drop), `Waiting` with the request's name, and `Over` with the
     outcome; dropping a resume handle while a `Ref` from `status()` is alive panics.
   - `try_step()` returns `Err(StepError::GameOver)` after the step that ended the game, and `Err(StepError::Poisoned)`
     once the game is poisoned (including straight after an abandoned request), where `step()` panics with the
     error's `Display` message; a panic inside the game still propagates out of `try_step()`.
   - An event whose first listener drops its `Resume` inside the callback still waits for a second listener that
     keeps its own.
   - A panicking hook, listener, or handler poisons the `Host`: `is_poisoned()` becomes `true`, the next `step()`
     panics with the poisoned-game message, and the game value can still be read.
   - After the `Host` is dropped, `request::Resume::with` returns `Err(value)`, and dropping a leftover
     `event::Resume`, `request::Resume`, or `Handle` doesn't panic.
   - A handle dropped straight away triggers the `#[must_use]` warning (a compile-fail doc test under
     `deny(unused_must_use)`).
   - **Compile-fail tests** (doc tests marked `compile_fail`) for each violation of the [borrowing
     rule](./host.md#the-borrowing-rule) (holding `ctx.game_mut()` across an `.await`, `host.game()` across `step()`,
     and `ctx.game()` in an `if let` scrutinee around an `.await`), for cloning `game::Ctx`, for capturing `Registry`
     in the game, for calling `game_mut` on a `host::Ctx` or a `Host`, and for an `AsyncFnMut` hook.
12. **Port `examples/tui`** (`TicTacToe`) and `RoShamBo` to the new API, each implementing `Game`, and keeping the state
    the UI draws in the game value. Neither needs modules.
13. **Docs:** README, crate docs, and update the [Where we are](../where_we_are.md) example in this book.

## Acceptance criteria

- No dependencies; no `Send`/`Sync` bounds or impls in the public API; no `unsafe`.
- The [worked example](./example.md), reduced to something self-contained, compiles and runs as a doc test.
- All tests above pass, without modules, including the compile-fail tests; `examples/tui` plays a full
  game.
