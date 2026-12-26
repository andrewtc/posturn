// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An [`Event`] is a simple payload emitted by a game `async fn` whenever it needs to cause side
//! effects in the host application, e.g. play an animation, sound effect, etc.

use std::cell::Cell;
use std::rc::Weak;
use std::any::type_name;

/// Marker `trait` for an event payload that can be yielded from a game.
/// Every type of event that can be emitted from a running game **must** implement this `trait`.
pub trait Event : 'static {
    /// The expected type of input after this [`Event`] has been emitted.
    type Response: 'static;
}

/// Handle which allows resuming a [`Game`](crate::game::Game) once an [`Event`] has been processed
/// by the host application.
pub struct Resume<E>(pub(crate) Weak<Cell<Option<E::Response>>>)
where
    E: Event;

impl<E> Resume<E>
where
    E: Event,
{
    /// Responds to the [`Event`], passing back the specified [`Response`](Event::Response).
    /// This will be received by the [`Game`](crate::game::Game) when the [`Host`](crate::host::Host)
    /// next advances it.
    ///
    /// # Errors
    /// Returns a [`ResumeError`] containing the original `Response` if the response was not posted.
    /// Note that this does **not** pass back the [`Resume`] handle on error. That is because an
    /// error usually indicates that the `Game` has already cleaned up and resuming again would fail.
    pub fn with(self, response: E::Response) -> Result<(), ResumeError<E>>{
        let Some(dropbox) = self.0.upgrade() else {
            return Err(ResumeError(response));
        };
        dropbox.set(Some(response));
        Ok(())
    }

    /// Same as [`with`](Self::with), but resumes the [`Game`](crate::game::Game) with a default value.
    /// This function is **only** available when [`E::Response`](Event::Response) implements [`Default`].
    pub fn with_default(self) -> Result<(), ResumeError<E>>
    where
        E::Response: Default,
    {
        self.with(Default::default())
    }

    /// Consumes the [`Resume`] handle **without** submitting a [`Response`](Event::Response).
    /// The [`Game`](crate::game::Game) will resume with [`None`], indicating that the event wasn't
    /// handled.
    /// 
    /// # ⚠️ A word of warning
    /// Depending on the `Game` implementation, ignoring an `Event` may be handled gracefully or
    /// cause the `Game` to panic.
    pub fn ignore(self) { }
}

/// [`Error`](std::error::Error) type returned by [`Resume::with`] when the
/// [`Game`](crate::game::Game) is dropped before a [`Response`](Event::Response) could be returned.
pub struct ResumeError<E>(pub E::Response)
where
    E: Event;

impl<E> std::error::Error for ResumeError<E>
where
    E: Event,
{ }

impl<E> std::fmt::Debug for ResumeError<E>
where
    E: Event,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple(&type_name::<ResumeError<E>>())
            .finish_non_exhaustive()
    }
}

impl<E> std::fmt::Display for ResumeError<E>
where
    E: Event,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "The Game is no longer awaiting a response to {}. HINT: Was the Host dropped?",
               &type_name::<E>())
    }
}
