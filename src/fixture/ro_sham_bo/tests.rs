// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Game, Player};

#[test]
#[should_panic = "Must be at least 2"]
fn game_setup_fails_if_num_signs_is_zero() {
    Game::with_setup(0, 3);
}

#[test]
#[should_panic = "Must be at least 2"]
fn game_setup_fails_if_num_signs_is_one() {
    Game::with_setup(1, 3);
}

#[test]
#[should_panic = "Must be an odd number"]
fn game_setup_fails_if_num_signs_even() {
    Game::with_setup(2, 3);
}

#[test]
fn game_picks_correct_winner() {
    assert_eq!(Game::winner(0, 1), Some(Player::Two));
    assert_eq!(Game::winner(0, 2), Some(Player::One));
    assert_eq!(Game::winner(1, 2), Some(Player::Two));
    assert_eq!(Game::winner(2, 1), Some(Player::One));
    assert_eq!(Game::winner(2, 2), None);
}