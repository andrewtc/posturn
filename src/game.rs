// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::any::{type_name, Any};
use std::fmt::Debug;
use std::rc::Rc;

mod ctx;
pub use ctx::Ctx;

mod registry;
pub use registry::Registry;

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

/// Trait providing a way to modify the [`Registry`] prior to starting the game.
pub trait SetUp : Game {
    /// Called automatically during [`Host::new`] to hand the [`Game`] a registry, allowing it to
    /// register [`Phase`] hooks.
    fn set_up(&mut self, _registry: &mut Registry<Self>) { }
}

/// Trait which wraps [`SetUp`] and provides a fallible [`try_set_up`](Self::try_set_up) function.
/// Enables calling [`Host::try_new`], which returns a [`Host`] or an error if one couldn't be created.
pub trait TrySetUp : SetUp {
    type Error : Debug + 'static;

    /// Same as [`SetUp::set_up`], but can fail.
    fn try_set_up(&mut self, registry: &mut Registry<Self>) -> Result<(), Self::Error>;
}

impl<G> SetUp for G
where
    G : TrySetUp,
{
    fn set_up(&mut self, registry: &mut Registry<Self>) {
        self.try_set_up(registry)
            .unwrap_or_else(|e|
                panic!("Failed to set up '{}' game: {e:?}", type_name::<G>()))
    }
}
