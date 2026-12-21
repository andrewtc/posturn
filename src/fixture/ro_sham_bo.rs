// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A rock-paper-scissors game with a configurable number of signs, for testing purposes.

use crate::game::{Ctx, SetUp};

/// Unique identifier for a player in a game of [`ro_sham_bo`](self).
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum Player {
    One,
    Two,
}

/// The outcome of a round of [`ro_sham_bo`](self).
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct Round {
    pub throws: (u8, u8),
    pub winner: Option<Player>,
}

pub mod event;

pub mod phase;

#[cfg(test)]
mod tests;

pub struct Game {
    num_signs: u8,
    max_countdown: u8,
    last_round: Option<Round>,
}

impl Game {
    /// Creates a new game of [`ro_sham_bo`](self) with the specified number of signs (`num_signs`).
    /// If `countdown` is greater than zero, the game will count down from this number before starting.
    pub fn with_setup(num_signs: u8, max_countdown: u8) -> Self {
        assert!(num_signs > 1, "Invalid number of signs specified ({num_signs}). Must be at least 2");

        let odd_num_signs = num_signs & 1 == 1;
        assert!(odd_num_signs, "Invalid number of signs specified ({num_signs}). Must be an odd number, e.g. 3 or 5");
        
        Self {
            num_signs,
            max_countdown,
            last_round: None,
        }
    }

    /// Given a pair of throws, determines the winner of the [`Round`].
    /// If both players threw the same sign, the round is a tie and there is no winner.
    pub fn winner(first_throw: u8, second_throw: u8) -> Option<Player> {
        if first_throw == second_throw {
            // It's a tie.
            return None;
        }

        // Resolve winner by modeling signs as a balanced tournament where each vertex beats every
        // other vertex measured clockwise along the edge of the outer ring.
        let highest_wins = first_throw.abs_diff(second_throw) & 1 == 1;
        let highest_comes_first = first_throw > second_throw;
        let winner = if highest_wins == highest_comes_first { Player::One } else { Player::Two };
        Some(winner)
    }

    pub fn num_signs(&self) -> u8 { self.num_signs }
    pub fn max_countdown(&self) -> u8 { self.max_countdown }

    pub fn last_round(&self) -> Option<&Round> {
        self.last_round.as_ref()
    }
}

impl SetUp for Game { }

impl crate::Game for Game {
    type Outcome = Player;

    async fn play(mut ctx: Ctx<Self>) -> Self::Outcome {
        loop {
            // Reset the game for the next round.
            ctx.game_mut().last_round.take();

            let throws = ctx.run(phase::Select, async |ctx: &mut Ctx<Self>| {
                ctx.emit(event::Select)
                    .await
                    .expect("Both players must select throws before game can continue")
            }).await;

            // Validate throws.
            let num_signs = ctx.game().num_signs;
            assert!(throws.0 < num_signs, "Player 1's throw is invalid ({}). Must be in the range 0..={num_signs}", throws.0);
            assert!(throws.1 < num_signs, "Player 2's throw is invalid ({}). Must be in the range 0..={num_signs}", throws.1);

            ctx.run(phase::Countdown, async |ctx: &mut Ctx<Self>| {
                let max_countdown = ctx.game().max_countdown;
                for count in (1..=max_countdown).rev() {
                    // Count down before the reveal.
                    ctx.emit(event::Countdown(count)).await;
                }
            }).await;

            let round = ctx.run(phase::Reveal, async move |_: &mut Ctx<Self>| {
                // Determine the winner and store the result of the round.
                let winner = Self::winner(throws.0, throws.1);
                Round { throws, winner }
            }).await;

            ctx.game_mut().last_round = Some(round);
            ctx.emit(event::Reveal(round)).await;

            if let Some(player) = round.winner {
                // Game over!
                break player;
            }
        }
    }
}
