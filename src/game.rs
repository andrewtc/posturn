// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::any::{type_name, Any};
use std::fmt::Debug;
use std::rc::Rc;

mod ctx;
pub use ctx::Ctx;

mod state;
pub use state::State;

mod status;
pub use status::Status;

#[must_use = "Handle must be used. HINT: Dropping the Handle here would unregister the hook immediately"]
#[expect(dead_code, reason = "handle only keeps hook alive and is never read")]
pub struct Handle(pub(crate) Rc<dyn Any>);

/// Provides a common interface for all games that can be wrapped with a [`Host`].
#[expect(async_fn_in_trait, reason = "async fn play is the correct form")]
pub trait Game : Sized + 'static {
    /// The type of result returned by the [`Game`].
    /// For games that never end, this can be [`std::convert::Infallible`] (or `!` in Rust ^1.100.0).
    type Outcome : 'static;

    /// The [`Game`]'s (`async`) main function.
    /// The host application polls this to completion using a [`Host`].
    async fn play(ctx : Ctx<Self>) -> Self::Outcome;
}

/// Trait providing a way to modify the [`State`] prior to starting the game.
#[diagnostic::on_unimplemented(message="No SetUp or TrySetUp implementation provided for {Self}", note="Every Game must implement either SetUp or TrySetUp")]
pub trait SetUp : Game {
    /// Allows modifying [`State`] after the [`Host`] is created but before the [`Game`] is started.
    /// This allows the game itself to register [`Phase`] hooks.
    ///
    /// # Usage
    /// This function grants **temporary** access to the game [`State`]. Holding onto the shared
    /// `State` in any way will cause a compile error, e.g.
    /// ```compile_fail
    /// # use posturn::game::{Ctx, SetUp, State};
    /// # struct Game {
    /// #     state: Option<&'static mut State<Self>>,
    /// # }
    /// # impl posturn::Game for Game {
    /// #     type Outcome = ();
    /// #     async fn play(ctx: Ctx<Self>) -> Self::Outcome { }
    /// # }
    /// # impl SetUp for Game {
    /// fn set_up(&mut self, state: &mut State<Self>) {
    ///     self.state = Some(state); // ERROR: lifetime may not live long enough
    /// }
    /// # }
    /// ```
    ///
    /// If you're attempting to store `State` because you want to add `Phase` hooks after the game
    /// has started, use the `ctx` passed to `play` function instead.
    ///
    fn set_up(&mut self, _state: &mut State<Self>) { }
}

/// Trait which wraps [`SetUp`] and provides a fallible [`try_set_up`](Self::try_set_up) function.
/// Enables calling [`Host::try_new`], which returns a [`Host`] or an error if one couldn't be created.
pub trait TrySetUp : SetUp {
    type Error : Debug + 'static;

    /// Same as [`SetUp::set_up`], but can fail.
    fn try_set_up(&mut self, state: &mut State<Self>) -> Result<(), Self::Error>;
}

impl<G> SetUp for G
where
    G : TrySetUp,
{
    fn set_up(&mut self, state: &mut State<Self>) {
        self.try_set_up(state)
            .unwrap_or_else(|e|
                panic!("Failed to set up '{}' game: {e:?}", type_name::<G>()))
    }
}
