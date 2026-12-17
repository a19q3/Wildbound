//! Shared colours and readings for the journal (Iced) and the world HUD
//! (Conrod).
pub(crate) const INK: [u8; 3] = [0x20, 0x34, 0x39];
pub(crate) const PAPER: [u8; 3] = [0xf3, 0xe9, 0xce];
pub(crate) const FLOW: [u8; 3] = [0x63, 0xe1, 0xdb];

#[derive(Debug, PartialEq)]
pub(crate) struct LiquidGauge {
    pub value: i16,
    pub capacity: i16,
}

impl LiquidGauge {
    pub fn new(value: i16, capacity: i16) -> Self {
        let capacity = capacity.max(0);
        Self {
            value: value.clamp(0, capacity),
            capacity,
        }
    }

    pub fn fraction(&self) -> f32 { f32::from(self.value) / f32::from(self.capacity.max(1)) }
}
