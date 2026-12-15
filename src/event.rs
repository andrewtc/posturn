// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An [`Event`] is a simple payload emitted by a game `async fn` whenever it needs to cause side
//! effects in the host application, e.g. play an animation, sound effect, etc.

/// Marker `trait` for an event payload that can be yielded from a game.
/// Every type of event that can be emitted from a running game **must** implement this `trait`.
pub trait Event : 'static {
    /// The expected type of input after this [`Event`] has been emitted.
    type Response: 'static;
}
