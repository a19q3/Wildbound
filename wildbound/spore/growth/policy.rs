//! Wildbound progression v1. The adapter checks the before root, revision,
//! issuer receipt and history. No account data belongs to a transferable skill.
use morph_script_common::rna::{
    Checkpoint, Event, Hash, Policy, Result, RnaArgs, RnaError, state_root,
};

pub struct Rules<const KIND: u8>;

impl<const KIND: u8> Rules<KIND> {
    // Version, class, proficiency, stamina, completed jobs (u32 LE).
    pub const INITIAL: [u8; 8] = [1, KIND, 0, 80, 0, 0, 0, 0];

    pub fn advance(before: &[u8], action: &[u8]) -> Result<[u8; 8]> {
        let mut next: [u8; 8] = before.try_into().map_err(|_| RnaError::Encoding)?;
        let [1, class, level @ 0..=2, stamina @ 0..=80, a, b, c, d] = next else {
            return Err(RnaError::Encoding);
        };
        if class != KIND {
            return Err(RnaError::Transition);
        }
        let jobs = u32::from_le_bytes([a, b, c, d]);
        let [1, 0..=1, op] = *action else {
            return Err(RnaError::Transition);
        };
        let cost = match (KIND, level, op) {
            (0, 0, 1) => 6, // carry
            (0, 1, 2) => 8, // lift
            (0, 2, 3) => 3, // irrigate
            (1, 0, 1) => 4, // survey
            (1, 1, 2) => 9, // brace
            (1, 2, 3) => 5, // span
            (0 | 1, _, 4) if stamina < 80 => {
                next[3] = (stamina + 10).min(80);
                return Ok(next);
            },
            _ => return Err(RnaError::Transition),
        };
        next[3] = stamina.checked_sub(cost).ok_or(RnaError::Transition)?;
        if op == 3 {
            next[4..].copy_from_slice(
                &jobs
                    .checked_add(1)
                    .ok_or(RnaError::Transition)?
                    .to_le_bytes(),
            );
        } else {
            next[2] += 1;
        }
        Ok(next)
    }
}

impl<const KIND: u8> Policy for Rules<KIND> {
    fn initial(_: &RnaArgs) -> Hash { state_root(&Self::INITIAL) }

    fn validate(_: &RnaArgs, _: Checkpoint, event: Event<'_>) -> Result<()> {
        if Self::advance(event.before, event.action)? != event.after {
            return Err(RnaError::Transition);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skill_order_costs_and_recovery_are_class_specific() {
        type Dew = Rules<0>;
        let mut s = Dew::INITIAL;
        assert!(Rules::<1>::advance(&s, &[1, 0, 1]).is_err());
        assert!(Dew::advance(&s, &[1, 0, 4]).is_err());
        assert!(Dew::advance(&s, &[1, 0, 3]).is_err());
        for op in [1, 2] {
            s = Dew::advance(&s, &[1, 0, op]).unwrap();
        }
        for _ in 0..22 {
            s = Dew::advance(&s, &[1, 1, 3]).unwrap();
        }
        assert_eq!(s[3..5], [0, 22]);
        assert!(Dew::advance(&s, &[1, 1, 3]).is_err());
        for _ in 0..8 {
            s = Dew::advance(&s, &[1, 1, 4]).unwrap();
        }
        assert_eq!(s[2..5], [2, 80, 22]);
        s[4..].fill(255);
        assert!(Dew::advance(&s, &[1, 1, 3]).is_err());
    }
}
