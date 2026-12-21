// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cell::{Ref, RefCell, RefMut};
use std::rc::Rc;
use crate::event::Event;
use crate::game::{Game, State};
use crate::phase::Phase;

/// A mutable view of the [`State`].
/// This is provided to the [`Game`] when it is first started to allow access to game state.
///
/// # Usage
/// [`Ctx`] is designed to guard access to the shared game [`State`] such that holding a reference
/// across an `await` boundary results in a **compile error**, i.e. is refused by the borrow checker.
/// For example:
/// ```compile_fail
/// # use posturn::fixture::ro_sham_bo;
/// # use posturn::game::Ctx;
/// # async fn _example(mut ctx: Ctx<ro_sham_bo::Game>) {
/// let game = ctx.game();
/// ctx.emit(ro_sham_bo::event::Countdown(1)).await; // cannot borrow `ctx` as mutable because it is also borrowed as immutable
/// println!("{:?}", game.last_round());
/// # }
/// ```
///
/// To fix this, either drop the [`Game`] borrow before the `await` or copy state out of it so that
/// holding a reference is not necessary, e.g.
/// ```
/// # use posturn::fixture::ro_sham_bo;
/// # use posturn::game::Ctx;
/// # async fn _example(mut ctx: Ctx<ro_sham_bo::Game>) {
/// let last_round = ctx.game().last_round().copied();
/// ctx.emit(ro_sham_bo::event::Countdown(1)).await;
/// println!("{:?}", last_round);
/// # }
/// ```
///
/// ## There can be only one
/// Because the [`Ctx`] allows changing the inner game [`State`], cloning a `Ctx` is not allowed.
/// Hence, the following will result in a compile error:
///
/// ```compile_fail
/// # use posturn::fixture::ro_sham_bo;
/// # use posturn::game::Ctx;
/// # async fn _example(mut ctx: Ctx<ro_sham_bo::Game>) {
/// let clone = ctx.clone(); // no method named `clone` found for struct `posturn::game::Ctx<G>` in the current scope
/// # }
/// ```
///
/// Don't do this. Instead, pass references to the `Ctx` between functions that need it:
///
/// ```
/// # use posturn::fixture::ro_sham_bo;
/// # use posturn::game::Ctx;
/// async fn count_down(ctx: &mut Ctx<ro_sham_bo::Game>) {
///     let max_countdown = ctx.game().max_countdown();
///     for count in (1..=max_countdown).rev() {
///         // Count down before the reveal.
///         ctx.emit(ro_sham_bo::event::Countdown(count)).await;
///     }
/// }
/// # async fn reveal(_ctx: &mut Ctx<ro_sham_bo::Game>) { }
///
/// # async fn play(mut ctx: Ctx<ro_sham_bo::Game>) {
/// // In play():
/// count_down(&mut ctx).await; // Only accesses ctx mutably while it is needed
/// reveal(&mut ctx).await;
/// # }
/// ```
///
pub struct Ctx<G>(pub(crate) Rc<RefCell<State<G>>>)
where
    G : Game;

impl<G> Ctx<G>
where
    G : Game,
{
    /// Borrows the game immutably from the inner game [`State`].
    pub fn game(&self) -> Ref<'_, G> {
        Ref::map(self.0.borrow(), State::game)
    }

    /// Borrows the game mutably from the inner game [`State`].
    pub fn game_mut(&self) -> RefMut<'_, G> {
        RefMut::map(self.0.borrow_mut(), State::game_mut)
    }

    /// Emits `event` to the host application and waits for a response.
    /// Returns [`None`] if no handler is registered for `E` or the event is explicitly ignored.
    pub async fn emit<E>(&mut self, event: E) -> Option<E::Response>
    where
        E : Event,
    {
        let _ = event;
        todo!()
    }

    /// Runs a `phase`. This calls all hooks in priority order, allowing each one to forward to the
    /// next hook, if desired. The last hook in the chain is `body`, which is the default
    /// implementation of the [`Phase`]. If no hooks are registered for `phase`, simply runs `body`.
    pub async fn run<P>(&mut self, phase: P, body: impl AsyncFnOnce(&mut Ctx<G>) -> P::Output) -> P::Output
    where
        P : Phase,
    {
        // TODO: Determine the first hook in priority order and allow it to call down the chain.
        let _ = phase;
        body(self).await
    }
}