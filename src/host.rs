// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cell::{Ref, RefCell};
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use crate::game::{self, Game, SetUp, State, Status, TrySetUp};

mod ctx;
pub use ctx::Ctx;

/// Error returned by [`Host::try_advance`] .
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum AdvanceError {
    /// Returned when a [`Host`] is advanced after the game previously panicked.
    /// This is an indicator that the `Host` is poisoned and the game needs to be restarted.
    Poisoned,

    /// Returned when the game has already ended and can no longer be advanced.
    GameOver,
}

impl std::error::Error for AdvanceError{ }

impl fmt::Display for AdvanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AdvanceError::Poisoned => write!(f, "The game previously panicked and cannot be advanced. HINT: This is an indicator that the Host is poisoned and must be recreated."),
            AdvanceError::GameOver => write!(f, "The game ended and can no longer be advanced. HINT: Create a new Host in order to start a new game"),
        }
    }
}

/// Wrapper for a game `async fn`. Allows advancing the game as well as borrowing [`Module`] data.
pub struct Host<G>
where
    G: Game,
{
    state: Rc<RefCell<State<G>>>,
    play: Option<Pin<Box<dyn Future<Output = G::Outcome>>>>,
    poisoned: bool,
}

impl<G> Host<G>
where
    G: Game,
{
    /// Consumes the provided [`Setup`] and sets up a new game with it.
    /// The game will **not** start until it is polled for the first time with [`advance`].
    pub fn new(mut game : G) -> Self
    where
        G: SetUp,
    {
        // Set up the game.
        let mut state = State::new();
        game.set_up(&mut state);
        Self::from_raw_parts(game, state)
    }

    /// Same as [`SetUp`] but returns an error if the [`Game`] could not be created.
    /// Requires [`Game`] to implement [`TrySetUp`].
    pub fn try_new(mut game : G) -> Result<Self, <G as TrySetUp>::Error>
    where
        G: TrySetUp,
    {
        // Set up the game.
        let mut state = State::new();
        game.try_set_up(&mut state)?;
        Ok(Self::from_raw_parts(game, state))
    }

    fn from_raw_parts(game : G, mut state : State<G>) -> Self {
        state.game = Some(game);

        // Freeze the State so that it can only be accessed via a Ctx or the Host.
        let state = Rc::new(RefCell::new(state));
        let ctx = game::Ctx(Rc::clone(&state));

        // Create the Future for the game, but don't poll it just yet.
        // The first call to Host::step will start the game.
        let play = Box::pin(G::play(ctx));

        Self {
            state,
            play: Some(play),
            poisoned: false,
        }
    }

    /// Same as [`advance`] but returns returns [`Poisoned`] if the game previously panicked.
    pub fn try_advance(&mut self) -> Result<Poll<()>, AdvanceError> {
        if self.poisoned {
            // The game previously panicked and can't be advanced further.
            return Err(AdvanceError::Poisoned);
        }

        let game = self.play.as_mut()
            .ok_or(AdvanceError::GameOver)?;

        // NOTE: The poisoned flag will stay set if polling the game function panics, guarding against future advances.
        // This is necessary because it is possible to catch the panic with catch_unwind.
        self.poisoned = true;
        let mut poll_ctx = Context::from_waker(Waker::noop());
        let poll = game.as_mut().poll(&mut poll_ctx);

        // TODO: Support awaiting `async` tasks that are not events, e.g. background tasks initiated by the game.
        assert!(!poll.is_pending(), "Game is awaiting a future not created by posturn. This is an error because it would cause the game to pause indefinitely. HINT: Remove the await");

        // NOTE: This MUST happen after any potential panics.
        self.poisoned = false;

        Ok(poll.map(|outcome| {
            // The game Future has returned an outcome. Store it and clear the old Future.
            self.state.borrow_mut().status = Status::Over(outcome);
            self.play.take();
        }))
    }

    /// Continues the game, returning [`Poll::Ready`]`(())` when the game is finally over.
    /// Each time this function returns [`Poll::Pending`], the game is paused waiting for input.
    /// This allows the host application to redraw, animate, etc. in response to events until ready to continue.
    ///
    /// # Panics
    /// If the game previously panicked, this function will panic without advancing.
    /// See [`try_advance`](Self::try_advance) for a version of this function which returns an error instead if the game panics.
    pub fn advance(&mut self) -> Poll<()> {
        self.try_advance()
            .unwrap_or_else(|error| panic!("Failed to advance Host: {}", error))
    }

    /// Borrows the game immutably through the [`Host`], allowing the host application to read [`Game`] state.
    pub fn game(&self) -> Ref<'_, G> {
        Ref::map(self.state.borrow(), State::game)
    }

    /// Borrows the [`Game::Outcome`] from the inner [`State`].
    /// Returns [`None`] if the game has not yet finished.
    pub fn borrow_outcome(&self) -> Option<Ref<'_, G::Outcome>> {
        Ref::filter_map(self.state.borrow(), State::outcome).ok()
    }

    /// Returns the [`Game::Outcome`] from the inner [`State`].
    /// Only available when the outcome is a [`Copy`] type.
    /// Returns [`None`] if the game has not yet finished.
    pub fn outcome(&self) -> Option<G::Outcome>
    where
        G::Outcome: Copy
    {
        self.borrow_outcome().map(|outcome| *outcome)
    }

    /// Returns `true` if the [`Host`] can no longer be advanced due to being poisoned.
    pub fn is_poisoned(&self) -> bool { self.poisoned }
}
