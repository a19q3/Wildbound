//! Local, two-sided exchange of items from the character inventory.
//! Only the server supplies item instances. A request describes a slot and
//! what the sender saw there. No settlement stock or title travels here.
use crate::{
    comp::{
        Item,
        inventory::item::{ItemKind, Quality},
        slot::InvSlotId,
    },
    uid::Uid,
};
use serde::{Deserialize, Serialize};
use std::num::NonZeroU32;

pub const REACH: f32 = 4.0;

pub fn eligible(item: &Item) -> bool {
    item.quality() != Quality::Debug
        && item.slots().is_empty()
        && matches!(
            &*item.kind(),
            ItemKind::Ingredient { .. }
                | ItemKind::Consumable { .. }
                | ItemKind::Armor(_)
                | ItemKind::Tool(_)
                | ItemKind::ModularComponent(_)
                | ItemKind::Glider
                | ItemKind::Lantern(_)
        )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Terms {
    pub slot: InvSlotId,
    pub quantity: NonZeroU32,
    pub stack: u32,
    pub kind: u64,
    pub wear: Option<u32>,
}

impl Terms {
    pub fn new(slot: InvSlotId, item: &Item, quantity: u32) -> Option<Self> {
        if !eligible(item) || quantity > item.amount() {
            return None;
        }
        Some(Self {
            slot,
            quantity: NonZeroU32::new(quantity)?,
            stack: item.amount(),
            kind: item.item_hash(),
            wear: item.durability_lost(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Key {
    pub id: u64,
    pub revision: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Action {
    Join,
    Offer(Terms),
    Confirm,
    Cancel,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Request {
    Invite(Uid),
    Act(Key, Action),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Offer {
    pub terms: Terms,
    pub item: Item,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Trade {
    pub key: Key,
    pub parties: [Uid; 2],
    pub joined: bool,
    pub offers: [Option<Offer>; 2],
    pub confirmed: [bool; 2],
}

impl Trade {
    pub fn ready(&self) -> bool { self.joined && self.offers.iter().all(Option::is_some) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Completed,
    Cancelled,
    Expired,
    Busy,
    Unavailable,
    Changed,
    Full,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Update {
    Open(Box<Trade>),
    Closed(Outcome),
}
