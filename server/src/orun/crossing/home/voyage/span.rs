use super::*;
use common::orun::{
    Outcome::*,
    work::{
        Edit,
        Tile::*,
        plan::{Request as Drawing, Site as Pivot, Span},
    },
};
use voyage::Crossing;

fn edit(
    db: &mut Ledger,
    s: &mut Snapshot,
    host: Uuid,
    intent: Intent,
    expected: orun::Outcome,
) -> Result<()> {
    let (next, receipt) = db.execute(
        host,
        s.epoch,
        Command {
            id: Uuid::new_v4(),
            expected: s.revision,
            intent,
        },
        None,
    )?;
    assert_eq!(receipt.outcome, expected, "{intent:?}");
    *s = next;
    Ok(())
}

fn save(db: &mut Ledger, s: &mut Snapshot, host: Uuid, source: Span) -> Result<()> {
    let site = Pivot {
        anchor: orun::world(Vec2::new(124, 386)).with_z(orun::SEA + 24),
        turn: 1,
    };
    edit(
        db,
        s,
        host,
        Intent::Drawing(Drawing::Span {
            site,
            design: source,
        }),
        PlanPinned,
    )?;
    edit(db, s, host, Intent::Drawing(Drawing::Lift), PlanLifted)
}

/// Grow, harvest and split real timber. The nine-cell drawing costs too
/// much to ship at full length. Only the copy is cut to the five-cell site.
pub(super) fn supply(
    db: &mut Ledger,
    s: &mut Snapshot,
    host: Uuid,
    at: Instant,
) -> Result<Crossing> {
    let work = |y, tile| {
        Intent::Work(Edit {
            pos: orun::world(Vec2::new(124, y)).with_z(orun::SEA + 24),
            tile,
        })
    };
    let plant = work(384, Coppice);
    let saw = work(387, SplitBlock);
    edit(db, s, host, plant, Built)?;
    edit(db, s, host, saw, Built)?;
    for i in 1..=2 {
        db.heartbeat_at(true, 3 + i, at + Duration::from_secs(46 * i as u64))?;
        edit(db, s, host, plant, HarvestLogs)?;
    }
    for i in 1..=4 {
        edit(db, s, host, saw, Sawing)?;
        db.heartbeat_at(true, 5 + i, at + Duration::from_secs(92 + 31 * i as u64))?;
        edit(db, s, host, saw, BoardsReady)?;
    }
    for y in [384, 387] {
        edit(db, s, host, work(y, Cut), Reclaimed)?;
    }
    assert_eq!((s.fill, s.logs, s.joinery.boards), (3, 1, Some(8)));
    let source = Span {
        length: 9,
        rise: 0,
        spacing: 2,
        footings: false,
    };
    save(db, s, host, source)?;
    let c = Crossing {
        author: host,
        source,
        length: 5,
    };
    let l = c.layout().unwrap();
    assert_eq!((l.legs, l.bill.fill, l.bill.boards), (1, 2, 7));
    Ok(c)
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn four_passengers_share_a_workshop_span_across_both_delta_chunks() -> Result<()> {
    socket_trial(4, None, true)
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn a_cut_copy_and_ballast_survive_one_return_only() -> Result<()> {
    for end in [Site::Installed, Site::Empty, Site::Salvaged] {
        let mut h = Home::new()?;
        let people = [h.admin, h.guest];
        let (mut db, mut s, _) = stable::founder(&mut h)?;
        let at = second_contact(&mut db, &mut s, h.admin)?;
        let c = supply(&mut db, &mut s, h.admin, at)?;
        let drawing = s.joinery.drawing;
        let at = at + Duration::from_secs(216);
        assert!(op(&mut db, &mut s, &people, h.admin, at, Open)?);
        for actor in people {
            assert!(op(&mut db, &mut s, &people, actor, at, Pack(Kit::Pot))?);
        }
        assert!(!op(&mut db, &mut s, &people, h.guest, at, LoadSpan(c))?);
        for bad in [
            Crossing {
                author: h.guest,
                ..c
            },
            Crossing { length: 9, ..c },
            Crossing { length: 2, ..c },
        ] {
            assert!(!op(&mut db, &mut s, &people, h.admin, at, LoadSpan(bad))?);
        }
        assert!(op(&mut db, &mut s, &people, h.admin, at, LoadSpan(c))?);
        assert!(!op(&mut db, &mut s, &people, h.admin, at, LoadDeck(true))?);
        save(&mut db, &mut s, h.admin, Span::default())?;
        assert!(!op(&mut db, &mut s, &people, h.admin, at, Depart)?);
        assert!(op(&mut db, &mut s, &people, h.admin, at, LoadDeck(false))?);
        save(&mut db, &mut s, h.admin, c.source)?;
        assert!(op(&mut db, &mut s, &people, h.admin, at, LoadSpan(c))?);
        db.interrupt_settlement = true;
        assert!(op(&mut db, &mut s, &people, h.admin, at, Depart).is_err());
        assert_eq!(db.resumed_garden()?.0.joinery.boards, Some(8));
        assert!(op(&mut db, &mut s, &people, h.admin, at, Depart)?);
        assert_eq!((s.fill, s.logs, s.joinery.boards), (0, 1, Some(1)));
        if end != Site::Empty {
            assert!(op(&mut db, &mut s, &people, h.guest, at, FitDeck(true))?);
            assert_eq!(db.chart.installed_span(), Some(c));
        }
        let chart = db.chart.clone();
        db.close(10)?;
        drop(db);
        let (mut db, mut s) = resume(&mut h)?;
        assert_eq!(db.chart, chart);
        let at = Instant::now();
        if end == Site::Salvaged {
            db.interrupt_settlement = true;
            assert!(op(&mut db, &mut s, &people, h.guest, at, FitDeck(false)).is_err());
            assert!(op(&mut db, &mut s, &people, h.admin, at, FitDeck(false))?);
            assert!(!op(&mut db, &mut s, &people, h.guest, at, FitDeck(true))?);
        }
        assert_eq!(db.chart.site, end);
        db.interrupt_settlement = true;
        assert!(op(&mut db, &mut s, &people, h.admin, at, Return).is_err());
        assert_eq!(db.resumed_garden()?.0.joinery.boards, Some(1));
        assert!(op(&mut db, &mut s, &people, h.admin, at, Return)?);
        assert!(!op(&mut db, &mut s, &people, h.admin, at, Return)?);
        db.close(2)?;
        drop(db);
        let (mut db, s) = resume(&mut h)?;
        assert_eq!(s.joinery.drawing, drawing);
        assert!(db.chart.installed_span().is_none());
        let balance = if end == Site::Installed {
            (0, Some(1))
        } else {
            (2, Some(8))
        };
        assert_eq!((s.fill, s.joinery.boards), balance);
        assert_eq!(s.logs, 1);
        db.close(3)?;
    }
    Ok(())
}
