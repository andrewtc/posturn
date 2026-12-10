// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use crate::game::{Game, Status};

/// Stores state for a running [`Game`].
pub struct Registry<G>
where
    G : Game,
{
    pub(crate) game: Option<RefCell<G>>,
    status: Rc<RefCell<Status<G>>>,
    defs_by_type: RefCell<HashMap<TypeId, Box<dyn Any>>>,
}

impl<G> Registry<G>
where
    G : Game,
{
    pub(crate) fn new() -> Self {
        Self {
            game: None,
            status: Rc::new(Status::NotStarted.into()),
            defs_by_type: RefCell::new(HashMap::new()),
        }
    }
}