<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# How the pieces fit

This page is a map of every type in the plan and how they relate. Each type is described in more detail on its own
page; the diagrams are the big picture.

**Decided:** the types are split across four Rust modules, each with its own color: `posturn::host` (purple),
`posturn::game` (rose), `posturn::event` (blue), and `posturn::phase` (gold). The crate root only re-exports. A fifth,
`posturn::module`, exists only with the optional `module` feature, and is left out of
this page: see [Modules](../../modules.md).

- **API at a glance** is a simplified overview of the high-level API structure. It shows only the main **public**
  types that connect the modules, by name. Dotted arrows are dependencies (one type uses, creates, or hands out the
  other); solid arrows mean one type holds or refers to the other.
- **Each module's section** then has a full class diagram of that module's types, public and private, and the
  relationships between them. For `posturn::event` and `posturn::phase`, the section shows the types a definition is
  made of; the types that exist only while the game waits on an event, or while a phase runs, have their own diagrams,
  next to the description of [resume handles](./coroutines.md) and of [phase dispatch](./phases.md#dispatch).

**Names** don't repeat their module (per Clippy's `module_name_repetitions`), so types outside their own module's
diagram are written module-qualified: `game::Ctx`, `host::Ctx`, `event::Resume`, `phase::Next`. Within a module's own
diagram, the bare name is used. `game::Handle` appears in the `event` and `phase` diagrams too, and
`game::SetUp` and `game::TrySetUp` in the `host` diagram, module-qualified and drawn rose. (`Game`, `SetUp`, and
`TrySetUp` are re-exported from the crate root, so outside the diagrams the plan writes them unqualified.)

**Visibility** follows UML notation: a `-` prefix marks something private. Members already use it; types that are
private to the crate (never named by users of `posturn`) are also drawn with a `-` before their name, a darker fill,
and a dashed outline.

## API at a glance

```mermaid
%%{init: {"flowchart": {"nodeSpacing": 15, "rankSpacing": 25}}}%%
flowchart LR

    %% Layout: the order of declarations and edges was tuned by measuring rendered variants for size and edge
    %% crossings. Reordering lines here can change the layout noticeably.

    subgraph host ["posturn::host"]
        Host["Host#lt;G#gt;"]
        HostCtx["host::Ctx#lt;'a, G#gt;"]
    end
    subgraph phase ["posturn::phase"]
        Phase["Phase"]
        PhaseNext["phase::Next#lt;P, G#gt;"]
    end
    subgraph game ["posturn::game"]
        State["State#lt;G#gt;"]
        GameCtx["game::Ctx#lt;G#gt;"]
        Game["Game"]
    end
    subgraph event ["posturn::event"]
        EventResume["event::Resume#lt;E#gt;"]
        Event["Event"]
    end

    GameCtx -. "runs" .-> Phase
    Host -- "shares via Rc" --> State
    Host -. "gives the handler" .-> EventResume
    Host -. "gives callbacks" .-> HostCtx
    Host -- "owns (via game)" --> GameCtx
    GameCtx -. "hands hooks" .-> PhaseNext
    Game -. "set_up edits" .-> State
    GameCtx -. "emits" .-> Event

    style host fill:none,stroke:#b48cf0,stroke-width:4px,stroke-dasharray:1 9,stroke-linecap:round
    style game fill:none,stroke:#f08cc0,stroke-width:4px,stroke-dasharray:1 9,stroke-linecap:round
    style event fill:none,stroke:#6cb4f0,stroke-width:4px,stroke-dasharray:1 9,stroke-linecap:round
    style phase fill:none,stroke:#e8c45a,stroke-width:4px,stroke-dasharray:1 9,stroke-linecap:round
    style Host fill:#4b2e6b,stroke:#b48cf0,stroke-width:2px,color:#ffffff
    style HostCtx fill:#4b2e6b,stroke:#b48cf0,stroke-width:2px,color:#ffffff
    style Game fill:#6b2a4f,stroke:#f08cc0,stroke-width:2px,color:#ffffff
    style State fill:#6b2a4f,stroke:#f08cc0,stroke-width:2px,color:#ffffff
    style GameCtx fill:#6b2a4f,stroke:#f08cc0,stroke-width:2px,color:#ffffff
    style Event fill:#1e4f7a,stroke:#6cb4f0,stroke-width:2px,color:#ffffff
    style EventResume fill:#1e4f7a,stroke:#6cb4f0,stroke-width:2px,color:#ffffff
    style Phase fill:#6b5514,stroke:#e8c45a,stroke-width:2px,color:#ffffff
    style PhaseNext fill:#6b5514,stroke:#e8c45a,stroke-width:2px,color:#ffffff
```

The game side (`game::Ctx`) and the host side (`Host`) never register the same kind of thing: hooks belong to the game,
and event handlers to the host. Each side has its own context, in its own module: the game holds a
`game::Ctx`, and the host's callbacks receive a `host::Ctx`. Every registration returns the same
[`game::Handle`](./events.md#handles); the overview leaves it out.

## `posturn::host`

```mermaid
%%{init: {"class": {"nodeSpacing": 25, "rankSpacing": 20}}}%%
classDiagram
    direction TB

    %% Generics that nest, or contain `()`, are written with HTML entities (`#lt;`, `#gt;`, `#40;`, `#41;`): Mermaid
    %% misreads nested `~T~` generics as Markdown strikethrough, and treats any member containing `()` as a method.
    %% Layout: the order of declarations and the direction of each arrow (e.g. `A <.. B` instead of `B ..> A`, which
    %% means the same thing) were tuned by measuring rendered variants for size and edge crossings. Reordering lines
    %% or flipping arrows here can change the layout noticeably.

    class Host~G~ {
        -state: Rc#lt;RefCell#lt;game::State#lt;G#gt;#gt;#gt;
        -play: Option#lt;Pin#lt;Box#lt;dyn Future#lt;Output = G::Outcome#gt;#gt;#gt;#gt;
        +new(game: G) Host
        +try_new(game: G) Result#lt;Host, G::Error#gt;
        +on_event(callback) game::Handle
        +step() Step
        +try_step() Result#lt;Step, StepError#gt;
        +game() Ref#lt;G#gt;
        +is_waiting() bool
        +is_game_over() bool
        +borrow_outcome() Option#lt;Ref#lt;G::Outcome#gt;#gt;
        +outcome() Option#lt;G::Outcome#gt;
        +is_poisoned() bool
    }

    class SetUp["game::SetUp"] {
        <<trait>>
    }

    class TrySetUp["game::TrySetUp"] {
        <<trait>>
    }

    class StepError {
        <<enum>>
        Poisoned
        GameOver
    }

    class Ctx["Ctx#lt;'a, G#gt;"] {
        <<Copy>>
        -0: &'a game::State#lt;G#gt;
        +game() Ref#lt;'a, G#gt;
    }

    SetUp <.. Host : new() consumes
    TrySetUp <.. Host : try_new() consumes
    Host ..> Ctx : gives callbacks
    Host ..> StepError : try_step() returns

    style Host fill:#4b2e6b,stroke:#b48cf0,stroke-width:2px,color:#ffffff
    style SetUp fill:#6b2a4f,stroke:#f08cc0,stroke-width:2px,color:#ffffff
    style TrySetUp fill:#6b2a4f,stroke:#f08cc0,stroke-width:2px,color:#ffffff
    style Ctx fill:#4b2e6b,stroke:#b48cf0,stroke-width:2px,color:#ffffff
    style StepError fill:#4b2e6b,stroke:#b48cf0,stroke-width:2px,color:#ffffff
```

- **`Host<G>`** (UI side). Created from a game value, which `new` consumes for a `G: SetUp`, and `try_new` for a `G:
  TrySetUp`, returning the error if setting up fails. Holds one `Rc<RefCell<State<G>>>`, and the game future (pinned and
  boxed, `None` once finished). `borrow_outcome()` borrows what the game ended with from the `State`'s status, `Over`,
  once it is over; `outcome()` copies it, only when `G::Outcome: Copy`. The UI registers its event handlers on it at any
  time (each returning a handle), reads the game value through `game()` between steps, and calls `step()` to advance the
  game. There is no `game_mut()`: the UI can't change the game. `game()` and `borrow_outcome()` take `&self`, while `step()` and
  `on_event` take `&mut self`, so the UI can't hold a borrow across any of them. `step()` reads the `State`'s status,
  and [polls](./coroutines.md#waiting-by-polling) unless the game is over or poisoned; once that is
  `Poisoned` (`is_poisoned()`), every later `step()` panics. The status itself is private: `is_waiting()`,
  `is_game_over()` and `is_poisoned()` read it without handing out a borrow. `try_step()` returns a `StepError` where `step()` would panic. See [`Host` and contexts](./host.md), [Handing control
  to the UI](./ui_handlers.md), and [Driving the game](./driving.md).
- **`host::Ctx<'a, G>`**. A read-only, `Copy` view of the `State`, handed to every
  event handler; only `posturn` creates one. `game()` borrows the game value, for as long as `'a`; there is no
  `game_mut()`. Its lifetime ends with the call it was handed to. Code that only reads takes `&G`, or the part of the
  game it needs, such as `&Board`. See [`game::Ctx` and `host::Ctx`](./host.md#gamectx-and-hostctxa-g).
- **`host::Step`** (enum). How a `step()` ended: `Unhandled`, with an [`event::Unhandled`](./events.md#eventunhandled)
  for an event that has no handler; `Waiting`, for a resume handle someone still holds; or `GameOver`. It is
  `'static`, so every arm of a `match` on it can use the `Host`. See [Why `Step`?](./driving.md#why-step).
- **`host::StepError`** (enum). Why `try_step()` refused to run the game: `Poisoned` or `GameOver`. Its `Display`
  is the message `step()` panics with. See [`step()` and `try_step()`](./driving.md#step-and-try_step).
- **`game::SetUp`**, **`game::TrySetUp`** (drawn rose; see below). What `Host::new` and `Host::try_new` consume.

## `posturn::game`

```mermaid
%%{init: {{"class": {"nodeSpacing": 10, "rankSpacing": 50}}}}%%
classDiagram
    direction TB

    %% Generics that nest, or contain `()`, are written with HTML entities (`#lt;`, `#gt;`, `#40;`, `#41;`): Mermaid
    %% misreads nested `~T~` generics as Markdown strikethrough, and treats any member containing `()` as a method.
    %% Layout: the order of declarations and the direction of each arrow (e.g. `A <.. B` instead of `B ..> A`, which
    %% means the same thing) were tuned by measuring rendered variants for size and edge crossings. Reordering lines
    %% or flipping arrows here can change the layout noticeably.

    class TrySetUp {
        <<trait: SetUp>>
        type Error: Debug + 'static
        +try_set_up(&mut self, &mut State) Result
    }

    class Ctx~G~ {
        -0: Rc#lt;RefCell#lt;State#lt;G#gt;#gt;#gt;
        +emit(event) Option#lt;E::Response#gt;
        +run(phase, body) P::Output
        +game() Ref#lt;G#gt;
        +game_mut() RefMut#lt;G#gt;
        +game_over(outcome) !
        +on_phase(priority, hook) Handle
    }

    class SetUp {
        <<trait: Game>>
        +set_up(&mut self, &mut State)
    }

    class State~G~ {
        -game: Option#lt;G#gt;
        -defs_by_type: HashMap#lt;TypeId, Box#lt;dyn Any#gt;#gt;
        -status: Status#lt;G#gt;
        +on_phase(priority, hook) Handle
    }

    class Status["-Status#lt;G#gt;"] {
        <<enum>>
        NotStarted
        InProgress
        Waiting
        Unhandled#40;event::Unhandled#41;
        Over#40;G::Outcome#41;
        Poisoned
    }

    class Game {
        <<trait>>
        type Outcome
        +play(Ctx)$ async Outcome
    }

    class Handle {
        <<must_use>>
        ~0: Rc#lt;dyn Any#gt;
        drop() unregisters
    }

    Game <|-- SetUp
    SetUp <|-- TrySetUp
    State <-- Ctx : shares via Rc
    State <.. SetUp : set_up edits
    SetUp <|.. TrySetUp : blanket impl
    Ctx ..> Handle : on_phase returns
    Handle <.. State : on_phase returns
    Status --* State : status

    style Game fill:#6b2a4f,stroke:#f08cc0,stroke-width:2px,color:#ffffff
    style SetUp fill:#6b2a4f,stroke:#f08cc0,stroke-width:2px,color:#ffffff
    style TrySetUp fill:#6b2a4f,stroke:#f08cc0,stroke-width:2px,color:#ffffff
    style State fill:#6b2a4f,stroke:#f08cc0,stroke-width:2px,color:#ffffff
    style Ctx fill:#6b2a4f,stroke:#f08cc0,stroke-width:2px,color:#ffffff
    style Handle fill:#6b2a4f,stroke:#f08cc0,stroke-width:2px,color:#ffffff
    style Status fill:#3c1a2d,stroke:#f08cc0,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
```

- **`Game`** (trait, replaces `Setup`; re-exported from the crate root). Implemented by a struct holding everything
  needed to start one game, which `Host::new` takes by value. `play`, an `async fn` with no `self`, is the game
  itself, and returns its `Outcome`:
  `Infallible` for a game that never ends. The same `Outcome` is what `game_over` takes.
  `Host::new` moves the game value into the `State` after setup, where it
  is [borrowed](./games.md#borrowing-the-game) through `game()` and `game_mut()`. See [Defining a game](./games.md).
- **`SetUp`** (trait, supertrait `Game`; re-exported from the crate root). What `Host::new` requires. `set_up`
  registers the game's initial hooks before `play`, and does nothing by default, so a game with nothing to set up
  writes `impl SetUp for MyGame {}`. See [Setting up](./games.md#setting-up).
- **`TrySetUp`** (trait, supertrait `SetUp`; re-exported from the crate root). For a game whose setup can fail:
  `try_set_up` returns `Result<(), Self::Error>`, and `Host::try_new` hands the error to the host application. A
  blanket impl makes every `TrySetUp` game a `SetUp` game too, whose `set_up` panics on failure, so `Host::new` takes
  it as well. A game can't implement both.
- **`game::State<G>`**. Holds all of the hosted instance's state, in plain fields behind one `RefCell`: the game
  value, event and phase definitions in one `HashMap`, `defs_by_type`, each keyed by its own `TypeId` (as
  `Box<dyn Any>`, downcast after lookup; see [Storing definitions](./host.md#storing-definitions)), and the game's
  status, which holds the outcome once there is one; see [Inside the `State`](./host.md#inside-the-state). Users
  only see it as `&mut State<Self>` while setting up, where they register the game's initial hooks with `on_phase`.
  `Host::new` then moves the game value into it, and it into an `Rc<RefCell<..>>`, borrowed from then on under [the
  borrowing rule](./host.md#the-borrowing-rule).
- **`game::Ctx<G>`** (game side). A non-`Clone` newtype around the other `Rc<RefCell<State<G>>>`; only `Host::new`
  (or `try_new`) creates one. It is handed to `play` by value. Borrows the game value with `game()` and `game_mut()`,
  registers hooks at any time with `on_phase`, runs phases with `run`, and ends the game with
  [`game_over(outcome)`](./driving.md#ending-the-game), which takes a `G::Outcome` and returns `!`. Borrowing the game
  takes `&self`; registering, and everything that can suspend, directly (`emit`, `game_over`) or through hooks
  (`run`, and `forward` on a `phase::Next`), takes `&mut self`, so the game can't hold a borrow across any of them.
- **`game::Handle`** (re-exported by the prelude). Returned by `on_phase` and `Host::on_event`:
  every registration. A newtype whose `pub(crate)` field (`~`, UML's package visibility) holds the only strong `Rc` to
  what it registered, erased to `Rc<dyn Any>`, so dropping the handle frees the hook or handler and its
  callback: that is all unregistering takes. `#[must_use]`, and not generic, so one `Vec<Handle>` can hold handles of
  every kind. See [Handles](./events.md#handles).
- **`game::Status<G>`** (private enum). What the game is doing, as far as `Host::step()` is concerned:
  `NotStarted` (`step()` has never been called), `InProgress` (poll it), `Waiting` for an event to be answered,
  `Unhandled` (with an event nobody handles, until the same `step()` swaps it for
  `Waiting` and returns the event), `Over` (with what the game ended with), or `Poisoned` (every later `step()` panics, with one fixed message). `emit` sets it,
  `step()` sets it back once the resume handle is gone, `game_over` (or `step()`, when the game returns) ends it, and
  `step()` reads it. The UI never sees it, only what the `Host`'s accessors say about it. See [The game's
  status](./coroutines.md#the-games-status).

## `posturn::event`

```mermaid
%%{init: {"class": {"nodeSpacing": 40, "rankSpacing": 35}}}%%
classDiagram
    direction TB

    %% Generics that nest, or contain `()` or `[]`, are written with HTML entities (`#lt;`, `#gt;`, `#40;`, `#41;`,
    %% `#91;`, `#93;`): Mermaid misreads nested `~T~` generics as Markdown strikethrough, and treats any member
    %% containing `()` as a method.
    %% Arrows: a filled diamond (`*--` or `--*`, on the owner's side) is ownership through an `Rc`; a hollow one
    %% (`o--` or `--o`) is a `Weak` reference, which keeps nothing alive.
    %% Layout: the order of declarations and the direction of each arrow (e.g. `A <.. B` instead of `B ..> A`, which
    %% means the same thing) were tuned by measuring rendered variants for size and edge crossings. Reordering lines
    %% or flipping arrows here can change the layout noticeably.

    class Handler["-Handler#lt;E, G#gt;"] {
        -callback: Box#lt;Callback#lt;E, G#gt;#gt;
    }

    class Event {
        <<trait: Any + Debug>>
        type Response
    }

    class Handle["game::Handle"] {
        <<must_use>>
        drop() unregisters
    }

    class Callback["-Callback#lt;E, G#gt;"] {
        <<type = dyn Fn>>
        #40;host::Ctx#lt;'_, G#gt;, &E, Resume#lt;E#gt;#41;
    }

    class Def["-Def#lt;E, G#gt;"] {
        -handler: Weak#lt;Handler#lt;E, G#gt;#gt;
        -insert(callback) game::Handle
    }

    Def "1" o-- "0..1" Handler : the one
    Def ..> Handle : insert returns
    Handler --> Callback : holds
    Event <.. Def : defines for
    Handler "1" --* "1" Handle : keeps alive

    style Event fill:#1e4f7a,stroke:#6cb4f0,stroke-width:2px,color:#ffffff
    style Handle fill:#6b2a4f,stroke:#f08cc0,stroke-width:2px,color:#ffffff
    style Def fill:#112d46,stroke:#6cb4f0,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
    style Handler fill:#112d46,stroke:#6cb4f0,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
    style Callback fill:#112d46,stroke:#6cb4f0,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
```

How `Resume` holds the game until the event is answered is drawn under [Under the
hood](./coroutines.md#eventresume). See also [Events](./events.md) and [Handing control to the UI](./ui_handlers.md).

**Who keeps what alive.** Each handler is owned by exactly one `Rc`, held by its `Handle`; the definition refers to it
through a `Weak`. An `event::Resume` keeps no handler alive, and not the `State` either: it holds only a `Weak`
to its response slot.

- **`Event`** (trait, on top of `Any` and `Debug`). Declares a type as an event. `ctx.emit(ev).await` resolves to `Some` of its associated `Response`
  (`()` for an event that only tells the host something), or to `None` if nobody answered. The private types here also
  have a `G`, the game type, because handlers receive a `host::Ctx<'_, G>`; `Event` and `event::Resume` don't.
- **`event::Def<E, G>`** (private). The definition of event `E`: a `Weak` reference to its one handler, dead if there
  is none. `insert` panics if the handler is still alive, and otherwise stores the new one and returns the handle that
  owns it. Stored in the `State`'s `defs_by_type`, keyed by its own type. See [Definitions](./events.md#definitions).
- **`game::Handle`** (drawn rose). Returned by `Host::on_event`; it holds the only strong `Rc` to the handler, so
  dropping it frees the handler and its callback, and the way for another. See [Handles](./events.md#handles).
- **`event::Handler<E, G>`** (private). The registered handler: its callback, stored in place.
- **`event::Callback<E, G>`** (private type alias). The handler's callback with its closure type erased: `dyn
  Fn(host::Ctx<'_, G>, &E, Resume<E>)`. `Fn`, not `FnMut`, so it can be called through the handler's shared `Rc`
  without a `RefCell`; state belongs in the UI's own state, not in the callback.
- **`event::Resume<E>`.** What the handler receives: a `Weak` to `emit`'s typed slot for the response, and nothing
  else. Neither `Clone` nor `Copy`. `with(response)`, or `with_default()` when the `Response` implements `Default`,
  answers the event, filling the slot; `ignore()`, or dropping it, leaves the slot empty, so `emit` resolves to `None`.
  Either way the game continues once it is gone, which `emit` sees from the slot's weak count. If the game future is
  already gone, `with` and `with_default` return an `event::ResumeError`.
- **`event::ResumeError<E>`.** The response nobody was waiting for, in its public field. Its `Debug` and `Display` name
  the event, so the response needs neither.
- **`event::Unhandled`.** An event that had no handler, returned by `Host::step()` in `Step::Unhandled`: the event and
  its `Resume`, boxed together as a private `Suspension<E>`, behind the private trait `AnySuspension`. Its
  `Debug` prints the event. `downcast::<E>()` returns both, typed, or hands
  the `Unhandled` back; `is::<E>()` only looks. `on(|event: E, resume| ..)` starts an
  **`event::Match<R>`**, a chain of `on`s that runs the first closure whose event type matches, ended by `otherwise`.
  Dropping either drops the `Resume`, so `emit` resolves to `None`. See [Events nobody handles](./events.md#events-nobody-handles).

## `posturn::phase`

```mermaid
%%{init: {"class": {"nodeSpacing": 40, "rankSpacing": 35}}}%%
classDiagram
    direction TB

    %% Generics that nest, or contain `()` or `[]`, are written with HTML entities (`#lt;`, `#gt;`, `#40;`, `#41;`,
    %% `#91;`, `#93;`): Mermaid misreads nested `~T~` generics as Markdown strikethrough, and treats any member
    %% containing `()` as a method.
    %% Arrows: a filled diamond (`*--` or `--*`, on the owner's side) is ownership; a hollow one (`o--` or `--o`) is a
    %% `Weak` reference, which keeps nothing alive.
    %% Layout: the order of declarations and the direction of each arrow (e.g. `A <.. B` instead of `B ..> A`, which
    %% means the same thing) were tuned by measuring rendered variants for size and edge crossings. Reordering lines
    %% or flipping arrows here can change the layout noticeably.

    class Handle["game::Handle"] {
        <<must_use>>
        drop() unregisters
    }

    class Callback["-Callback#lt;P, G#gt;"] {
        <<trait, impl for every AsyncFn>>
        +call(&mut game::Ctx#lt;G#gt;, phase, Next#lt;P, G#gt;) LocalBoxFuture
    }

    class Def["-Def#lt;P, G#gt;"] {
        -hooks: Vec#lt;Weak#lt;Hook#lt;P, G#gt;#gt;#gt;
        -freeze() Box#lt;#91;Weak#lt;Hook#lt;P, G#gt;#gt;#93;#gt;
        -insert(priority, callback) game::Handle
    }

    class Hook["-Hook#lt;P, G#gt;"] {
        -priority: P::Priority
        -callback: Box#lt;dyn Callback#lt;P, G#gt;#gt;
    }

    class Phase {
        <<trait>>
        type Output
        type Priority: Ord
    }

    Def "1" o-- "*" Hook : sorted
    Def ..> Phase : defines for
    Handle "1" *-- "1" Hook : keeps alive
    Def ..> Handle : insert returns
    Hook --> Callback : holds

    style Phase fill:#6b5514,stroke:#e8c45a,stroke-width:2px,color:#ffffff
    style Handle fill:#6b2a4f,stroke:#f08cc0,stroke-width:2px,color:#ffffff
    style Def fill:#3a2e0b,stroke:#e8c45a,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
    style Hook fill:#3a2e0b,stroke:#e8c45a,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
    style Callback fill:#3a2e0b,stroke:#e8c45a,stroke-width:2px,stroke-dasharray:6 4,color:#c8c8c8
```

How `Chain`, `Next`, and `Body` carry a phase down its hooks is drawn under [Dispatch](./phases.md#dispatch). See also
[Phases and hooks](./phases.md).

**Who keeps what alive.** Each hook is owned by exactly one `Rc`, held by its `Handle`; everything else refers to it
through a `Weak`. Each run of a phase has exactly one `Chain`, owned by the `Next` that carries it from hook to hook.
Nothing is shared, so there is no `Rc` around it.

- **`Phase`** (trait). Declares a type as a phase: its `Output` is what `ctx.run(phase, body).await` resolves to, and
  its `Priority` orders its hooks. Every other type here also has a `G`, the game type, because hooks receive a
  `game::Ctx<G>`.
- **`phase::Def<P, G>`** (private). The definition of phase `P`: `Weak` references to its hooks, sorted by priority
  (greatest first, newest first among equals). `insert` prunes, inserts, and returns the handle; `freeze` copies the
  list for each `run`. Stored in the `State`'s `defs_by_type`, keyed by its own type. See [Definitions and
  dispatch](./phases.md#definitions-and-dispatch).
- **`game::Handle`.** As for events: every `on_phase` (on `State` and `game::Ctx`) returns a `game::Handle`.
- **`phase::Hook<P, G>`** (private). One registered hook: its priority and its callback, stored in place.
- **`phase::Callback<P, G>`** (private trait). A hook with its closure type erased, so its type depends only on `P`.
  Implemented for every `AsyncFn(&mut game::Ctx<G>, P, Next<P, G>) -> P::Output`; `call` boxes the future, which borrows
  the callback for as long as it runs. A trait rather than a `dyn Fn` alias, because only a trait method can name that
  borrow's lifetime.
- **`phase::Body<P, G>`** (private trait). A phase's body with its closure type erased. Implemented for every
  `AsyncFnOnce(&mut game::Ctx<G>, P) -> P::Output + 'static`; `call` consumes the box.
- **`phase::Chain<P, G>`** (private). The state of one run: a frozen copy of the `Def`'s `Weak`s, taken when the phase
  was run; the index of the next hook to try; and the body.
- **`phase::Next<P, G>`.** What a hook receives: it owns the `Chain`. `next.forward(ctx, phase)` walks on from the
  chain's index: it skips hooks that can no longer be upgraded (their handles were dropped), hands over to the next live
  hook, and calls the body when none are left. It never yields to the host by itself.
