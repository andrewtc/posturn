// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::event::Event;
use super::Round;

/// [`Event`] prompting the host application to supply both players' throws.
pub struct Select;
impl Event for Select {
    type Response = (u8, u8);
}

/// [`Event`] that notifies the host application that we are counting down to the reveal.
pub struct Countdown(pub u8);
impl Event for Countdown {
    type Response = ();
}

/// [`Event`] that notifies the host application that the game has revealed both players' throws for
/// the current [`Round`] and determined a winner (if any).
pub struct Reveal(pub Round);
impl Event for Reveal {
    type Response = ();
}
