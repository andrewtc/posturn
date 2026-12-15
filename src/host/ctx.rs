// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cell::{Ref, RefCell};
use crate::game::{Game, State};

/// A read-only view of the [`Game`], accessible to the host application via the [`Host`](super::Host).
pub struct Ctx<'a, G>(pub(crate) &'a RefCell<State<G>>)
where
    G: Game;

impl<'a, G> Ctx<'a, G>
where
    G: Game,
{
    /// Borrows the game immutably through the [`Ctx`], allowing the host application to read [`Game`] state.
    pub fn game(&self) -> Ref<'a, G> {
        Ref::map(self.0.borrow(), State::game)
    }
}

impl<'a, G> Clone for Ctx<'a, G>
where
    G: Game,
{
    fn clone(&self) -> Self {
        Self(self.0)
    }
}

impl<'a, G> Copy for Ctx<'a, G>
where
    G: Game,
{ }