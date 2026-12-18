//! Present one measured problem at a time. These readings are differences
//! from the recovery threshold. No timer here drives simulation or stock.
use common::orun::watch::{Cause, Notice, Recovery, Watch};
use serde::{Deserialize, Serialize};

const ORDER: [Cause; 5] = [
    Cause::Ridge,
    Cause::Wash,
    Cause::Bank,
    Cause::Bed,
    Cause::Hood,
];
const REPEAT_MS: i64 = 60_000;

#[derive(Default, Clone, Copy, Debug)]
pub struct Readings {
    pub ridge: bool,
    pub missing_wash: u8,
    pub displaced: u8,
    pub dry_rows: u8,
    pub shaded_bell: bool,
}

impl Readings {
    fn level(self, cause: Cause) -> u8 {
        match cause {
            Cause::Ridge => self.ridge.into(),
            Cause::Wash => self.missing_wash,
            Cause::Bank => self.displaced,
            Cause::Bed => self.dry_rows,
            Cause::Hood => self.shaded_bell.into(),
        }
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Director {
    pub watch: Watch,
    quiet_until: [i64; ORDER.len()],
}

impl Director {
    pub fn observe(&mut self, ms: i64, revision: i64, sample: Readings) {
        if let Some(n) = &mut self.watch.current {
            n.remaining = sample.level(n.cause);
            if n.remaining != 0 {
                return;
            }
            self.quiet_until[n.cause as usize] = ms.saturating_add(REPEAT_MS);
            self.watch.last = Some(Recovery {
                notice: *n,
                revision,
                observed_ms: ms,
            });
            self.watch.current = None;
        }
        for cause in ORDER {
            let remaining = sample.level(cause);
            if remaining == 0 || ms < self.quiet_until[cause as usize] {
                continue;
            }
            self.watch.current = Some(Notice {
                cause,
                number: self
                    .watch
                    .last
                    .map_or(1, |r| r.notice.number.saturating_add(1)),
                revision,
                opened_ms: ms,
                initial: remaining,
                remaining,
            });
            break;
        }
    }
}

#[test]
fn a_second_problem_waits_for_recovery_and_quiet_is_per_cause() {
    let mut d = Director::default();
    let mut r = Readings {
        dry_rows: 2,
        shaded_bell: true,
        ..Default::default()
    };
    d.observe(100, 8, r);
    assert_eq!(d.watch.current.unwrap().cause, Cause::Bed);
    r.dry_rows = 1;
    r.ridge = true;
    d.observe(500, 9, r);
    let n = d.watch.current.unwrap();
    assert_eq!((n.initial, n.remaining, n.number, n.revision), (2, 1, 1, 8));
    r.dry_rows = 0;
    d.observe(1000, 10, r);
    assert_eq!(d.watch.last.unwrap().revision, 10);
    assert_eq!(d.watch.current.unwrap().cause, Cause::Ridge);
    let mut d: Director = rmp_serde::from_slice(&rmp_serde::to_vec_named(&d).unwrap()).unwrap();
    r.dry_rows = 2;
    r.ridge = false;
    d.observe(1050, 11, r);
    assert_eq!(d.watch.current.unwrap().cause, Cause::Hood);
    r.shaded_bell = false;
    d.observe(1100, 12, r);
    assert!(d.watch.current.is_none());
    d.observe(1000 + REPEAT_MS - 1, 12, r);
    assert!(d.watch.current.is_none());
    d.observe(1000 + REPEAT_MS, 12, r);
    assert_eq!(d.watch.current.unwrap().number, 4);
    d.observe(1000 + REPEAT_MS * 3, 12, Readings::default());
    assert!(d.watch.current.is_none());
    assert_eq!(d.watch.last.unwrap().notice.initial, 2);
}
