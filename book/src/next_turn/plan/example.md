<!--
SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>

SPDX-License-Identifier: CC-BY-SA-4.0
-->

# Worked example

An RPG with an overworld and a battle minigame, written against the planned API. This is the design target, not
compiling code yet.

## Events and phases

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
pub enum PartyInput {
   Move { direction: Direction },
   Rest { hours: NonZeroU8 },
   UseItem { item_idx: usize },
}

/// Events: declared explicitly with the `Event` trait. Only the UI handles them.
///
/// The game can't continue until the player decides what the party does next.
#[derive(Debug)]
pub struct PartyInputEvent;
impl Event for PartyInputEvent { type Response = PartyInput; }

/// Notifications: the UI presents them, then answers with `()`.
#[derive(Debug)]
pub struct PartyMovedEvent { pub direction: Direction }
impl Event for PartyMovedEvent { type Response = (); }

#[derive(Debug)]
pub struct PartyRestedEvent { pub hours: NonZeroU8 }
impl Event for PartyRestedEvent { type Response = (); }

/// Who sees a phase first. The variant declared last runs first: mods, then the rules, then the phase's body.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority { Rules, Mods }

/// Phases: sections of the game that hooks can override.
pub struct ChooseActionPhase;
impl Phase for ChooseActionPhase { type Output = PartyInput; type Priority = Priority; }

pub struct MovePhase { pub direction: Direction }
impl Phase for MovePhase { type Output = (); type Priority = Priority; }
```
<!-- SPDX-SnippetEnd -->

## The game type

The game value holds the whole playthrough. Its public fields are what the UI draws, with `host.game()`; the rest is
private to the `rpg` crate.

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
/// Everything needed to start (or resume) a playthrough, and everything the UI may look at.
pub struct Rpg {
   pub overworld: Overworld,
   pub inventory: Inventory,
   pub battle: Battle,
   /// The party's status effects, each owning the handles of the hooks that implement it. See "Handles".
   pub effects: Effects,
   /// The handles of the hooks that last the whole game: the game's own rules, and its mods'.
   handles: Vec<Handle>,
   /// Installed during setup, after the game's own hooks. See "A mod that overrides behavior".
   mods: Vec<Box<dyn Mod>>,
}

/// Overworld state the UI needs in order to draw the map.
pub struct Overworld {
   pub level: Box<Level>,
   pub time_of_day: GameTimeOfDay,
   pub party_location: Vector2i,
   pub party: Vec<Character>,
}

impl Rpg {
   pub fn from_save(save: &Save) -> Self;

   pub fn with_mod(mut self, game_mod: impl Mod + 'static) -> Self {
      self.mods.push(Box::new(game_mod));
      self
   }
}

/// The game never ends (`play` loops forever): its `Outcome` is `Infallible`, so there is nothing to return, or to hand
/// to `ctx.game_over`.
impl Game for Rpg {
   type Outcome = Infallible;

   // `play`: see "The game", below.
}

impl SetUp for Rpg {
   fn set_up(&mut self, state: &mut State<Self>) {
      // Hook our own move phase, so that mods (at a higher priority) can wrap or override it. It's part of the rules
      // for the whole game, so the game value (which lives as long as the game) keeps its handle.
      self.handles.push(state.on_phase(Priority::Rules, after_move));

      for game_mod in self.mods.drain(..) {
         self.handles.extend(game_mod.install(state));
      }
   }
}
```
<!-- SPDX-SnippetEnd -->

## The game

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In `impl Game for Rpg`, continued. From here on, the game value is reached with `ctx.game()` and `ctx.game_mut()`.
async fn play(mut ctx: game::Ctx<Self>) -> Infallible {
   loop {
      // A phase whose body asks the player, so that hooks may answer instead.
      let input = ctx.run(ChooseActionPhase, async |ctx: &mut game::Ctx<Rpg>, _| {
         ctx.emit(PartyInputEvent).await.expect("the UI should answer `PartyInputEvent`")
      }).await;
      match input {
         PartyInput::Move { direction } => ctx.run(MovePhase { direction }, move_party).await,
         PartyInput::Rest { hours } => {
            ctx.game_mut().overworld.time_of_day += GameDuration::hours(hours.get());
            ctx.emit(PartyRestedEvent { hours }).await;
         }
         PartyInput::UseItem { item_idx } => {
            // Delegate to another subsystem's async logic.
            inventory::use_item(&mut ctx, item_idx).await;
         }
      }
   }
}

/// The body of `MovePhase`: the move itself.
async fn move_party(ctx: &mut game::Ctx<Rpg>, phase: MovePhase) {
   // A temporary borrow, dropped at the end of the statement.
   let moved = ctx.game_mut().overworld.try_move(phase.direction);
   if moved {
      ctx.emit(PartyMovedEvent { direction: phase.direction }).await; // The UI animates the walk.
   }
}

/// The game's own rules for a move, hooked at `Priority::Rules`: everything that follows a step.
async fn after_move(ctx: &mut game::Ctx<Rpg>, phase: MovePhase, next: phase::Next<MovePhase, Rpg>) {
   next.forward(ctx, phase).await; // The move itself, and anything hooked below this.

   ctx.game_mut().overworld.time_of_day += GameDuration::minutes(1);

   // Scripts may play animations, ask questions, or start a battle before returning here.
   evaluate_triggers(ctx).await;

   // The borrow in an `if` condition ends with the condition, before the block runs.
   if ctx.game().battle.is_in_progress() {
      // The whole battle minigame runs here, and returns its result like any `async fn`. The UI switches screens when
      // it sees the battle start; see "The UI".
      let outcome = battle::play(ctx).await;
      if outcome.is_defeat() {
         ctx.game_mut().overworld.respawn_party();
      }
   }
}
```
<!-- SPDX-SnippetEnd -->

Every borrow of the game here ends before the next `await`. Writing, say, `let rpg = ctx.game_mut();` and then awaiting
an emit while `rpg` is still in use would not compile, and neither would an `if let` that borrows the game around an
`await` (see [The borrowing rule](./host.md#the-borrowing-rule)).

## The UI

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
let ui = Rc::new(RefCell::new(Ui::new()));
let mut host = Host::new(Rpg::from_save(&save)); // Host<Rpg>

// The overworld screen's handlers. They stay registered while it's open.
let mut overworld_screen = OverworldScreen::open(&mut host, &ui);
let mut battle_screen = None;

loop {
   host.step(); // Returns `Pending` at once while the UI still holds a resume handle.

   // Switch screens between steps. The UI can't register handlers from inside a callback, which can't reach the
   // `Host`; so the battle-start handler keeps its `event::Resume` unanswered, and the game waits here until the
   // switch is done.
   if ui.borrow().battle_starting() && battle_screen.is_none() {
      battle_screen = Some(BattleScreen::open(&mut host, &ui)); // Registers the battle's handlers...
      ui.borrow_mut().release_battle_start(); // ...then answers the `event::Resume`, letting the battle begin.
   }
   if ui.borrow().battle_ended() {
      battle_screen = None; // Drops its handles, which unregisters its handlers.
   }

   let rpg = host.game();
   ui.borrow_mut().update_and_render(&rpg.overworld); // May use a stored resume handle.
}

impl OverworldScreen {
   fn open(host: &mut Host<Rpg>, ui: &Rc<RefCell<Ui>>) -> Self {
      let u = ui.clone();
      let prompt = host.on_event(move |ctx, _: &PartyInputEvent, resume| {
         u.borrow_mut().prompt_party(ctx, resume) // `ctx.game()` shows what the party can do.
      });
      let u = ui.clone();
      let walk = host.on_event(move |_ctx, ev: &PartyMovedEvent, resume| {
         u.borrow_mut().animate_walk(ev.direction, resume)
      });
      let u = ui.clone();
      let rest = host.on_event(move |_ctx, ev: &PartyRestedEvent, resume| {
         u.borrow_mut().fade_to_black(ev.hours, resume)
      });
      let u = ui.clone();
      let battle = host.on_event(move |_ctx, _: &BattleStartedEvent, resume| {
         u.borrow_mut().hold_battle_start(resume) // Kept until the battle screen is open.
      });
      OverworldScreen { handles: vec![prompt, walk, rest, battle] }
   }
}
```
<!-- SPDX-SnippetEnd -->

## A mod that overrides behavior

A mod adds hooks to a game during setup. The RPG accepts any number of them, and installs them after its own hooks.
The mod's hooks run first because of their priority, `Priority::Mods`, not because they were registered later. They
last the whole game, so `install` returns their handles, and the RPG keeps them with its own. (A mod that could be
switched off mid-game would need a place of its own to keep its handles, so it could drop them, like `Poison` in
[Handles](./events.md#handles). That is one of the things [modules](../../modules.md#to-revisit) are for.)

A mod can't wrap the game, as an `IceAndRest<G>: Game` would: the wrapper's `State<IceAndRest<G>>` isn't the
`State<G>` that `G::set_up` takes. So the RPG defines what a mod is, and installs them itself. (See [Open
questions](./open_questions.md).)

<!--
SPDX-SnippetBegin
SPDX-SnippetCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
SPDX-License-Identifier: MIT OR Apache-2.0
-->
```rust,ignore
// In the `rpg` crate:

/// Something that adds hooks to the RPG, after its own. Boxed, so `Rpg` can hold any number of them.
pub trait Mod {
   /// Registers the mod's hooks, and returns their handles, which the RPG keeps for the whole game.
   fn install(self: Box<Self>, state: &mut State<Rpg>) -> Vec<Handle>;
}

// In the mod's crate:

pub struct IceAndRest;

impl rpg::Mod for IceAndRest {
   fn install(self: Box<Self>, state: &mut State<Rpg>) -> Vec<Handle> {
      // At `Priority::Mods`, so it wraps the game's own hook.
      let on_move = state.on_phase(Priority::Mods, async |ctx: &mut game::Ctx<Rpg>, phase: MovePhase, next| {
         if ctx.game().overworld.is_on_ice() {
            // Slide one extra tile, then let the default behavior run.
            ctx.game_mut().overworld.try_move(phase.direction);
         }
         next.forward(ctx, phase).await
      });

      // Auto-rest when the party is exhausted. Not forwarding skips the body, so the prompt is never shown.
      let on_choose = state.on_phase(
         Priority::Mods,
         async |ctx: &mut game::Ctx<Rpg>, phase: ChooseActionPhase, next| {
            if ctx.game().overworld.party_is_exhausted() {
               return PartyInput::Rest { hours: NonZeroU8::new(8).unwrap() };
            }
            next.forward(ctx, phase).await
         },
      );

      vec![on_move, on_choose]
   }
}

let mut host = Host::new(Rpg::from_save(&save).with_mod(IceAndRest));
```
<!-- SPDX-SnippetEnd -->
