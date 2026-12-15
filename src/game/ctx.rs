// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cell::{Ref, RefCell, RefMut};
use std::rc::Rc;
use crate::game::{Game, State};

/// A mutable view of the [`State`].
/// This is provided to the [`Game`] when it is first started to allow access to game state.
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
}