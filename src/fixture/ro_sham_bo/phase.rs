// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::fixture::ro_sham_bo::Round;
use crate::phase::Phase;

/// The [`Phase`] in a game of [`ro_sham_bo`](self) where players select their throw.
/// Outputs each player's throw: the index of the sign they chose.
#[derive(Debug)]
pub struct Select;
impl Phase for Select {
    type Output = (u8, u8);
    type Priority = ();
}

/// The [`Phase`] in a game of [`ro_sham_bo`](self) where the game counts down to the reveal.
#[derive(Debug)]
pub struct Countdown;
impl Phase for Countdown {
    type Output = ();
    type Priority = ();
}

/// The [`Phase`] in a game of [`ro_sham_bo`](self) where the throws of both players are revealed
/// and a winner is chosen. May be followed by additional rounds if neither player wins.
#[derive(Debug)]
pub struct Reveal;
impl Phase for Reveal {
    type Output = Round;
    type Priority = ();
}
