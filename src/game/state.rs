// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::any::{Any, TypeId};
use std::collections::HashMap;
use crate::game::{Game, Status};

/// Stores state for a running [`Game`].
pub struct State<G>
where
    G : Game,
{
    pub(crate) game: Option<G>,
    pub(crate) status: Status<G>,
    defs_by_type: HashMap<TypeId, Box<dyn Any>>,
}

impl<G> State<G>
where
    G : Game,
{
    pub(crate) fn new() -> Self {
        Self {
            game: None,
            status: Status::NotStarted,
            defs_by_type: HashMap::new(),
        }
    }

    pub(crate) fn game(&self) -> &G {
        self.game.as_ref().expect("Expected Game to be initialized")
    }
    
    pub(crate) fn game_mut(&mut self) -> &mut G {
        self.game.as_mut().expect("Expected Game to be initialized")
    }

    pub fn outcome(&self) -> Option<&G::Outcome> {
        match &self.status {
            Status::Over(outcome) => Some(outcome),
            _ => None,
        }
    }
}