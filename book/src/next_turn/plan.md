<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# The plan

> 🚧 This chapter is a living design document for `v0.4.0`. Decisions marked **Decided** are settled; anything under
> [Open questions](./plan/open_questions.md) is not.

`v0.4` replaces the `Play` trait, the old game-state `Host`, and the `genawaiter` dependency with these pieces:

1. **A `Game` sets itself up, then plays.** Each game is a struct holding its state. Implementing the `Game` trait means
   registering the game's initial hooks in `set_up`, if it has any, and writing the game itself as an `async fn play`,
   entirely by the user of the library, whose return type is the game's `Output`. The game value is then stored in the
   `Registry`, so the game and the UI can both borrow it. A game that would rather end from anywhere (inside a hook,
   say) never returns, and implements `GameOver` to call `ctx.game_over(outcome)` instead. `posturn` does not define
   what a game does; it only provides the machinery to run one. (See [Defining a game](./plan/games.md).)
2. **One `Registry`, several views of it.** All shared state lives in a `Registry`, including the **game value**,
   which holds everything the game shares with the UI. The UI creates a `Host<G>` from a game `G`; the host runs the
   game and lets the UI read the game value. The game owns the only `game::Ctx`, through which it reads and writes the
   game value, emits events, submits requests, and runs phases. A `host::Ctx` is the read-only view the `Host` hands to
   the UI's callbacks. The borrow checker guarantees that the game value isn't borrowed while control passes between
   the UI and the game. (See [`Host` and contexts](./plan/host.md).)
3. **Events and requests are types, and go straight to the host.** The game `emit`s events (broadcasts, which
   implement `Event`) and `submit`s requests (which implement `Request` and resolve to a typed `Response`). Either one
   hands control to the host application at once. Registering anything returns a handle, and dropping the handle
   unregisters it. (See [Events and requests](./plan/events.md).)
4. **Phases are overridden from the inside.** A phase (a type implementing `Phase`) names a section of game code that
   the game runs with `ctx.run(phase, body)`. Hooks, `async` functions registered at any time with a priority, wrap
   the body middleware-style: they can change the phase, post-process its output, or replace the body. Phases never
   yield to the host by themselves. (See [Phases and hooks](./plan/phases.md).)
5. **The UI listens and answers.** The UI registers plain (non-`async`) callbacks on the `Host`: any number of
   listeners per event type with `on_event`, and one handler per request type with `on_request`. Each receives an
   `event::Resume<E>` or `request::Resume<R>`, which keeps the game paused until the UI is ready to continue. (See
   [Handing control to the UI](./plan/ui_handlers.md).)

For a map of every type and how they relate, see [How the pieces fit](./plan/types.md).

**Modules**, which split the shared state into separately borrowed pieces, are deferred: they will come back as an
optional `module` feature once everything above works without them. See [Modules](../modules.md).

The rest of this chapter covers [driving the game](./plan/driving.md), the
[coroutine machinery underneath](./plan/coroutines.md), a [worked example](./plan/example.md),
[open questions](./plan/open_questions.md), [future work](./plan/future_work.md), and the
[implementation steps](./plan/implementation.md).

## How a turn flows

```mermaid
sequenceDiagram
    participant UI as UI loop
    participant H as Host
    participant G as game async fn
    participant P as phase hooks
    participant C as request handler

    UI->>H: step()
    H->>G: poll
    G->>P: ctx.run(ChooseActionPhase, body).await
    P->>P: hooks run in priority order,<br/>each may call next.forward(ctx, phase)
    P->>C: the body: ctx.submit(PartyInputRequest).await<br/>calls handler(&req, request::Resume)
    Note over C: UI stores the resume handle
    C-->>H: game is now Pending
    H-->>UI: Poll::Pending
    Note over UI: host.game() to render, read keys...
    UI->>C: resume.with(PartyInput::Move(..))
    UI->>H: step()
    H->>G: poll
    C-->>P: PartyInput::Move(..)
    P-->>G: (possibly modified) PartyInput
    Note over G: continues to next phase, emit, or request, or returns
```

## Hard constraints

- **Single-threaded and cooperative.** No threads, no executor crate, no `Send`/`Sync` anywhere in the public API.
  `Host`, `game::Ctx`, and all handles are deliberately `!Send` and `!Sync` (they are built on `Rc`).
- **No dependencies.** `genawaiter` is removed and nothing replaces it.
- **The caller drives the game by hand.** `posturn` never polls on its own.
- **Borrowing mistakes are compile errors** where possible: holding a borrow of the game value while the game
  suspends, or while the UI steps the game, does not compile.
- **No `unsafe`.** Shared state lives in `RefCell`s inside the `Rc`-shared `Registry`, so every borrow is checked: at
  compile time where possible, and at runtime otherwise.
- **MSRV of Rust 1.86. Decided.** `AsyncFn` (async closures) and `Waker::noop()` need 1.85; trait upcasting
  (`&dyn game::AnyDef` to `&dyn Any`, to downcast definitions) needs 1.86.
