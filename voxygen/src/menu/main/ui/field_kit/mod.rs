//! A working page of the field guide. Only these three sample vials move.
//! The guide has no client, player inventory, account, save or network handle.
mod sheet;

use crate::window::MenuInput;
use common::{
    comp::{Inventory, Item, slot::InvSlotId},
    orun::{
        Intent,
        jug::{Jug, ROWS},
    },
};
use iced::{keyboard::KeyCode, mouse};
use std::{ops::Range, time::Instant};

const POOL: Range<u16> = 0..3;
const FLASK: Range<u16> = 3..5;
const BEDS: Range<u16> = 5..7;
const LOST: Range<u16> = 7..8;
fn slot(n: u16) -> InvSlotId { InvSlotId::new(0, n) }

struct Samples(Inventory);

impl Default for Samples {
    fn default() -> Self {
        let mut bag = Inventory::with_empty();
        for n in POOL {
            let vial = Item::new_from_asset_expect("common.items.crafting_ing.empty_vial");
            assert!(matches!(bag.insert_at(slot(n), vial), Ok(None)));
        }
        Self(bag)
    }
}

impl Samples {
    fn count(&self, range: Range<u16>) -> i16 {
        range.filter(|&n| self.0.get(slot(n)).is_some()).count() as i16
    }

    fn jug(&self) -> Jug {
        Jug {
            carried: self.count(FLASK),
            watered: self.count(BEDS),
            spilled: self.count(LOST),
        }
    }

    fn transfer(&mut self, from: Range<u16>, to: Range<u16>, quantity: i16) {
        for _ in 0..quantity {
            let src = from
                .clone()
                .map(slot)
                .find(|&s| self.0.get(s).is_some())
                .unwrap();
            let dst = to
                .clone()
                .map(slot)
                .find(|&s| self.0.get(s).is_none())
                .unwrap();
            self.0.swap_slots(src, dst);
        }
    }

    fn advance(&mut self, repaired: bool) {
        let jug = self.jug();
        if jug.watered == ROWS {
            self.transfer(BEDS, POOL, jug.watered);
            self.transfer(LOST, POOL, jug.spilled);
        } else if jug.carried == 0 {
            if let Some((next, _)) = jug.change(Intent::DrawWater) {
                self.transfer(POOL, FLASK, next.carried);
            }
        } else {
            if !repaired && let Some((next, _)) = jug.change(Intent::Spill) {
                self.transfer(FLASK, LOST, next.spilled - jug.spilled);
            }
            let load = self.jug();
            if let Some((next, _)) = load.change(Intent::WaterHerbs) {
                self.transfer(FLASK, BEDS, next.watered - load.watered);
            }
        }
        debug_assert_eq!(self.count(POOL), self.jug().remaining());
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Action {
    #[default]
    Advance,
    Route,
    Motion,
    Close,
}

const ACTIONS: [Action; 4] = [
    Action::Advance,
    Action::Route,
    Action::Motion,
    Action::Close,
];

#[derive(Default)]
pub(super) struct Page {
    samples: Samples,
    repaired: bool,
    still: bool,
    pub(super) close: bool,
    focus: Action,
    pressed: Option<Action>,
    held: bool,
    press_start: Option<Instant>,
    released: Option<(Action, Instant)>,
    focused: Option<Instant>,
    actions: u64,
}

impl Page {
    fn select(&mut self, action: Action) {
        if self.focus != action {
            self.focus = action;
            self.focused = Some(Instant::now());
        }
    }

    fn activate(&mut self, action: Action) {
        if self.close {
            return;
        }
        self.released = Some((action, Instant::now()));
        match action {
            Action::Advance => {
                self.samples.advance(self.repaired);
                self.actions += 1;
                if std::env::var_os("ORUN_TRACE").is_some() {
                    tracing::info!(action = self.actions, jug = ?self.samples.jug(), "Orun journal");
                }
            },
            Action::Route => self.repaired = !self.repaired,
            Action::Motion => self.still = !self.still,
            Action::Close => self.close = true,
        }
    }

    pub(super) fn cancel(&mut self) {
        self.held = false;
        self.press_start = None;
        self.pressed = None;
    }

    pub(super) fn input(&mut self, input: MenuInput, down: bool) {
        use MenuInput::*;
        match input {
            Back | Exit if down => self.close = true,
            Apply => {
                if down && !self.held {
                    self.press_start = Some(Instant::now());
                    self.activate(self.focus);
                } else if !down && self.held {
                    self.released = Some((self.focus, Instant::now()));
                }
                self.held = down;
            },
            Up | Down | Left | Right if down => {
                let i = ACTIONS.iter().position(|a| *a == self.focus).unwrap();
                let step = if matches!(input, Up | Left) {
                    ACTIONS.len() - 1
                } else {
                    1
                };
                self.select(ACTIONS[(i + step) % ACTIONS.len()]);
            },
            _ => {},
        }
    }

    fn key(&mut self, code: KeyCode, down: bool) {
        use KeyCode::*;
        let input = match code {
            Tab | Right | Down => MenuInput::Down,
            Up | Left => MenuInput::Up,
            Enter | Space => MenuInput::Apply,
            Escape => MenuInput::Back,
            _ => return,
        };
        self.input(input, down);
    }

    fn pointer(&mut self, event: mouse::Event, hit: Option<Action>) {
        use mouse::{Button::Left, Event::*};
        if let Some(action) = hit {
            self.select(action);
        }
        match event {
            ButtonPressed(Left) => {
                self.pressed = hit;
                self.press_start = Some(Instant::now());
            },
            ButtonReleased(Left) => {
                if let Some(action) = self.pressed.take()
                    && Some(action) == hit
                {
                    self.activate(action);
                }
            },
            _ => {},
        }
    }
}
