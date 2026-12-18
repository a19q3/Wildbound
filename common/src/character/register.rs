//! The Freeport clerk accepts a small set of choices. Neither the preview nor
//! the request can supply item IDs, attributes, a spawn or an account identity.
use crate::{
    comp::{Inventory, Item, humanoid, inventory::loadout_builder::LoadoutBuilder},
    uuid::Uuid,
};
use serde::{Deserialize, Serialize};
use serde_repr::{Deserialize_repr, Serialize_repr};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize_repr, Deserialize_repr)]
#[repr(u8)]
pub enum Origin {
    Orun = 1,
    Pelagos = 2,
    Mordane = 3,
    Nivora = 4,
    Thess = 5,
    Avarn = 6,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize_repr, Deserialize_repr)]
#[repr(u8)]
pub enum Keepsake {
    Hammer = 1,
    Book = 2,
    Compass = 3,
    Whistle = 4,
    Sword = 5,
    Seed = 6,
}

impl Origin {
    pub const ALL: [Self; 6] = [
        Self::Orun,
        Self::Pelagos,
        Self::Mordane,
        Self::Nivora,
        Self::Thess,
        Self::Avarn,
    ];

    pub fn coat(self) -> &'static str {
        match self {
            Self::Orun => "common.items.keeper.orun",
            Self::Pelagos => "common.items.keeper.pelagos",
            Self::Mordane => "common.items.keeper.mordane",
            Self::Nivora => "common.items.keeper.nivora",
            Self::Thess => "common.items.keeper.thess",
            Self::Avarn => "common.items.keeper.avarn",
        }
    }
}

impl Keepsake {
    pub const ALL: [Self; 6] = [
        Self::Hammer,
        Self::Book,
        Self::Compass,
        Self::Whistle,
        Self::Sword,
        Self::Seed,
    ];

    pub fn item(self) -> &'static str {
        match self {
            Self::Hammer => "common.items.weapons.hammer.starter_hammer",
            Self::Sword => "common.items.weapons.sword_1h.starter",
            Self::Book => "common.items.keeper.book",
            Self::Compass => "common.items.keeper.compass",
            Self::Whistle => "common.items.keeper.whistle",
            Self::Seed => "common.items.keeper.seed",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub origin: Origin,
    pub keepsake: Keepsake,
}

impl Default for Entry {
    fn default() -> Self {
        Self {
            origin: Origin::Orun,
            keepsake: Keepsake::Book,
        }
    }
}

impl Entry {
    /// Practice equipment has no salvage outputs. Consumable stock is issued
    /// separately, inside the same transaction as the first receipt.
    pub fn kit(self) -> Inventory {
        let kit = |id: &str| Some(Item::new_from_asset_expect(id));
        let weapon = matches!(self.keepsake, Keepsake::Sword | Keepsake::Hammer);
        let loadout = LoadoutBuilder::empty()
            .chest(kit(self.origin.coat()))
            .pants(kit("common.items.keeper.trousers"))
            .feet(kit("common.items.keeper.shoes"))
            .lantern(kit("common.items.lantern.black_0"))
            .glider(kit("common.items.keeper.glider"))
            .active_mainhand(weapon.then(|| Item::new_from_asset_expect(self.keepsake.item())))
            .build();
        let mut pack = Inventory::with_loadout_humanoid(loadout);
        if !weapon {
            pack.push(Item::new_from_asset_expect(self.keepsake.item()))
                .expect("space for the keepsake");
        }
        pack
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Application {
    pub request: Uuid,
    pub name: String,
    pub body: humanoid::Body,
    pub entry: Entry,
}

pub fn valid_appearance(mut body: humanoid::Body) -> bool {
    let sent = body;
    body.validate();
    body == sent
}

pub fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name == name.trim()
        && super::verify_character_name(name)
        && !name.chars().any(char::is_control)
}

impl Application {
    pub fn valid(&self) -> bool {
        !self.request.is_nil()
            && self.body.species == humanoid::Species::Human
            && valid_appearance(self.body)
            && valid_name(&self.name)
    }
}

/// The receipt belongs to the selected keeper. It cannot grant inventory.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Stamp {
    pub request: Uuid,
    pub entry: Entry,
    pub starter: bool,
}
