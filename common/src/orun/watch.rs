//! Read-only, shared observations. The signal cannot authorize a work order.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(usize)]
pub enum Cause {
    Ridge,
    Wash,
    Bank,
    Bed,
    Hood,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub cause: Cause,
    /// Monotonic within one home, including multiple events at one edit.
    pub number: u64,
    pub revision: i64,
    pub opened_ms: i64,
    pub initial: u8,
    pub remaining: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recovery {
    pub notice: Notice,
    pub revision: i64,
    pub observed_ms: i64,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Watch {
    pub current: Option<Notice>,
    pub last: Option<Recovery>,
}
