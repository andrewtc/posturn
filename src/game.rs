// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::any::Any;
use std::rc::Rc;

#[must_use = "Handle must be used. HINT: Dropping the Handle here would unregister the hook immediately"]
#[expect(dead_code, reason = "Opaque Handle keeps registered hook alive but is never read")]
pub struct Handle(pub(crate) Rc<dyn Any>);
