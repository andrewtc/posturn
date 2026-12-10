// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::rc::Rc;
use crate::game::{Game, Registry};

/// A mutable view of the [`Registry`].
/// This is provided to the [`Game`] when it is first started to allow access to game state.
pub struct Ctx<G>(pub(crate) Rc<Registry<G>>)
where
    G : Game;