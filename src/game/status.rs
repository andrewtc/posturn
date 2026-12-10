// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::game::Game;

/// Tracks the high-level state of a running [`Game`].
#[non_exhaustive]
pub enum Status<G>
where
    G : Game
{
    /// The [`Game`] has been set up, but the host application has not yet called [`Host::step`](crate::host::Host::step).
    NotStarted,

    /// The [`Host`](crate::host::Host) has called [`Host::step`](crate::host::Host::step) and it is currently advancing.
    InProgress,

    /// The [`Game`] is paused waiting for an [`Event`](crate::event::Event) to be processed by the host application.
    Paused {
        /// The name of the [`Event`](crate::event::Event) that the [`Game`] is awaiting, for debugging purposes.
        event_name: &'static str,

        /// The number of [`Resume`](crate::event::Resume) handles being awaited. The [`Game`] will **not** continue until this reaches zero.
        resume_count: usize
    },

    /// The [`Game`] is paused waiting for the response to a pending [`Request`](crate::request::Request) from the host application.
    Waiting {
        /// The name of the [`Request`](crate::request::Request) that the [`Game`] is awaiting, for debugging purposes.
        request_name: &'static str
    },

    /// The [`Game`] is over, i.e. it has finished with an [`Outcome`](Game::Outcome).
    /// This either means that the [`Game::play`] function returned an outcome or that the function
    /// called [`Ctx::game_over`](crate::game::Ctx::game_over) to end the game directly.
    Over(G::Outcome),

    /// The [`Game`] panicked or is otherwise in an error state and is unable to continue.
    /// Future calls to [`Host::step`](crate::host::Host::step) will panic, and [`Host::try_step`](crate::host::Host::try_step) will return an error.
    Poisoned,
}