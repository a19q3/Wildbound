//! Offline inspection of the actual local terrain. Use the Voxygen chunk
//! mesher, its light map, materials and water pass, with no player or room.
mod exchange;
mod firstlight;
mod foundry;
mod pollen;
mod spring;
mod wild;
mod wing;
use super::*;
use crate::{
    mesh::terrain::generate_mesh,
    render::{CullingMode, TerrainLocals, pipelines::AtlasData},
    scene::terrain::BlocksOfInterest,
};
use common::{
    orun::gallery,
    terrain::{CoordinateConversions, MapSizeLg, TerrainChunk, TerrainGrid},
    vol::SampleVol,
};
use world::orun::{self as district, Overlay};

#[test]
#[ignore = "requires Vulkan and ORUN_VAULT_DIR"]
fn photograph_sunvault() {
    let output = std::env::var_os("ORUN_VAULT_DIR").unwrap();
    let focus = common::orun::feet(common::orun::vault::HOLLOW).floor();
    let key = focus.xy().as_::<i32>().wpos_to_cpos();
    let eye = Vec3::new(0.5, 0.5, 22.);
    study(Path::new(&output), key, focus, &[
        ("01-gate", 0, false, Vec3::new(0.5, -37., 1.7), Vec3::new(0.5, 0., 12.), None),
        ("02-hammer", 0, false, Vec3::new(-1.5, -14., 1.7), Vec3::new(2.5, 0., 7.), None),
        ("03-brow", 0, false, Vec3::new(0.5, -2., 43.8), Vec3::new(-12., -34., 21.), None),
        ("04-ring", 0, false, Vec3::new(0.5, -14., 1.7), eye, None),
        ("05-ribs", 0, false, Vec3::new(-51., -58., 54.), Vec3::new(0., 0., 14.), None),
        ("06-tracks", 0, false, Vec3::new(-1., 21., 3.2), Vec3::new(0.5, 30., 0.), None),
        ("07-approach", 0, false, Vec3::new(-13., -52., 4.6), Vec3::new(0., 0., 17.), None),
    ], Subjects { panorama: true, ..Default::default() });
}

#[test]
#[ignore = "requires an X11 Vulkan display and ORUN_GALLERY_DIR"]
fn photograph_cut() {
    let output = std::env::var_os("ORUN_GALLERY_DIR").unwrap();
    let focus = gallery::cell(5).unwrap().as_::<f32>() + Vec3::unit_z();
    let front = Vec3::new(8.35, -0.24, 1.56);
    let center = Vec3::new(0.5, 0.5, 0.83);
    let roof = Vec3::new(10., -7., 16.);
    let overlook = Vec3::new(0., 1., 1.);
    let pocket = Vec3::new(1.60, 0.48, 0.80);
    let water = Vec3::new(1., 3., -1.25);
    let lane = (4..8)
        .chain(16..20)
        .chain(28..32)
        .fold(0, |mask, i| mask | (1u64 << i));
    let widened = lane | (lane >> 4);
    let key = gallery::key();
    capture(Path::new(&output), key, focus, &[
        ("01-wall", 0, false, front, center, None),
        ("02-passage", lane, false, front, center, None),
        ("03-roof", widened, false, roof, overlook, None),
        ("04-wash", widened, false, pocket, water, None),
        ("05-drained", widened, true, pocket, water, None),
        ("06-backfill", 0, false, front, center, None),
    ]);
}

#[test]
#[ignore = "requires an X11 Vulkan display and ORUN_PLATE_DIR"]
fn photograph_plate() {
    use common_net::msg::orun::pump::Plate;
    let output = std::env::var_os("ORUN_PLATE_DIR").unwrap();
    let focus = common::orun::world(Vec2::new(109, 391))
        .as_::<f32>()
        .with_z((common::orun::SEA + 24) as f32);
    let (outside, groove) = (Vec3::new(7.3, -4.7, 5.7), Vec3::new(0.5, 0.9, 0.4));
    let (inside, tank) = (Vec3::new(-2.8, -5.8, 3.5), Vec3::new(-6.3, -3.2, -0.2));
    let show = |plate| Some(Pulse { plate, ..Pulse::default() });
    let dry = show(Plate::default());
    let full = show(Plate {
        full: true,
        braced: false,
    });
    let shared = show(Plate {
        full: true,
        braced: true,
    });
    capture(Path::new(&output), world::orun_plate::key(), focus, &[
        ("01-level", 0, false, outside, groove, dry),
        ("02-overflow", 0, false, outside, groove, full),
        ("03-supported", 0, false, outside, groove, shared),
        ("04-empty", 0, false, inside, tank, dry),
        ("05-full", 0, false, inside, tank, full),
        ("06-braced", 0, false, inside, tank, shared),
    ]);
}

type QuayDeck = (Vec3<f32>, common::comp::ship::figuredata::VoxelCollider);
type RefugeReading = (Pulse, Vec<(Vec3<i32>, common::terrain::Block)>, Vec<QuayDeck>);

// Draw the synced volumes from the server capture with the terrain-figure
// mesher. Copying them into the chunk would round off the fractional steps.
fn tread(r: &mut Renderer, (pos, volume): &QuayDeck) -> (
    crate::scene::figure::FigureModelEntry<1>, crate::render::pipelines::figure::BoundLocals,
) {
    use crate::{
        mesh::segment::generate_mesh_base_vol_terrain,
        render::{FigureBoneData, FigureLocals, FigureModel, Mesh, TerrainVertex},
        scene::figure::FigureAtlas,
    };
    let mut greedy = FigureModel::make_greedy();
    let mut mesh = Mesh::<TerrainVertex>::new();
    let (_, _, _, bounds) = generate_mesh_base_vol_terrain(
        volume.volume(), (&mut greedy, &mut mesh, volume.translation, Vec3::one(), 0),
    );
    let (texture, extent) = greedy.finalize();
    let end = mesh.vertices().len() as u32;
    let model = FigureAtlas::new(r).create_figure(r, texture, extent, (mesh, bounds), [0..end]);
    let locals = r.create_figure_bound_locals(
        &[FigureLocals::new(Mat4::identity(), Rgb::one(), *pos, Vec2::zero(),
            false, 1., (Vec3::zero(), 0.))],
        &[FigureBoneData::new(Mat4::identity(), Mat4::identity()); 16],
    );
    (model, locals)
}

#[test]
#[ignore = "requires Vulkan and ORUN_REFUGE_DIR from the two-resident crossing"]
fn photograph_refuge() {
    use common_net::msg::orun::voyage::refuge::{Signal, landing};
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_REFUGE_DIR").unwrap());
    let names = ["01-return", "02-lower", "03-braced", "04-sill", "05-crest"];
    let refuge = names.map(|name| {
        ron::from_str::<RefugeReading>(&fs::read_to_string(dir.join(format!("{name}.ron"))).unwrap()).unwrap()
    });
    assert_eq!(refuge.each_ref().map(|(p, _, _)| p.refuge().unwrap()),
        [Signal::High, Signal::Low, Signal::High, Signal::High, Signal::High]);
    for i in [3, 4] { assert_eq!(refuge[i].2.len(), 3); }
    assert!((refuge[4].2[0].0.z - refuge[3].2[0].0.z - 1.96).abs() < 0.01);
    assert_eq!(refuge[0].1, refuge[2].1);
    let eye = Vec3::new(10.4, -2.7, -1.3);
    let look = Vec3::new(0.4, 0., 0.9);
    let views = names.map(|name| {
        if matches!(name, "04-sill" | "05-crest") {
            (name, 0, false, Vec3::new(9.5, -9.5, 6.7), Vec3::new(5.3, -1.3, -1.9), None)
        } else {
            (name, 0, false, eye, look, None)
        }
    });
    study(&dir, landing().xy().as_::<i32>().wpos_to_cpos(), landing(), &views,
        Subjects { refuge: &refuge, ..Default::default() });
    let [first, low, restored, sill, crest] = names.map(|name| {
        image::open(dir.join(format!("{name}.png"))).unwrap().into_rgb8()
    });
    let changed = |frame: &image::RgbImage| {
        assert_eq!(first.dimensions(), frame.dimensions());
        first.pixels().zip(frame.pixels()).filter(|(a,b)| a != b).count()
    };
    let lifted = sill.pixels().zip(crest.pixels()).filter(|(a,b)| a != b).count();
    println!("Contact changed {lifted} pixels");
    assert!(lifted > 1000);
    let change = changed(&low);
    let drift = changed(&restored);
    println!("Lower rail changed {change} pixels, return to upper rail changed {drift}");
    assert!(change > 200 && drift < change / 10);
    // Sample the two lantern faces in this fixed 4:3 view. Spill on the
    // nearby roof alone must not pass when a post is hidden.
    for (x, y) in [(51, 31), (69, 34)] {
        let contrast = |frame: &image::RgbImage| {
            let x = frame.width() * x / 100;
            let y = frame.height() * y / 100;
            let [red, _, blue] = frame.get_pixel(x, y).0;
            i32::from(blue) - i32::from(red)
        };
        assert!(contrast(&first) > 15 && contrast(&low) < -15 && contrast(&restored) > 15);
    }
}

#[test]
#[ignore = "requires Vulkan and ORUN_BANK_DIR"]
fn photograph_farm_bank() {
    use common::orun;
    use common_net::msg::orun::pump::{Joint, RiverSaw};
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_BANK_DIR").unwrap());
    let farm = orun::world(Vec2::new(124, 386)).with_z(orun::SEA + 24);
    let focus = farm.as_::<f32>();
    let eye = Vec3::new(5.5, -8., 6.8);
    let view = |name, outfall, rinsed| {
        let saw = RiverSaw { hand: None, pos: farm + Vec3::unit_y(), outfall, end: None, caravan: None, road: None, notice: None };
        let pulse = Pulse {
            river_saw: Some(saw),
            joint: Joint { rinsed, ..Default::default() },
            ..Default::default()
        };
        (name, 0, false, eye, Vec3::zero(), Some(pulse))
    };
    let views = [
        view("dry", farm, false),
        view("wet", farm, true),
        view("outside", farm + Vec3::unit_x() * 128, true),
    ];
    capture(&dir, farm.xy().wpos_to_cpos(), focus, &views);
    let read = |name| image::open(dir.join(format!("{name}.png"))).unwrap().into_rgb8();
    let dry = read("dry");
    let changed = |name| {
        let other = read(name);
        assert_eq!(dry.dimensions(), other.dimensions());
        dry.pixels().zip(other.pixels()).filter(|(a,b)| a != b).count()
    };
    let bank = changed("wet");
    let control = changed("outside");
    println!("Farm terrace changed {bank} pixels, distant control changed {control}");
    assert!(bank > dry.len()/300 && control < bank/10);
}

type View<'a> = (
    &'a str,
    u64,
    bool,
    Vec3<f32>,
    Vec3<f32>,
    Option<Pulse>,
);
#[test]
#[ignore = "requires Vulkan and ORUN_NELL_DIR"]
fn photograph_answer() {
    use crate::scene::dewgullet::coast;
    let dir = std::env::var_os("ORUN_NELL_DIR").unwrap();
    let focus = common_net::msg::orun::pump::ring();
    let eye = Vec3::new(0.,0.,1.68);
    let look = coast::anchor() + Vec3::unit_z()*182. - focus;
    use common_net::msg::orun::pump::survey::{Survey, WATCH};
    let views = ["01-sleep", "02-hear", "03-answer", "13-east", "14-west"].map(|name| (name,0,false,eye,look,None));
    let heard = Pulse { irrigated:true, notes:1, sight:Some(1),
        survey: Survey { answer_ms:Some(0), ..Default::default() }, ..Default::default() };
    study(Path::new(&dir),focus.xy().as_::<i32>().wpos_to_cpos(),focus,&views,
        Subjects {distant:&[heard,Pulse {ms:1400,..heard},Pulse {ms:2700,..heard},Pulse {ms:WATCH,..heard},Pulse {ms:3*WATCH,..heard}],..Default::default()});
}

#[test]
#[ignore = "requires Vulkan and ORUN_NELL_DIR"]
fn photograph_bowl() {
    use crate::scene::dewgullet::wash_bowl;
    use common_net::msg::orun::pump::{Stage::*, RESPONSE_MS};
    let dir = std::env::var_os("ORUN_NELL_DIR").unwrap();
    let dir = Path::new(&dir);
    let record = dir.join("bowl.ron");
    let stages = [Running, Still, Dipped, Open, Echo, Running];
    let states: Vec<Pulse> = if record.exists() {
        ron::from_str(&fs::read_to_string(record).unwrap()).unwrap()
    } else {
        stages.into_iter().zip([0, 150, 250, 750, 1750, 4000])
            .enumerate().map(|(i, (stage, ms))| Pulse {
                stage, ms, since: ms, notes: i32::from(i == 5), ..Default::default()
            }).collect()
    };
    assert!(states.iter().map(|p| p.stage).eq(stages));
    assert_eq!(states[5].notes, states[0].notes + 1);
    let focus = wash_bowl::base();
    let eye = Vec3::new(2.52, -0.57, 1.91);
    let look = Vec3::new(-0.08, 0., 0.61);
    // Between samples the local instrument advances on the same active
    // clock. Hold the valve shut to show the crest before taking a note.
    let rise = states[4].since + RESPONSE_MS;
    let views = [
        ("04-bowl-stop", states[1]),
        ("05-bowl-dip", states[2]),
        ("06-bowl-open", states[3]),
        ("07-bowl-return", Pulse { ms: rise - 1, ..states[4] }),
        ("08-bowl-crest", Pulse { ms: rise + 510, ..states[4] }),
        ("09-bowl-mark", states[5]),
        ("10-bowl-land", Pulse { ms: states[5].since + 950, ..states[5] }),
        ("11-bowl-push", Pulse { ms: states[5].since + 1490, ..states[5] }),
        ("12-bowl-home", Pulse { ms: states[5].since + 2800, ..states[5] }),
    ].map(|(name, p)| (name, 0, false, eye, look, Some(p)));
    capture(dir, focus.xy().as_::<i32>().wpos_to_cpos(), focus, &views);
}

#[test]
#[ignore = "requires Vulkan and ORUN_NELL_DIR"]
fn photograph_step() {
    use common::orun::step::{Direction, Feet, Flow};
    use common_net::msg::orun::pump;
    let output = std::env::var_os("ORUN_NELL_DIR").unwrap();
    let dir = Path::new(&output);
    let mut p = Pulse::default();
    // Founder zero is already on the keeper's roost, so it cannot also
    // appear on the ledge when it comes back for the next splash.
    p.colony.live = 62;
    p.colony.banks[0] = 62;
    p.joint.step.observe(1, 2, true, Feet {
        visitors: true, runner: true, ..Default::default()
    });
    let samples = [2150, 4220, 5090, 6160, 7450, 8320].map(|ms| {
        p.ms = ms;
        p.joint.step.observe(p.beat(), 2, true, Feet {
            paused: (ms == 4220).then_some(Direction::East),
            crossed: (ms == 6160).then_some(Direction::East),
            load: u8::from((4000..6000).contains(&ms)),
            ..Default::default()
        });
        p
    });
    assert_eq!(samples.map(|p| p.door_flow()), [
        Flow::Crest, Flow::Low, Flow::Waiting, Flow::Release, Flow::Low, Flow::Crest,
    ]);
    let views = ["15-step-crest", "16-step-paw", "17-step-wait", "18-step-jet", "19-step-return", "20-step-sip"]
        .into_iter().zip(samples)
        .map(|(name, p)| (name, 0, false, Vec3::new(1.92, -1.03, 1.32), Vec3::new(0., 0., 0.56), Some(p)))
        .collect::<Vec<_>>();
    study(dir, world::orun_plate::key(), pump::doorway(), &views, Subjects { colonies:&samples, ..Default::default() });
}

#[test]
#[ignore = "requires Vulkan and the two-peer return line recording"]
fn photograph_branch() {
    use common::orun::step::branch::State;
    use common_net::msg::orun::pump;
    let output = std::env::var_os("ORUN_NELL_DIR").unwrap();
    let dir = Path::new(&output);
    let frames: Vec<(common::orun::Snapshot, Pulse)> =
        ron::from_str(&fs::read_to_string(dir.join("return.ron")).unwrap()).unwrap();
    assert_eq!(frames.len(), 6);
    for (i, (s, p)) in frames.iter().enumerate() {
        let arrived = i % 3 == 2;
        let b = p.joint.step.branch;
        assert_eq!(b.state, if arrived { State::Received } else { State::Moving });
        assert_eq!(s.jug.watered + s.tank.map_or(0, |t| i16::from(t.water)), i16::from(arrived));
    }
    let tanks = frames.iter().map(|(s,_)| (*s, vec![], None)).collect::<Vec<TankFrame>>();
    let pulses = frames.iter().map(|(_,p)| *p).collect::<Vec<_>>();
    let valve = (Vec3::new(2.22,-1.34,1.66), Vec3::new(0.25,0.12,0.63));
    let cut = (Vec3::new(5.,-6.,5.8), Vec3::new(5.,-0.8,0.1));
    let bed = (Vec3::new(5.55,0.88,4.7), Vec3::new(8.62,-2.2,0.48));
    let turn = (Vec3::new(8.,2.3,3.6), Vec3::new(9.75,-1.1,0.16));
    let header = (Vec3::new(10.2,3.8,4.6), Vec3::new(14.,7.6,0.4));
    let views = [
        ("21-branch-low",valve), ("22-branch-feed",cut), ("23-branch-bed",bed),
        ("24-branch-lift",valve), ("25-branch-turn",turn), ("26-branch-header",header),
    ].into_iter().zip(&frames)
        .map(|((name,(eye,look)),(_,p))| (name,0,true,eye,look,Some(*p))).collect::<Vec<_>>();
    study(dir, world::orun_plate::key(), pump::doorway(), &views, Subjects {
        tanks: &tanks, colonies: &pulses, ..Default::default()
    });
}

fn capture(dir: &Path, key: Vec2<i32>, focus: Vec3<f32>, views: &[View]) {
    study(dir, key, focus, views, Subjects::default());
}

use common_net::msg::orun::{
    dew::{Action, Dew},
    pump::Pulse,
};

#[test]
#[ignore = "requires an X11 Vulkan display and ORUN_ECO_DIR"]
fn photograph_colony() {
    let output = std::env::var_os("ORUN_ECO_DIR").unwrap();
    let dir = Path::new(&output);
    let samples: Vec<Pulse> =
        ron::from_str(&fs::read_to_string(dir.join("samples.ron")).unwrap()).unwrap();
    assert_eq!(samples.len(), 4);
    assert_eq!(samples[1].colony.banks[1].count_ones(), 6);
    assert_eq!(samples[3].colony.banks[0].count_ones(), 6);
    let origin = common::orun::feet(Vec3::new(109, 395, 24)).map(f32::floor);
    let views = ["01-inside", "02-south", "03-moving", "04-return"]
        .into_iter()
        .zip(&samples)
        .enumerate()
        .map(|(i, (name, pulse))| {
            let (eye, at) = if i == 0 || i == 3 {
                (Vec3::new(-3.5, -1.7, 2.55), Vec3::new(-3.5, 1.8, 0.32))
            } else {
                (Vec3::new(1.1, -2.6, 2.38), Vec3::new(0.1, 1., 0.45))
            };
            (name, 0, false, eye, at, Some(*pulse))
        })
        .collect::<Vec<_>>();
    study(dir, world::orun_plate::key(), origin, &views, Subjects { colonies: &samples, ..Default::default() });
}

#[test]
#[ignore = "requires an X11 Vulkan display and ORUN_DEW_DIR"]
fn photograph_dewgullet() {
    use Action::*;
    let output = std::env::var_os("ORUN_DEW_DIR").unwrap();
    let focus = common::orun::world(Vec2::new(113, 398))
        .as_::<f32>()
        .with_z((common::orun::SEA + 24) as f32);
    let eye = Vec3::new(1.8, 2.05, 1.28);
    let centre = Vec3::new(0.5, 0.5, 0.72);
    let poses = [
        ("01-study32", 32, Haul, 2, false),
        ("02-study48", 48, Haul, 2, false),
        ("03-spill", 48, Sulk, 1, false),
        ("04-offer", 48, Offer, 0, false),
        ("05-drink", 48, Drink, 0, false),
        ("06-sleep", 48, Home, 0, true),
        ("07-pour", 48, Pour, 2, false),
    ];
    let mut views = poses
        .map(|(name, ..)| (name, 0, false, eye, centre, None))
        .to_vec();
    let mut animals = poses
        .map(|(_, grid, action, pouch, sleeping)| {
            let animal = Dew {
                individual: common::uuid::Uuid::nil(),
                species: if grid == 32 {
                    "fixture:reed"
                } else {
                    common_net::msg::orun::species::DEWGULLET
                }
                .parse()
                .unwrap(),
                pos: focus + Vec3::new(0.5, 0.5, 0.),
                yaw: 0.,
                action,
                pouch,
                sleeping,
                owner: None,
                working: false,
                deliveries: 0,
                spills: 0,
                sequence: 0,
                dry_in: 0,
                cistern: None,
                crust: false,
                family: None,
                route_blocked: false,
                service: None,
            };
            StudyFrame {
                edits: vec![],
                animal,
                focus,
                ground: Overlay::default(),
                hour: 11. * 3600.,
            }
        })
        .to_vec();

    let output = Path::new(&output);
    let path = output.join("journey.ron");
    let records: Vec<(i32, f64, Dew, common::orun::Snapshot)> =
        ron::from_str(&fs::read_to_string(path).expect("run ./wildbound/play dew")).unwrap();
    let arch = Vec3::new(-0.82, -2.35, 1.29);
    let garden = Vec3::new(-1.35, -3.20, 2.9);
    let cameras = [
        ("08-pool", Vec3::new(2., -2.4, 1.8)),
        ("09-bare", arch),
        ("10-tread", arch),
        ("11-dry", garden),
        ("12-watered", garden),
        ("13-dusk", Vec3::new(-1.65, -2.25, 1.35)),
        ("14-empty", Vec3::new(4., -6., 7.)),
        ("15-full", Vec3::new(4., -6., 7.)),
        ("16-release", Vec3::new(4., -6., 7.)),
    ];
    assert_eq!(records.len(), cameras.len());
    for ((name, eye), (tick, hour, animal, state)) in cameras.into_iter().zip(records) {
        // Keep the two B and two A cameras registered to the ground.
        let anchor = match name {
            "09-bare" | "10-tread" => common::orun::feet(common::orun::PLANK) + Vec3::new(-0.5,0.,0.86),
            "11-dry" | "12-watered" => common::orun::feet(Vec3::new(115, 398, 24)),
            "14-empty" | "15-full" | "16-release" => common::orun::feet(Vec3::new(117, 401, 24)),
            _ => animal.pos,
        };
        let focus = anchor.map(f32::floor);
        let center = anchor - focus;
        let ground = Overlay {
            felled: state.felled,
            planked: state.planked,
            jug: state.jug,
            diverted: state.diverted,
            ..Default::default()
        };
        println!(
            "{name} t={}s {:?} pouch={} rows={}",
            tick as f32 / 30.,
            animal.action,
            animal.pouch,
            state.jug.watered
        );
        views.push((
            name,
            0,
            state.diverted,
            center + eye,
            center + Vec3::unit_z() * 0.85,
            None,
        ));
        animals.push(StudyFrame {
            edits: vec![],
            animal,
            focus,
            ground,
            hour,
        });
    }
    study(
        output,
        world::orun_plate::key(),
        focus,
        &views,
        Subjects { animals: &animals, ..Default::default() });
}

#[derive(Clone)]
struct StudyFrame {
    edits: Vec<common::orun::work::Edit>,
    animal: Dew,
    focus: Vec3<f32>,
    ground: Overlay,
    hour: f64,
}

type WorkStep = (common::orun::work::Edit, common::orun::Outcome);

#[test]
#[ignore = "requires an X11 Vulkan display and a completed Orun work trace"]
fn photograph_work() {
    use common::orun::{Outcome, work::Tile};
    let output = std::env::var_os("ORUN_WORK_DIR").unwrap();
    let dir = Path::new(&output);
    let steps: Vec<WorkStep> =
        ron::from_str(&fs::read_to_string(dir.join("chalk.ron")).unwrap()).unwrap();
    assert_eq!(steps.len(), 9);
    assert_eq!(steps[5].0.tile, Tile::Deck);
    assert_eq!(steps[6].1, Outcome::Bearing);
    let origin = steps[0].0.pos + Vec3::unit_z();
    let views = [
        "01-dig", "02-fill", "03-reclaim", "04-seam", "05-footing",
        "06-deck", "07-bearing", "08-remove", "09-recover", "10-cleared",
    ].map(|name| (name, 0, false, Vec3::new(-2.75, -1.85, 3.85),
        Vec3::new(0.5, -0.36, 0.30), None));
    study(dir, origin.xy().wpos_to_cpos(), origin.as_(), &views, Subjects { work: &steps, ..Default::default() });
}

#[test]
#[ignore = "requires Vulkan and the missing shift ledger run"]
fn photograph_mist() {
    use common_net::msg::orun::{mist::Site, nursery::garden, spring::bank};
    let output = std::env::var_os("ORUN_MIST_DIR").unwrap();
    let dir = Path::new(&output);
    let lane: Vec<Dew> = ron::from_str(&fs::read_to_string(dir.join("lane.ron")).unwrap()).unwrap();
    assert_eq!(lane.len(), 6);
    assert!(
        lane.iter()
            .all(|d| d.family.is_some_and(|f| f.valid_for(d)))
    );
    assert!(lane[5].family.unwrap().lane.ripe);
    let mut views = Vec::new();
    let mut frames = Vec::new();
    let bed = garden() + Vec3::unit_z() * 0.62;
    let lamp = garden() + Vec3::new(1.82, -1., 1.45);
    for (name, i, look, eye) in [
        (
            "01-pool",
            0,
            Site::Pool.feet(),
            Vec3::new(-0.51, -1.43, 1.67),
        ),
        (
            "02-saddle",
            0,
            Site::Saddle.feet(),
            Vec3::new(1.07, -1.28, 1.42),
        ),
        ("03-light", 0, lamp, Vec3::new(1.91, 0.68, 0.5)),
        ("03-screen", 1, lamp, Vec3::new(1.91, 0.68, 0.5)),
        (
            "03-shade",
            1,
            garden() + Vec3::new(-0.44, -1.65, 2.45),
            Vec3::new(-3.64, -3.41, 2.85),
        ),
        (
            "04-drink",
            2,
            bank() + Vec3::unit_z() * 0.43,
            Vec3::new(-1.28, -1.84, 0.97),
        ),
        (
            "05-haul",
            3,
            lane[3].family.unwrap().lane.pose().0 + Vec3::unit_z() * 0.61,
            Vec3::new(-1.37, 1.53, 0.77),
        ),
        (
            "06-pour",
            4,
            bed + Vec3::new(-0.07, 0.63, -0.09),
            Vec3::new(-1.99, 0.85, 0.86),
        ),
        (
            "07-fruit",
            5,
            bed + Vec3::new(-0.08, 1.13, -0.11),
            Vec3::new(-1.45, 0.76, 0.54),
        ),
    ] {
        let focus = look.floor();
        let center = look - focus;
        views.push((name, 0, false, center + eye, center, None));
        frames.push(StudyFrame {
            edits: vec![],
            animal: lane[i],
            focus,
            ground: Overlay::default(),
            hour: if i < 2 { 11. } else { 5.8 } * 3600.,
        });
    }
    study(
        dir,
        world::orun_nursery::garden_key(),
        garden(),
        &views,
        Subjects {
            animals: &frames,
            ..Default::default()
        },
    );
}

#[test]
#[ignore = "requires Vulkan and a completed PostgreSQL incubation"]
fn photograph_nursery() {
    use common_net::msg::orun::nursery::garden;
    let output = std::env::var_os("ORUN_NURSERY_DIR").unwrap();
    let dir = Path::new(&output);
    let family: Vec<Dew> =
        ron::from_str(&fs::read_to_string(dir.join("family.ron")).unwrap()).unwrap();
    assert_eq!(family.len(), 4);
    for d in &family { assert!(d.family.unwrap().valid_for(d)); }
    let full = family[2].family.unwrap().child.unwrap();
    assert_eq!(full.pouch, 2);
    let anchor = family[0].pos + Vec3::new(-0.35, -0.65, 0.);
    let mut views = vec![];
    let mut frames = vec![];
    let home = Vec3::new(-2.75, -0.80, 1.60);
    // Aim from the front quarter even when a resumed step has already
    // rounded the first bend towards the arch.
    let front = Vec3::new(-full.yaw.sin(), full.yaw.cos(), 0.);
    let pool = front * 1.65 + front.cross(Vec3::unit_z()) * 1.35 + Vec3::unit_z() * 0.99;
    for (name, i, pos, eye) in [
        ("01-mist", 0, garden(), Vec3::new(-1.30, -2.05, 1.21)),
        ("02-parents", 0, anchor, home),
        ("03-hatch", 1, anchor, home),
        ("04-drink", 2, full.pos, pool),
        ("05-irrigate", 3, anchor, home),
    ] {
        let focus = pos.map(f32::floor);
        let center = pos - focus;
        views.push((name, 0, false, center + eye, center + Vec3::unit_z() * 0.56, None));
        let mut ground = Overlay { felled: true, planked: true, ..Default::default() };
        if i == 3 { ground.jug.watered = 2; }
        frames.push(StudyFrame { edits: vec![], animal: family[i], focus, ground, hour: 5.99 * 3600. });
    }
    study(dir, world::orun_nursery::bench_key(), anchor, &views, Subjects { animals: &frames, ..Default::default() });
}

#[test]
#[ignore = "requires Vulkan and the two-peer drawing trace"]
fn photograph_drawing() {
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_DRAWING_DIR").unwrap());
    let trace: WorkshopTrace = ron::from_str(&fs::read_to_string(dir.join("drawing.ron")).unwrap()).unwrap();
    assert_eq!(trace.len(), 5);
    let site = trace[1].0.joinery.drawing.unwrap().pin.unwrap();
    assert_eq!(site.turn, 2);
    let views = ["01-source", "02-outline", "03-resume", "04-seat", "05-built"].map(|name|
        (name, 0, false, Vec3::new(-5.0, -2.7, 4.1), Vec3::new(0.5, 0., 0.7), None));
    study(&dir, site.anchor.xy().wpos_to_cpos(), site.anchor.as_(), &views, Subjects {
        drawing: Some(&trace),
        ..Default::default()
    });
}

#[test]
#[ignore = "requires Vulkan and the two-peer assembly trace"]
fn photograph_assembly() {
    use common::orun::{crew::Pause, work::Tile};
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_ASSEMBLY_DIR").unwrap());
    let trace: WorkshopTrace = ron::from_str(&fs::read_to_string(dir.join("assembly.ron")).unwrap()).unwrap();
    assert_eq!(trace.len(), 6);
    let yard = |i:usize| trace[i].0.yard.unwrap();
    let job = |i:usize| yard(i).job.unwrap();
    assert_eq!(job(0).pause, Some(Pause::Supplies));
    assert_eq!(job(1).assembly.unwrap().load, Some(Tile::Footing));
    assert_eq!(job(2).taps, 2);
    assert_eq!(job(3).assembly.unwrap().load, Some(Tile::Deck));
    assert!(!job(4).carrying && yard(4).feet != yard(4).source);
    assert!(yard(5).job.is_none() && yard(5).feet == yard(5).source);
    let site = trace[0].0.joinery.drawing.unwrap().pin.unwrap();
    let views = ["01-wait", "02-earth", "03-hammer", "04-deck", "05-return", "06-home"].map(|name|
        (name, 0, false, Vec3::new(-3.8, -4.9, 4.7), Vec3::new(-1.0, 1.4, 0.8), None));
    study(&dir, site.anchor.xy().wpos_to_cpos(), site.anchor.as_(), &views, Subjects {
        drawing: Some(&trace),
        ..Default::default()
    });
}

#[test]
#[ignore = "requires Vulkan and the two-peer landing trace"]
fn photograph_landing() {
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_LANDING_DIR").unwrap());
    let trace: WorkshopTrace = ron::from_str(&fs::read_to_string(dir.join("landing.ron")).unwrap()).unwrap();
    let site = trace[0].0.joinery.drawing.unwrap().pin.unwrap();
    assert_eq!(trace.len(), 7);
    for (i, (s, _)) in trace.iter().enumerate() {
        let sheet = s.joinery.drawing.unwrap();
        assert!(sheet.valid());
        assert_eq!(sheet.pin, Some(site));
        assert_eq!(sheet.landing.unwrap().masonry, i >= 5);
    }
    let views = ["landing-01", "landing-02", "landing-step", "landing-03", "landing-04", "landing-05", "landing-06"]
        .map(|name| (name, 0, false, Vec3::new(4.9, 4.9, 4.3), Vec3::new(-0.25, -0.38, 1.12), None));
    study(&dir, site.anchor.xy().wpos_to_cpos(), site.anchor.as_(), &views, Subjects {
        drawing: Some(&trace), ..Default::default()
    });
}

#[test]
#[ignore = "requires Vulkan and the two-peer supply trace"]
fn photograph_supply() {
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_SUPPLY_DIR").unwrap());
    let trace: WorkshopTrace = ron::from_str(&fs::read_to_string(dir.join("supply.ron")).unwrap()).unwrap();
    assert_eq!(trace.len(), 6);
    let site = trace[0].0.joinery.drawing.unwrap().pin.unwrap();
    let job = |i: usize| trace[i].0.yard.unwrap().job.unwrap();
    assert_eq!(job(0).pause, Some(common::orun::crew::Pause::Supplies));
    assert!(!job(1).carrying && job(1).freight.is_some());
    assert!(job(2).carrying && job(2).freight_id() == job(1).freight_id());
    assert_eq!(job(3).taps, 1);
    assert!(job(4).carrying && job(4).freight_id() != job(2).freight_id());
    assert_eq!(job(4).id, job(1).id);
    assert!(trace[5].0.yard.unwrap().job.is_none());
    assert_eq!(trace[5].0.joinery.boards, Some(1));
    let views = ["supply-wait", "supply-out", "supply-return", "supply-fit", "supply-last", "supply-done"]
        .map(|name| (name, 0, false, Vec3::new(-8.0, -2.7, 6.1), Vec3::new(-1.1, 2.5, 0.80), None));
    study(&dir, site.anchor.xy().wpos_to_cpos(), site.anchor.as_(), &views, Subjects {
        drawing: Some(&trace), ..Default::default()
    });
}

#[test]
#[ignore = "requires Vulkan and the two-peer span trace"]
fn photograph_span() {
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_SPAN_DIR").unwrap());
    let trace: WorkshopTrace = ron::from_str(&fs::read_to_string(dir.join("span.ron")).unwrap()).unwrap();
    assert_eq!(trace.len(), 6);
    let site = trace[0].0.joinery.drawing.unwrap().pin.unwrap();
    for (i, (s, _)) in trace.iter().enumerate() {
        let sheet = s.joinery.drawing.unwrap();
        assert_eq!(sheet.pin, Some(site));
        assert_eq!(sheet.span.unwrap().spacing, if i == 0 { 2 } else { 3 });
    }
    let views = ["01-gap", "02-clear", "03-base", "04-bank", "05-floor", "06-cross"].map(|name|
        (name, 0, false, Vec3::new(-6.3, -0.9, 5.3), Vec3::new(0.20, 2.6, 0.85), None));
    study(&dir, site.anchor.xy().wpos_to_cpos(), site.anchor.as_(), &views, Subjects {
        drawing: Some(&trace),
        ..Default::default()
    });
}

type WorkshopTrace = Vec<(common::orun::Snapshot, Vec<common::orun::work::Edit>)>;

#[test]
#[ignore = "requires Vulkan and the two-peer refit trace"]
fn photograph_refit() {
    use common::orun::{self, work::Tile::*};
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_REFIT_DIR").unwrap());
    let trace: WorkshopTrace = ron::from_str(&fs::read_to_string(dir.join("refit.ron")).unwrap()).unwrap();
    assert_eq!(trace.len(), 5);
    let post = orun::world(Vec2::new(124, 384)).with_z(orun::SEA + 25);
    assert_eq!(trace[1], trace[2]);
    for (i, (s, edits)) in trace.iter().enumerate() {
        let at = |offset: i32| edits.iter().find(|e| e.pos == post + Vec3::unit_y() * offset).unwrap().tile;
        assert_eq!(at(0), if matches!(i, 1 | 2) { Pier } else { Post });
        assert_eq!(at(1), Beam);
        assert_eq!(at(2), if i == 4 { Stair } else { Floor });
        assert_eq!(s.joinery.boards, Some(i64::from(matches!(i, 1 | 2))));
        if matches!(i, 1 | 4) { assert_eq!(s.revision, trace[i-1].0.revision + 1); }
    }
    let loads: WorkshopTrace = ron::from_str(&fs::read_to_string(dir.join("salvage.ron")).unwrap()).unwrap();
    let beam = post + Vec3::unit_y();
    let shore = beam - Vec3::unit_z();
    assert_eq!(loads.len(), 6);
    for (i, (s, edits)) in loads.iter().enumerate() {
        let at = |p| edits.iter().find(|e| e.pos == p).map(|e| e.tile).unwrap_or(Cut);
        assert_eq!(at(post), [Pier, Pier, Cut, Pier, Pier, Cut][i]);
        assert_eq!(at(shore), if matches!(i, 1 | 2) { Post } else { Cut });
        assert_eq!(at(beam), if i < 4 { Beam } else { Cut });
        assert_eq!(at(beam + Vec3::unit_y()), if i < 3 { Floor } else { Cut });
        assert_eq!(s.joinery.boards, Some([1, 0, 0, 2, 4, 4][i]));
        assert_eq!(s.bricks, Some([3, 3, 4, 3, 3, 4][i]));
    }
    assert!(loads[3].0.epoch > loads[2].0.epoch);
    // Show the two choices over the very same loaded span.
    let mut stages = trace;
    stages.push(loads[0].clone());
    stages.extend(loads);
    let views = ["01-timber", "02-brick", "05-bearing", "03-floor", "04-tread",
        "06-load", "07-prop", "08-shored", "09-held", "10-floor", "11-beam", "12-clear"]
        .map(|name|(name, 0, false, Vec3::new(-4.2, -0.4, 2.6), Vec3::new(0.5, 1.5, 0.2), None));
    study(&dir, post.xy().wpos_to_cpos(), post.as_(), &views, Subjects {
        refits: Some(&stages),
        ..Default::default()
    });
}

#[test]
#[ignore = "requires Vulkan and the cross-chunk framing trace"]
fn photograph_frame() {
    use common::orun::{crew::centre, work::Tile};
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_FRAME_DIR").unwrap());
    let trace: WorkshopTrace =
        ron::from_str(&fs::read_to_string(dir.join("frame.ron")).unwrap()).unwrap();
    assert_eq!(trace.len(), 5);
    let yard = |i: usize| trace[i].0.yard.unwrap();
    let job = |i| yard(i).job.unwrap();
    let beam = job(0).freight.unwrap().beam.unwrap();
    let flag = yard(0).source;
    let focus = flag.as_::<f32>();
    let timber = centre(beam) - focus + Vec3::unit_z() * 0.5;
    assert!(!job(0).carrying && job(1).carrying);
    assert_eq!(job(2).taps, 2);
    assert_eq!(job(3).freight.unwrap().trips, 0);
    assert!(yard(4).job.is_none() && yard(4).feet == flag);
    for (i, (_, edits)) in trace.iter().enumerate() {
        assert_eq!(edits.iter().any(|e| e.pos == beam && e.tile == Tile::Beam), i >= 3);
    }
    let views = ["01-plan", "02-boards", "03-fitting", "04-home", "05-span"]
        .into_iter().enumerate().map(|(i, name)| {
            let feet = centre(yard(i).feet) - focus;
            let (eye, look) = match i {
                1 => (feet + Vec3::new(-2.8, 2.6, 2.7), feet + Vec3::unit_z() * 0.62),
                2 | 3 => (timber + Vec3::new(-3.2, -3.6, 2.4),
                          (timber + feet + Vec3::unit_z() * 0.66) * 0.5),
                4 => (timber + Vec3::new(-2.7, 4.8, 1.8), timber - Vec3::unit_z() * 0.45),
                _ => (Vec3::new(-2.2, -5.6, 7.8), Vec3::new(2., -1., 0.64)),
            };
            (name, 0, false, eye, look, None)
        }).collect::<Vec<_>>();
    study(&dir, flag.xy().wpos_to_cpos(), focus, &views, Subjects {
        freight: Some(&trace),
        ..Default::default()
    });
}

#[test]
#[ignore = "requires Vulkan and the loaded turn trace"]
fn photograph_turn() {
    use common::orun::crew::{Pause, centre};
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_TURN_DIR").unwrap());
    let frames: WorkshopTrace =
        ron::from_str(&fs::read_to_string(dir.join("turn.ron")).unwrap()).unwrap();
    assert_eq!(frames.len(), 4);
    let yard = |i: usize| frames[i].0.yard.unwrap();
    let job = |i| yard(i).job.unwrap();
    let feet = yard(0).feet;
    let focus = centre(feet);
    let ceiling = feet + Vec3::unit_z() * 2;
    for i in 0..4 {
        assert!(job(i).carrying && job(i).id == job(0).id);
        assert_eq!(job(i).pause, (i == 2).then_some(Pause::Turn(ceiling)));
    }
    let trace = [0, 1, 2, 2, 2, 3, 3].into_iter().map(|i| frames[i].clone()).collect();
    let views = ["01-straight", "02-around", "03-kneel", "04-back", "05-wait", "06-lift", "07-raised"]
        .map(|name| (name, 0, false, Vec3::new(0.35, 6.4, 3.9), Vec3::new(-0.86, 0., 1.72), None));
    study(&dir, feet.xy().wpos_to_cpos(), focus, &views, Subjects {
        freight: Some(&trace),
        turn: &[0., 0., 0.33, 0.88, 1.99, 0.064, 0.42],
        ..Default::default()
    });
}

type PublicTurn = (
    common::orun::Snapshot,
    Option<common::orun::crew::caravan::Run>,
    Vec<common::orun::work::Edit>,
);

#[test]
#[ignore = "requires Vulkan and the native cross-district pack trace"]
fn photograph_pack_road() {
    use common::orun::crew::{caravan::Leg, centre};
    use common_net::msg::orun::pump::PackRoad;
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_ROAD_DIR").unwrap());
    let trace: Vec<(_, _, _, PackRoad)> =
        ron::from_str(&fs::read_to_string(dir.join("pack.ron")).unwrap()).unwrap();
    let (turns, paths): (Vec<PublicTurn>, Vec<_>) = trace.into_iter()
        .map(|(state, run, edits, path)| ((state, run, edits), path)).unzip();
    let [out, back, recalled] = [0, 1, 2].map(|i| turns[i].1.unwrap());
    assert_eq!((out.order, out.carrier, out.boards), (back.order, back.carrier, back.boards));
    assert_eq!((out.leg, back.leg), (Leg::Payment, Leg::Boards));
    assert_eq!((recalled.leg, recalled.boards), (Leg::Recall, out.boards));
    assert_ne!(recalled.order, out.order);
    let feet = [out, back, recalled].map(|r| centre(r.feet.unwrap()));
    let focus = (feet[0] + feet[1]) * 0.5;
    let views = [
        ("01-payment", 0, Vec3::new(2.4, -4.2, 7.7), Vec3::new(-1.7, -0.25, 0.35)),
        ("02-boards", 1, Vec3::new(-1.4, 4.1, 7.8), Vec3::new(2.35, 0.1, 0.38)),
        ("03-recall", 2, Vec3::new(-2.2, 3.6, 7.4), Vec3::new(1.25, -1.25, 0.45)),
    ].map(|(name, i, eye, look)| {
        let offset = feet[i] - focus;
        (name, 0, false, offset + eye, offset + look, None)
    });
    study(&dir, focus.xy().as_::<i32>().wpos_to_cpos(), focus, &views, Subjects {
        public_turns: &turns, roads: &paths, ..Default::default()
    });
}

#[test]
#[ignore = "requires Vulkan and both public freight traces"]
fn photograph_public_turn() {
    use common::orun::crew::{Pause, caravan::Trail, centre};
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_TURN_DIR").unwrap());
    let frames: [PublicTurn; 2] = ["farm.ron", "arch.ron"].map(|file| {
        ron::from_str(&fs::read_to_string(dir.join(file)).unwrap()).unwrap()
    });
    let farm = frames[0].1.unwrap();
    let arch = frames[1].0.arch_run.unwrap();
    let feet = farm.feet.unwrap();
    assert_eq!(farm.trail, Trail::Turn(feet + Vec3::unit_z() * 2));
    assert_eq!(arch.pause, Some(Pause::Turn(arch.feet + Vec3::unit_z() * 2)));
    let focus = centre(feet);
    let delta = centre(arch.feet) - focus;
    let look = Vec3::unit_z() * 1.32;
    let views = [
        ("08-farm", 0, false, Vec3::new(0.52, -5.3, 2.7), look, None),
        ("09-arch", 0, false, delta + Vec3::new(-3.9, 0.32, 4.68), delta + look, None),
    ];
    study(&dir, feet.xy().wpos_to_cpos(), focus, &views, Subjects {
        public_turns: &frames, ..Default::default()
    });
}

#[test]
#[ignore = "requires Vulkan and the two-peer rain trace"]
fn photograph_eaves() {
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_EAVE_DIR").unwrap());
    let trace: WorkshopTrace =
        ron::from_str(&fs::read_to_string(dir.join("eaves.ron")).unwrap()).unwrap();
    assert_eq!(trace.len(), 3);
    let yard = |i: usize| trace[i].0.yard.unwrap();
    let flag = yard(0).source;
    for i in 0..3 {
        assert!(yard(i).job.unwrap().carrying);
        assert_eq!(yard(i).worker, yard(0).worker);
        assert_eq!(yard(i).feet, yard(0).feet);
    }
    assert_eq!(yard(1).job.unwrap().id, yard(2).job.unwrap().id);
    let views = ["01-detour", "02-footing", "03-gutter"].map(|name| {
        (name, 0, false, Vec3::new(3.85, 6.6, 6.2), Vec3::new(2.5, -0.35, 0.72), None)
    });
    study(&dir, flag.xy().wpos_to_cpos(), flag.as_::<f32>(), &views, Subjects {
        freight: Some(&trace),
        eaves: true,
        ..Default::default()
    });
}

#[test]
#[ignore = "requires Vulkan and the two-peer freight trace"]
fn photograph_freight() {
    use common::orun::crew::{Pause, centre};
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_FREIGHT_DIR").unwrap());
    let (frames, edits): (Vec<common::orun::Snapshot>, Vec<common::orun::work::Edit>) =
        ron::from_str(&fs::read_to_string(dir.join("freight.ron")).unwrap()).unwrap();
    let job = |i: usize| frames[i].yard.unwrap().job.unwrap();
    assert_eq!(frames.len(), 5);
    assert!(!job(0).carrying && job(1).carrying);
    assert_eq!(job(2).pause, Some(Pause::Occupied));
    assert!(job(3).carrying && !job(4).carrying);
    assert_eq!(frames[4].joinery.coal, Some(2));
    let flag = frames[0].yard.unwrap().source;
    let focus = flag.as_::<f32>();
    let views = [
        "01-dispatch",
        "02-pickup",
        "03-obstruction",
        "04-return",
        "05-next",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, name)| {
        let pos = centre(frames[i].yard.unwrap().feet) - focus;
        let (eye, look) = if i == 1 {
            (
                pos + Vec3::new(-2.8, 2.45, 2.45),
                pos + Vec3::new(0., -0.32, 0.6),
            )
        } else if i == 3 {
            (
                pos + Vec3::new(-2.1, -2.9, 2.65),
                pos + Vec3::unit_z() * 0.65,
            )
        } else if i == 4 {
            (Vec3::new(-2.2, 2.75, 4.), Vec3::new(1.4, -0.12, 0.5))
        } else {
            (Vec3::new(-3.1, -6.9, 7.6), Vec3::new(2., -1., 0.63))
        };
        (name, 0, false, eye, look, None)
    })
    .collect::<Vec<_>>();
    let trace = frames.into_iter().map(|s| (s, edits.clone())).collect();
    study(&dir, flag.xy().wpos_to_cpos(), focus, &views, Subjects {
        freight: Some(&trace),
        ..Default::default()
    });
}

type CrewTrace = (Vec<common::orun::Snapshot>, [common::orun::work::Edit; 4]);

#[test]
#[ignore = "requires Vulkan and a completed Orun crew trace"]
fn photograph_crew() {
    use common::orun::crew::centre;
    let output = std::env::var_os("ORUN_CREW_DIR").unwrap();
    let dir = Path::new(&output);
    let trace: CrewTrace =
        ron::from_str(&fs::read_to_string(dir.join("crew.ron")).unwrap()).unwrap();
    let frames = &trace.0;
    assert_eq!(frames.len(), 6);
    let yard = |i: usize| frames[i].yard.unwrap();
    assert!(!yard(1).job.unwrap().carrying);
    assert!(yard(2).job.unwrap().carrying);
    assert_eq!(yard(3).job.unwrap().taps, 2);
    assert!(yard(4).job.is_none());
    assert_eq!(frames[5].logs, 0);
    let anchor = yard(0).source.as_::<f32>();
    let pile = centre(yard(0).source) - anchor;
    let pier = centre(yard(3).feet) - anchor;
    let mut views = vec![];
    for (i, name) in ["01-pile", "02-order", "03-load", "04-hammer", "05-brace", "06-deck"]
        .into_iter().enumerate()
    {
        let (eye, look) = match i {
            0 => (pile + Vec3::new(1.02, 2.09, 1.27), pile + Vec3::unit_z() * 0.7),
            1 | 2 => (pile + Vec3::new(-1.46, -2.63, 2.31), pile + Vec3::new(0.78, 0., 0.61)),
            _ => (pier + Vec3::new(-0.64, -3.19, 2.57), pier + Vec3::new(0.43, 0., 0.78)),
        };
        views.push((name, 0, false, eye, look, None));
    }
    study(dir, yard(0).source.xy().wpos_to_cpos(), anchor, &views, Subjects { crew: Some(&trace), ..Default::default() });
}

#[test]
#[ignore = "requires Vulkan and a completed Orun transport comparison"]
fn photograph_routes() {
    use common::orun::{Snapshot, work::Edit};
    let output = std::env::var_os("ORUN_ROUTE_DIR").unwrap();
    let dir = Path::new(&output);
    let samples: Vec<(Dew, Snapshot, Vec<Edit>)> =
        ron::from_str(&fs::read_to_string(dir.join("frames.ron")).unwrap()).unwrap();
    assert_eq!(samples.len(), 5);
    assert_eq!(samples[0].0.pouch, 1);
    assert_eq!(samples[1].0.pouch, 2);
    assert_eq!(samples[2].0.individual, samples[3].0.individual);
    assert_eq!(samples[3].1.jug.watered, 0);
    assert_eq!(samples[4].1.jug.watered, 2);
    assert_eq!(samples[3].0.pos, samples[4].0.pos);
    let mut views = vec![];
    let mut frames = vec![];
    for ((animal, state, edits), (name, offset)) in samples.into_iter().zip([
        ("01-spill", Vec3::new(-1.32, -2.28, 1.97)),
        ("02-cut", Vec3::new(-2.85, 3.65, 2.25)),
        ("03-bank", Vec3::new(-2.70, -3.57, 2.23)),
        ("04-pour", Vec3::new(-1.45, -3.35, 3.82)),
        ("05-watered", Vec3::new(-1.45, -3.35, 3.82)),
    ]) {
        let focus = animal.pos.map(f32::floor);
        let at = animal.pos - focus;
        let look = if !name.ends_with("pour") && !name.ends_with("watered") {
            at + Vec3::unit_z() * 0.56
        } else {
            at + Vec3::new(0.96, 0., 0.52)
        };
        views.push((name, 0, false, at + offset, look, None));
        let ground = Overlay { jug: state.jug, felled: state.felled, planked: state.planked,
            ..Default::default() };
        frames.push(StudyFrame { animal, edits, focus, ground, hour: 10. * 3600. });
    }
    study(dir, district::arch::key(), frames[0].focus, &views, Subjects { animals: &frames, ..Default::default() });
}

#[test]
#[ignore = "requires Vulkan and the two-peer irrigation trace"]
fn photograph_service() {
    use client::orun::{drawing::Ink, service::Forecast};
    use common::orun::{self, work::{Edit, Tile::*}};
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_SERVICE_DIR").unwrap());
    let trace: WorkshopTrace = ron::from_str(&fs::read_to_string(dir.join("service.ron")).unwrap()).unwrap();
    assert_eq!(trace.len(), 8);
    let mid = orun::world(Vec2::new(121, 386)).with_z(orun::SEA + 24);
    let west = mid - Vec3::unit_x();
    let check = |from: usize, edit: Edit, to: usize| {
        let (room, parts) = &trace[from];
        let preview = Forecast::compare(*room, edit, parts.iter().copied()).unwrap();
        assert_eq!(Some(preview.after), trace[to].0.tank);
        preview
    };
    let shut = Edit { pos: mid, tile: ShutValve };
    let stop = check(0, shut, 1);
    let bypass = check(2, shut, 3);
    assert!(bypass.bypass && !stop.bypass);
    assert_eq!(bypass.marks.iter().filter(|(_, ink)| *ink == Ink::Source).count(), 5);
    let gap = check(3, Edit { pos: west, tile: Cut }, 4);
    check(4, Edit { pos: west, tile: Gutter }, 3);

    // Predict both pours and the return to sealed pipe in between.
    let mut first_pour = trace[3].0;
    assert_eq!(first_pour.tank.as_mut().unwrap().release(&mut first_pour.jug), 1);
    assert_eq!(first_pour.tank.as_mut().unwrap().release(&mut first_pour.jug), 0);
    assert_eq!(first_pour.tank, trace[5].0.tank);
    assert_eq!(first_pour.jug.watered, trace[5].0.jug.watered);
    let repair = check(5, Edit { pos: mid, tile: Sleeve }, 6);
    let mut live = repair.after;
    let mut jug = first_pour.jug;
    assert_eq!(live.release(&mut jug), 1);
    assert_eq!(Some(live), trace[7].0.tank);
    assert_eq!(jug.watered, trace[7].0.jug.watered);

    let mark = |mut f: Forecast, p| {
        f.marks.push((p, Ink::Next));
        f.marks
    };
    let chalk = [mark(stop, mid), vec![], mark(bypass, mid), vec![], mark(gap, west), vec![],
                 mark(repair, mid), vec![]];
    let tanks = [0, 1, 2, 3, 3, 4, 5, 7].map(|i| (trace[i].0, trace[i].1.clone(), None));
    let views = ["pipe-01","pipe-02","pipe-03","pipe-04","pipe-05","pipe-06","pipe-07","pipe-08"]
        .map(|name| (name, 0, false, Vec3::new(-2.15, -3.45, 7.4), Vec3::new(0.3, 0.95, 0.8), None));
    study(&dir, mid.xy().wpos_to_cpos(), mid.as_(), &views, Subjects {
        tanks: &tanks, service: &chalk, ..Default::default()
    });
}

#[test]
#[ignore = "requires Vulkan and a two-peer reed loft trace"]
fn photograph_loft() {
    use client::orun::loft::{Rack, marks};
    use common::orun::{self, work::{self, Cycle, Edit, Tile, orders::Product}};
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_LOFT_DIR").unwrap());
    let trace: Vec<(orun::Snapshot, Vec<Edit>, Cycle)> =
        ron::from_str(&fs::read_to_string(dir.join("loft.ron")).unwrap()).unwrap();
    assert_eq!(trace.len(), 7);
    let p = orun::world(Vec2::new(124, 385)).with_z(orun::SEA + 25);
    let mut tanks = Vec::new();
    let mut models = Vec::new();
    let mut chalk = Vec::new();
    for (i, (s, edits, c)) in trace.into_iter().enumerate() {
        let at = |q| edits.iter().find(|e| e.pos == q).map(|e| e.tile);
        assert_eq!(at(p), Some(Tile::DryingRack));
        let air = work::loft::inspect(p, at);
        assert_eq!(!air.ready(), c.blocked);
        let o = c.order.unwrap();
        assert!(c.valid(Tile::DryingRack));
        assert_eq!(o.product, Product::Cord);
        assert_eq!(o.ready, [0, 0, 0, 2, 2, 4, 2][i]);
        assert_eq!(o.running, matches!(i, 1 | 2 | 4));
        assert_eq!(s.joinery.reeds, Some([6, 3, 3, 3, 0, 0, 0][i]));
        if i == 6 {
            let j = s.yard.unwrap().job.unwrap();
            assert!(j.carrying && j.freight.unwrap().product == Product::Cord);
        }
        tanks.push((s, edits, None));
        models.push(Rack { pos: p, air, cycle: Some(c) });
        chalk.push(if i <= 2 { marks(p, air) } else { vec![] });
    }
    let mut views = vec![];
    for (i, name) in ["loft-01", "loft-02", "loft-03", "loft-04", "loft-05", "loft-06", "loft-07"]
        .into_iter().enumerate() {
        let (eye, look) = if i == 6 {
            (Vec3::new(-2.1, 4.05, 1.62), Vec3::new(-0.08, 0.45, 0.38))
        } else {
            (Vec3::new(-1.84, 3.21, 1.82), Vec3::new(0.5, 0.5, 1.12))
        };
        views.push((name, 0, false, eye, look, None));
    }
    // A second layout puts the loaded rim one block west of the rack.
    // Rebuild the preview from the unmodified site and compare the
    // predicted interruption to the clock sent to both peers.
    let wall: Vec<(orun::Snapshot, Vec<Edit>, Cycle)> =
        ron::from_str(&fs::read_to_string(dir.join("cistern.ron")).unwrap()).unwrap();
    assert_eq!(wall.len(), 4);
    let plan = wall[1].0.tank.unwrap().plan;
    for (i, (s, edits, c)) in wall.into_iter().enumerate() {
        let installed = |q| edits.iter().find(|e| e.pos == q).map(|e| e.tile);
        let at = |q| if s.tank.is_some_and(|t| t.plan.rim().any(|cell| cell == q)) {
            Some(Tile::Fill)
        } else {
            installed(q)
        };
        let air = work::loft::inspect(p, at);
        assert_eq!(s.tank.is_some(), i == 1);
        assert_eq!(c.blocked, !air.ready());
        assert_eq!(c.blocked, i == 1);
        assert_eq!(c.order.unwrap().ready, if i == 3 { 2 } else { 0 });
        if matches!(i, 1 | 2) {
            assert_eq!(c.left_ms(c.at), 12_000);
        }
        if i < 2 {
            use client::orun::{drawing::Ink, service::Clearance};
            let view = Clearance::compare(plan, i == 0, installed, at);
            assert_eq!((view.racks, view.benches), (1, 0));
            assert_eq!(view.marks, vec![(p + Vec3::unit_z(), if i == 0 { Ink::Blocked } else { Ink::Ready })]);
            chalk.push(view.marks);
        } else {
            chalk.push(vec![]);
        }
        tanks.push((s, edits, (i == 0).then_some(plan)));
        models.push(Rack { pos: p, air, cycle: Some(c) });
    }
    let eye = Vec3::new(-1.58, 5.10, 3.40);
    let look = Vec3::new(-1.10, 0.46, 0.86);
    views.extend(["loft-08", "loft-09", "loft-10", "loft-11"]
        .map(|name| (name, 0, false, eye, look, None)));
    let rain: Vec<(orun::Snapshot, Vec<Edit>, Cycle)> =
        ron::from_str(&fs::read_to_string(dir.join("shutters.ron")).unwrap()).unwrap();
    assert_eq!(rain.len(), 4);
    for (i, (s, edits, c)) in rain.into_iter().enumerate() {
        let air = work::loft::inspect(p, |q| edits.iter().find(|e| e.pos == q).map(|e| e.tile));
        assert!(air.ready() && !c.blocked && c.valid(Tile::DryingRack));
        let o = c.order.unwrap();
        assert!(o.running);
        assert_eq!(o.spray, matches!(i, 1 | 2));
        assert_eq!(o.shuttered, i == 2);
        assert_eq!(o.ready, if i == 3 { 2 } else { 0 });
        assert_eq!(s.joinery.reeds, Some(if i == 3 { 0 } else { 3 }));
        assert_eq!(c.left_ms(c.at), [20_000, 12_000, 24_000, 20_000][i]);
        tanks.push((s, edits, None));
        models.push(Rack { pos: p, air, cycle: Some(c) });
        chalk.push(vec![]);
    }
    let eye = Vec3::new(-0.83, 2.84, 1.62);
    let look = Vec3::new(0.5, 0.5, 1.20);
    views.extend(["loft-12", "loft-13", "loft-14", "loft-15"]
        .map(|name| (name, 0, false, eye, look, None)));
    study(&dir, p.xy().wpos_to_cpos(), p.as_(), &views, Subjects {
        tanks: &tanks, lofts: &models, service: &chalk, ..Default::default()
    });
}

#[test]
#[ignore = "requires Vulkan and the two-peer mill trial"]
fn photograph_mill() {
    use client::orun::loft::{Mill, mill_marks};
    use common::orun::{self, work::{Cycle, Edit, Tile}};
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_MILL_DIR").unwrap());
    let trace: Vec<(orun::Snapshot, Vec<Edit>, Cycle)> =
        ron::from_str(&fs::read_to_string(dir.join("mill.ron")).unwrap()).unwrap();
    assert_eq!(trace.len(), 5);
    let p = orun::world(Vec2::new(124, 384)).with_z(orun::SEA + 24);
    let mut tanks = Vec::new();
    let mut mills = Vec::new();
    let mut marks = Vec::new();
    for (i, (s, edits, c)) in trace.into_iter().enumerate() {
        let tank = s.tank.unwrap();
        assert_eq!(tank.plan.saw(), p);
        assert!(tank.valid() && c.valid(Tile::Bench));
        assert_eq!(tank.water, if i == 4 { 0 } else { 1 });
        assert_eq!(tank.milled, if i == 4 { 2 } else { 1 });
        let installed = |q| edits.iter().find(|e| e.pos == q).map(|e| e.tile);
        assert_eq!(installed(p), Some(Tile::Bench));
        assert_eq!(installed(p + Vec3::unit_z() * 2) == Some(Tile::Panel), c.sheltered);
        let mill = Mill::at(p, Some(tank.plan), Some(c), c.at).unwrap();
        assert_eq!((mill.running, mill.charged, mill.dry), (true, i != 3, i != 1));
        let seconds = (c.left_ms(c.at) + 999) / 1000;
        assert_eq!(seconds, [15, 20, 7, 20, 12][i]);
        mills.push(mill);
        marks.push(if i == 3 { mill_marks(tank, installed(p), c.sheltered).to_vec() } else { vec![] });
        tanks.push((s, edits, None));
    }
    let eye = Vec3::new(2.48, -2.26, 1.83);
    let look = Vec3::new(0.35, 0.5, 1.12);
    let views = ["mill-01", "mill-02", "mill-03", "mill-04", "mill-05"]
        .map(|name| (name, 0, false, eye, look, None));
    study(&dir, p.xy().wpos_to_cpos(), p.as_(), &views, Subjects {
        tanks: &tanks, mills: &mills, service: &marks, ..Default::default()
    });
}

#[test]
#[ignore = "requires Vulkan and the two-peer river cut trial"]
fn photograph_river_cut() {
    use client::orun::loft::Mill;
    use common::orun::{Snapshot, work::Edit};
    use common_net::msg::orun::pump::FarmNotice;
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_MILL_DIR").unwrap());
    let trace: Vec<(Snapshot, Vec<Edit>, Pulse)> =
        ron::from_str(&fs::read_to_string(dir.join("river.ron")).unwrap()).unwrap();
    assert_eq!(trace.len(), 3);
    let mut frames = Vec::new();
    let mut mills = Vec::new();
    for (i, (s, edits, pulse)) in trace.into_iter().enumerate() {
        let saw = pulse.river_saw.unwrap();
        let mill = Mill::on_river(pulse).unwrap();
        let crank = mill.river.unwrap();
        assert!(!mill.charged && crank.flow == 0);
        assert_eq!((mill.running, crank.billet), (i == 1, i != 2));
        if i == 1 {
            assert_eq!(saw.notice, Some(FarmNotice::HandSaw));
        } else if i == 2 {
            assert!(pulse.joint.wash().through > 0);
            assert_eq!(saw.notice, Some(FarmNotice::Collect));
        }
        frames.push((s, edits, None));
        mills.push(mill);
    }
    let p = mills[0].pos;
    let phase = mills[0].river.unwrap().phase;
    assert!(mills.iter().all(|m| m.pos == p && m.river.unwrap().phase == phase));
    let eye = Vec3::new(2.46, -1.48, 1.93);
    let look = Vec3::new(0.5, 0.5, 1.13);
    let views = ["river-stop", "river-hand", "river-ready"]
        .map(|name| (name, 0, false, eye, look, None));
    study(&dir, p.xy().wpos_to_cpos(), p.as_(), &views, Subjects {
        tanks: &frames, mills: &mills, ..Default::default()
    });
}

type TankFrame = (
    common::orun::Snapshot,
    Vec<common::orun::work::Edit>,
    Option<common::orun::tank::Plan>,
);

#[test]
#[ignore = "requires Vulkan and the two-peer tank trials"]
fn photograph_tanks() {
    let output = std::env::var_os("ORUN_TANK_DIR").unwrap();
    let dir = Path::new(&output);
    let mut samples: Vec<TankFrame> =
        ron::from_str(&fs::read_to_string(dir.join("frames.ron")).unwrap()).unwrap();
    assert_eq!(samples.len(), 9);
    let eave: [TankFrame; 2] =
        ron::from_str(&fs::read_to_string(dir.join("eave.ron")).unwrap()).unwrap();
    assert_eq!(eave[0].0.tank.unwrap().rain.caught, 1);
    assert_eq!(eave[1].0.jug.watered, 1);
    samples.extend(eave);
    let anchor = samples[0].2.unwrap().outlet;
    let focus = anchor.as_::<f32>();
    let mut views = vec![];
    for (i, name) in [
        "plan",
        "low",
        "low-bed",
        "high",
        "high-bed",
        "brace",
        "brace-bed",
        "off",
        "off-bed",
        "eave",
        "eave-bed",
    ]
    .into_iter()
    .enumerate()
    {
        let (eye, look) = if i > 0 && i % 2 == 0 {
            let bed = common::orun::jug::bed() - focus;
            (bed + Vec3::new(-1.75, -3.35, 4.48), bed)
        } else {
            if name == "eave" {
                (Vec3::new(-2.5, -4.6, 5.9), Vec3::new(2.25, 2.0, 1.05))
            } else {
                (Vec3::new(4.2, -3.85, 6.15), Vec3::new(1., 1.65, 0.68))
            }
        };
        views.push((name, 0, false, eye, look, None));
    }
    study(
        dir,
        anchor.xy().wpos_to_cpos(),
        focus,
        &views,
        Subjects { tanks: &samples, ..Default::default() });
}

#[test]
#[ignore = "requires Vulkan and ORUN_WASH_DIR"]
fn photograph_channel() {
    use crate::scene::dewgullet::ChannelFigures;
    let output = std::env::var_os("ORUN_WASH_DIR").unwrap();
    let dir = Path::new(&output);
    use common::orun::sill::{Bank, Seal, Siphon};
    let trace = dir.join("bank.ron");
    let frames = if trace.exists() {
        let recorded: Vec<(common::orun::Snapshot, Pulse)> =
            ron::from_str(&fs::read_to_string(trace).unwrap()).unwrap();
        recorded
            .into_iter()
            .map(|(s, p)| (s.gallery, s.diverted, p))
            .collect::<Vec<_>>()
    } else {
        // The art shortcut also works before the first local room run.
        let wall = [2, 5, 6, 7, 14, 17, 18, 19, 26, 29, 30, 31]
            .into_iter()
            .fold(0u64, |mask, i| mask | (1u64 << i));
        [
            Bank::default(),
            Bank {
                ridge: true,
                ..Bank::default()
            },
            Bank {
                seal: Seal::Wet(4),
                ..Bank::default()
            },
            Bank {
                seal: Seal::Set,
                siphon: Siphon::Running,
                ridge: false,
            },
        ]
        .into_iter()
        .enumerate()
        .map(|(i, bank)| {
            let mut p = Pulse::default();
            p.joint.exposed = true;
            p.joint.flex = true;
            p.joint.bank = bank;
            p.joint.rinsed = i >= 2;
            p.joint.mineral = [4, 2, 2, 0][i];
            (wall, i < 2, p)
        })
        .collect()
    };
    assert_eq!(frames.len(), 4);
    let feet = ChannelFigures::landing();
    let focus = feet[1].map(f32::floor);
    let centre = feet[1] - focus;
    let mut views = Vec::new();
    for (i, name) in ["bank-blocked", "bank-ridge", "bank-patch", "bank-flow"]
        .into_iter()
        .enumerate()
    {
        let (mask, diverted, p) = frames[i];
        views.push((
            name,
            mask,
            diverted,
            centre + Vec3::new(3.36, -0.20, 1.31),
            centre + Vec3::new(0., 0., 0.67),
            Some(p),
        ));
    }
    for (id, frame, name, offset) in [
        (0, 3, "bank-spoutail", Vec3::new(1.12, -0.93, 0.42)),
        (1, 1, "bank-rillcomb", Vec3::new(1.02, 0.47, 0.28)),
        (2, 2, "bank-claypalm", Vec3::new(1.88, -0.42, 0.41)),
    ] {
        let (mask, diverted, p) = frames[frame];
        let target = ChannelFigures::positions(p.joint)[id] - focus
            + Vec3::unit_z() * [0.80, 0.48, 0.82][id];
        views.push((name, mask, diverted, target + offset, target, Some(p)));
    }
    for (name, i) in [("bank-smith", 1), ("bank-fired", 0)] {
        let (mask, diverted, p) = frames[i];
        let target = crate::scene::dewgullet::Tapping::smith(0, true, false).position() - focus
            + Vec3::new(-0.07, -0.17, 0.72);
        views.push((name, mask, diverted, target + Vec3::new(0.18, -2.72, 0.57), target, Some(p)));
    }
    let lip = common::orun::sill::brush_target() - focus;
    for (i, name) in ["bank-wet", "bank-cured"].into_iter().enumerate() {
        let (mask, diverted, p) = frames[i + 2];
        views.push((name, mask, diverted, lip + Vec3::new(0.38, -1.23, 1.08),
            lip + Vec3::new(0., 0., 0.07), Some(p)));
    }
    use common::orun::warning::{self, Cut, Knock};
    let post = dir.join("post.ron");
    let recorded = if post.exists() {
        let samples: Vec<(common::orun::Snapshot, Pulse)> =
            ron::from_str(&fs::read_to_string(post).unwrap()).unwrap();
        assert_eq!(samples.len(), 4);
        Some(samples)
    } else { None };
    let aim = warning::post().as_::<f32>() - focus + Vec3::new(-0.39, 0.52, -0.04);
    for (i, name) in ["post-tap", "post-echo", "post-ore", "post-groove"].into_iter().enumerate() {
        let (mask, diverted, p) = if let Some(samples) = &recorded {
            let (s, p) = samples[i];
            (s.gallery, s.diverted, p)
        } else {
            let mut p = Pulse::default();
            p.joint.rinsed = true;
            p.joint.load = if i == 2 { 5 } else { 6 };
            p.joint.trial.cut = [Cut::Uncut, Cut::Uncut, Cut::Strut, Cut::Groove][i];
            p.joint.trial.knock = [Knock::Two, Knock::Three, Knock::Idle, Knock::Idle][i];
            p.joint.trial.last_ms = 1000;
            p.ms = [1000, 3050, 1000, 1000][i];
            (0, false, p)
        };
        views.push((name, mask, diverted, aim + Vec3::new(-1.96, -2.38, 0.62), aim, Some(p)));
    }
    use common::orun::clutch::{self, Nest, Route};
    let record = dir.join("clutch.ron");
    let rescue = if record.exists() {
        let samples: Vec<(common::orun::Snapshot, Pulse)> =
            ron::from_str(&fs::read_to_string(record).unwrap()).unwrap();
        assert_eq!(samples.len(), 6);
        Some(samples)
    } else { None };
    let low = clutch::shelf().as_::<f32>() - focus + Vec3::new(-0.57,0.04,0.61);
    let high = clutch::target(true) - focus + Vec3::new(0.28,-0.22,0.41);
    for (i, name) in ["clutch-rising", "clutch-fled", "clutch-roof", "clutch-family", "clutch-flume", "clutch-marks"].into_iter().enumerate() {
        let (mask, diverted, p) = if let Some(samples) = &rescue {
            let (s, p) = samples[i];
            (s.gallery, s.diverted, p)
        } else {
            let mut p = Pulse::default();
            p.ms = 6410;
            p.joint.exposed = i != 5;
            p.joint.clutch.nest = [Nest::Low, Nest::Empty, Nest::High, Nest::Family(Route::Roof), Nest::Low, Nest::Family(Route::Timber)][i];
            p.joint.clutch.flume = i == 4;
            p.joint.clutch.fled = (1..=3).contains(&i);
            p.joint.clutch.line = [8,12,4,7,0,0][i];
            let passage = [19, 7, 31, 18, 6, 30, 17, 5, 29, 14, 26]
                .into_iter().fold(0_u64, |mask, k| mask | (1 << k));
            let face = if i == 5 { 3 } else { common::orun::sill::SILL };
            (passage | (1 << face), i != 5, p)
        };
        let (look, offset) = if i == 5 {
            let lip = gallery::cell(common::orun::sill::SILL).unwrap().as_::<f32>() - focus;
            (lip + Vec3::new(0.50, -0.08, 0.56), Vec3::new(0.72, -0.81, 0.38))
        } else if matches!(i, 2 | 3) {
            (high, Vec3::new(-1.22,-2.06,1.05))
        } else {
            (low, Vec3::new(-1.41,-1.91,0.65))
        };
        views.push((name, mask, diverted, look + offset, look, Some(p)));
    }
    use common::orun::sounding::{self, Head};
    let record = dir.join("rack.ron");
    let rack = record.exists().then(|| {
        let samples: Vec<(common::orun::Snapshot, Pulse)> =
            ron::from_str(&fs::read_to_string(record).unwrap()).unwrap();
        assert_eq!(samples.len(), 2);
        samples
    });
    let look = sounding::timber(false).as_::<f32>() - focus + Vec3::new(-0.32, 0.5, 0.97);
    for (i, name) in ["rack-old", "rack-shored"].into_iter().enumerate() {
        let (mask, diverted, p) = if let Some(samples) = &rack {
            let (s, p) = samples[i];
            assert_eq!(p.joint.trial.rack.shored, i == 1);
            assert_eq!(p.joint.trial.rack.head, if i == 0 { Head::Bare } else { Head::Cast });
            (s.gallery, s.diverted, p)
        } else {
            let mut p = Pulse::default();
            if i == 1 {
                p.joint.trial.rack.head = Head::Cast;
                p.joint.trial.rack.shored = true;
            }
            (0, false, p)
        };
        views.push((name, mask, diverted, look + Vec3::new(-2.48, 1.13, 0.51), look, Some(p)));
    }
    capture(dir, gallery::key(), focus, &views);
}

#[test]
#[ignore = "requires Vulkan and the Spring Cut four-observer trial"]
fn photograph_wash() {
    let output = std::env::var_os("ORUN_WASH_DIR").unwrap();
    let dir = Path::new(&output);
    let frames: Vec<(common::orun::Snapshot, Pulse)> =
        ron::from_str(&fs::read_to_string(dir.join("frames.ron")).unwrap()).unwrap();
    let names = ["face", "cut", "dry", "crust", "brush", "vent", "ease", "rest", "load", "patch"];
    assert_eq!(frames.len(), names.len());
    let focus = gallery::cell(common::orun::sill::SILL).unwrap().as_::<f32>();
    let mut views = frames.iter().zip(names).map(|((s, pulse), name)| {
        let eye = Vec3::new(0.86, -0.91, 1.19);
        let look = Vec3::new(0.34, 0.82, 0.22);
        (name, s.gallery, s.diverted, eye, look, Some(*pulse))
    }).collect::<Vec<_>>();
    let clay: Vec<(common::orun::Snapshot, Pulse)> =
        ron::from_str(&fs::read_to_string(dir.join("clay.ron")).unwrap()).unwrap();
    let stages = ["clay-four", "clay-three", "clay-two", "clay-one", "clay-dry", "clay-set"];
    assert_eq!(clay.len(), stages.len());
    let lip = common::orun::sill::brush_target() - focus;
    for ((s, pulse), name) in clay.into_iter().zip(stages) {
        views.push((name, s.gallery, s.diverted, lip + Vec3::new(0.38, -1.23, 1.08),
            lip + Vec3::new(0., 0., 0.07), Some(pulse)));
    }
    capture(dir, gallery::key(), focus, &views);
}

#[test]
#[ignore = "requires X11, Vulkan and the hosted Saltspoon return"]
fn photograph_inlet() {
    let output = std::env::var_os("ORUN_VOYAGE_DIR").unwrap();
    let dir = Path::new(&output);
    let states: [(common::orun::Snapshot, Dew); 2] =
        ron::from_str(&fs::read_to_string(dir.join("inlet.ron")).unwrap()).unwrap();
    assert!(states[0].1.crust && !states[1].1.crust);
    assert_eq!(states.map(|(_, d)| d.cistern), [Some(0), Some(1)]);
    let focus = common_net::msg::orun::dew::tap().floor();
    let frames = states.map(|(s, animal)| StudyFrame {
        animal,
        edits: vec![],
        focus,
        ground: Overlay {
            jug: s.jug, diverted: s.diverted, felled: s.felled, planked: s.planked, ..Default::default()
        },
        hour: 9.75 * 3600.,
    });
    let eye = Vec3::new(-1.78, -2.55, 2.82);
    let inlet = Vec3::new(0.68, -0.08, 0.);
    let views = ["20-crust", "21-clear"].map(|name| (name, 0, true, eye, inlet, None));
    study(dir, world::orun_cistern::key(), focus, &views, Subjects {
        animals: &frames,
        ..Default::default()
    });
}

#[test]
#[ignore = "requires an X11 Vulkan display and ORUN_VOYAGE_DIR"]
fn photograph_mordane() {
    use common_net::msg::orun::voyage::furnace::CALDERA;
    let output = std::env::var_os("ORUN_VOYAGE_DIR").unwrap();
    let focus = (CALDERA + Vec2::new(0,16)).with_z(common::orun::SEA+2);
    let (east, vein) = (Vec3::new(12., -2., 2.1), Vec3::new(16.5,3.,1.9));
    let (west, vent) = (Vec3::new(-12., -2., 2.1), Vec3::new(-15.5,3.,1.9));
    let (close, claws) = (Vec3::new(-14.1, -0.94, 1.06), Vec3::new(-15.5, 1.5, 0.83));
    let (centre, face) = (Vec3::new(2., -4., 2.6), Vec3::new(0.5,3.,2.5));
    capture(Path::new(&output), focus.xy().wpos_to_cpos(), focus.as_::<f32>(), &[
        ("22-caldera",0,false,Vec3::new(-9.,-35.,19.),Vec3::new(2.,-7.,4.),None),
        ("23-bells",0,false,Vec3::new(0.5,-15.,2.),Vec3::new(0.5,-5.,5.),None),
        ("24-crust",0,false,centre,face,None),
        ("25-seam",1,false,centre,face,None),
        ("26-ore",1,false,east,vein,None),
        ("27-cut",2,false,east,vein,None),
        ("28-heat",2,false,west,vent,None),
        ("29-vent",3,false,west,vent,None),
        ("30-poised",1,false,close,claws,None),
        ("31-tempertoe",1,false,close,claws,None),
    ]);
}

#[test]
#[ignore = "requires an X11 Vulkan display and ORUN_VOYAGE_DIR"]
fn photograph_voyage() {
    use common_net::msg::orun::voyage::CENTRE;
    let output = std::env::var_os("ORUN_VOYAGE_DIR").unwrap();
    let dir = Path::new(&output);
    let focus = (CENTRE + Vec2::new(8, 10)).with_z(common::orun::SEA + 2);
    let (bank, bed) = (Vec3::new(15., 23., 15.), Vec3::new(9., 10., 0.));
    let (post, gap) = (Vec3::new(13., -2., 8.), Vec3::new(7., 8., 0.));
    let (arch, mouths) = (Vec3::new(10., 7., 5.8), Vec3::new(6., -5., 1.));
    capture(dir, focus.xy().wpos_to_cpos(), focus.as_::<f32>(), &[
        ("01-landing", 0, false, Vec3::new(21., -26., 23.), Vec3::new(-2., 2., 0.), None),
        ("02-ferry", 0, false, Vec3::new(-1., -17., 5.), Vec3::new(-12., -9., 2.), None),
        ("03-dry", 0, false, bank, bed, None),
        ("04-flow", 0, true, bank, bed, None),
        ("05-rescue", 1, true, bank, bed, None),
        ("06-tide", 2, true, post, gap, None),
        ("07-crossing", 3, true, post, gap, None),
        ("08-loop", 2, false, Vec3::new(8., -14., 25.), Vec3::new(6., 5., 0.), None),
        ("09-ebb", 4, true, arch, mouths, None),
        ("10-fish", 5, true, arch, mouths, None),
        ("11-draw", 6, true, arch, mouths, None),
        ("12-mouth", 5, true, Vec3::new(6.44, -3.27, 0.79), Vec3::new(4.8, -4.44, -0.18), None),
        ("17-salt", 11, false, Vec3::new(-1.35, 9.68, 1.14), Vec3::new(-0.5, 11.58, 0.5), None),
        ("18-sieve", 12, true, Vec3::new(-1.35, 9.68, 1.14), Vec3::new(-0.5, 11.58, 0.5), None),
        ("19-clean", 13, true, Vec3::new(-1.35, 9.68, 1.14), Vec3::new(-0.5, 11.58, 0.5), None),
        ("14-shell", 8, false, Vec3::new(3.85, 8.73, 1.03), Vec3::new(5.5, 7.5, 0.45), None),
        ("15-ink", 9, false, Vec3::new(6.65, 5.18, 1.36), Vec3::new(7.5, 7.5, -0.45), None),
        ("16-reading", 10, true, Vec3::new(6.25, 3.48, 2.61), Vec3::new(8.0, 7.5, 0.18), None),
        ("13-run", 7, true, Vec3::new(6.75, 15.2, 1.67), Vec3::new(5.5, 13.55, 0.74), None),
    ]);
}

#[test]
#[ignore = "requires X11, Vulkan and the two-resident nursery relay"]
fn photograph_nursery_relay() {
    use common_net::msg::orun::voyage::{Chart, Port};
    let output = std::env::var_os("ORUN_VOYAGE_DIR").unwrap();
    let dir = Path::new(&output);
    let (chart, passenger): (Chart, Dew) =
        ron::from_str(&fs::read_to_string(dir.join("relay.ron")).unwrap()).unwrap();
    let run = chart.relay.as_ref().unwrap();
    assert_eq!(chart.port, Port::Pelagos);
    assert_eq!(chart.passage.as_ref().unwrap().pet(), Some(passenger.individual));
    assert_eq!(chart.pour_due(), Some(run.due()));
    let frames = [(run.started + run.arrival()) / 2, run.arrival() + 800].map(|now| {
        let mut animal = passenger;
        chart.delta_carrier(&mut animal, now);
        StudyFrame {
            focus: animal.pos.floor(),
            animal,
            edits: vec![],
            ground: Overlay::default(),
            hour: 9.75 * 3600.,
        }
    });
    assert_eq!(frames[0].animal.action, Action::Haul);
    assert_eq!(frames[1].animal.action, Action::Pour);
    // Keep the lens inside the rail at midspan. The blue post at (12,16)
    // hides the passenger from the southern approach.
    let look = Vec3::new(0.5, 0.5, 0.66);
    let views = [
        ("35-haul", 0, true, Vec3::new(3.12, -0.24, 1.72), look, None),
        ("36-pour", 0, true, Vec3::new(2.35, -2.25, 1.54), look, None),
    ];
    let focus = frames[0].focus;
    study(dir, focus.xy().as_::<i32>().wpos_to_cpos(), focus, &views, Subjects {
        animals: &frames, crossings: &[chart.clone(), chart], ..Default::default()
    });
}

#[test]
#[ignore = "requires an X11 Vulkan display and the four-keeper workshop voyage"]
fn photograph_tide_span() {
    use common_net::msg::orun::voyage::{Chart, Crossing, Port, Site};
    let output = std::env::var_os("ORUN_VOYAGE_DIR").unwrap();
    let dir = Path::new(&output);
    let charts: Vec<Chart> = ron::from_str(&fs::read_to_string(dir.join("span.ron")).unwrap()).unwrap();
    assert_eq!(charts.len(), 3);
    let manifest = charts[0].passage.as_ref().unwrap();
    let span = manifest.span.unwrap();
    assert_eq!((span.source.length, span.length), (9, 5));
    for (chart, site) in charts.iter().zip([Site::Empty, Site::Installed, Site::Salvaged]) {
        assert_eq!((chart.port, chart.site), (Port::Pelagos, site));
        assert_eq!(chart.passage.as_ref(), Some(manifest));
        assert_eq!(chart.installed_span(), (site == Site::Installed).then_some(span));
    }
    let focus = Crossing::centre();
    let eye = Vec3::new(0.9, -5.0, 5.3);
    let look = Vec3::new(0.5, 0.5, 0.2);
    let views = ["32-plan", "33-timber", "34-lift"].map(|name| (name, 2, false, eye, look, None));
    study(dir, focus.xy().wpos_to_cpos(), focus.as_::<f32>(), &views,
        Subjects { crossings: &charts, ..Default::default() });
}

#[derive(Default)]
struct Subjects<'a> {
    panorama: bool,
    refuge: &'a [RefugeReading],
    crossings: &'a [common_net::msg::orun::voyage::Chart],
    distant: &'a [Pulse],
    animals: &'a [StudyFrame],
    colonies: &'a [Pulse],
    work: &'a [WorkStep],
    crew: Option<&'a CrewTrace>,
    freight: Option<&'a WorkshopTrace>,
    public_turns: &'a [PublicTurn],
    roads: &'a [common_net::msg::orun::pump::PackRoad],
    eaves: bool,
    turn: &'a [f32],
    drawing: Option<&'a WorkshopTrace>,
    refits: Option<&'a WorkshopTrace>,
    tanks: &'a [TankFrame],
    service: &'a [Vec<(Vec3<i32>, client::orun::drawing::Ink)>],
    lofts: &'a [client::orun::loft::Rack],
    mills: &'a [client::orun::loft::Mill],
    groves: &'a [common_net::msg::orun::wing::Grove],
    plots: &'a [(common_net::msg::orun::pollen::Plot, f32)],
    surveys: &'a [(common_net::msg::orun::spring::Survey, bool)],
}

fn study(
    dir: &Path,
    key: Vec2<i32>,
    focus: Vec3<f32>,
    views: &[View],
    Subjects { panorama, refuge, animals, colonies, work, crew, freight, public_turns, roads, eaves, turn, drawing, refits, tanks, service, lofts, mills, plots, groves, surveys, distant, crossings }: Subjects<'_>,
) {
    fs::create_dir_all(dir).unwrap();
    let fixed_hour = std::env::var("ORUN_SURVEY_HOUR").ok().map(|s| {
        let hour = s.parse::<f64>().expect("survey hour");
        assert!((0.0..24.0).contains(&hour));
        hour * 3600.0
    });
    let (_events, _runtime, mut renderer, mut data) = studio();
    let r = &mut renderer;
    let size = r.resolution();
    let sky = r.create_model(&create_skybox_mesh()).unwrap();
    // Local studies only need the loaded chunks. The observatory looks
    // beyond the inlet, so bind the actual campaign relief and horizon.
    let (lod, skyline, heights, detail) = if distant.is_empty() && !panorama {
        (LodData::dummy(r), None, Vec2::new(100.,230.), 1.)
    } else {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(8).build().unwrap();
        let tmp = std::env::temp_dir().join(format!("wildbound-inlet-{:016x}",rand::random::<u64>()));
        let plan = world::sim::ancient::Plan::ORUN;
        let (sim, hash) = plan.fresh(&pool,&tmp).unwrap();
        fs::remove_dir_all(tmp).unwrap();
        assert_eq!(hash,common::orun::RELIEF);
        let index = IndexOwned::new(Index::new(plan.ecology));
        let mut map = pool.install(||sim.get_map(index.as_index_ref(),None));
        world::orun::map(&mut map);
        let [(wa,wh),(ea,eh)] = map.horizons;
        let horizon = (0..wa.len()).map(|i|u32::from_le_bytes([wa[i],wh[i],ea[i],eh[i]])).collect::<Vec<_>>();
        let detail = 500;
        let lod = LodData::new(r,sim.get_size(),map.rgba.raw(),map.alt.raw(),&horizon,
            sim.get_size()/weather::CHUNKS_PER_CELL,detail);
        (lod, r.create_model(&create_lod_terrain_mesh(detail)),
            Vec2::new(map.default_chunk.get_min_z() as f32,map.max_height),detail as f32)
    };
    let bindings = r.bind_globals(&data, &lod);
    let mut grid = TerrainGrid::new(
        MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
        Arc::new(TerrainChunk::water(0)),
    )
    .unwrap();
    let registry =
        (!animals.is_empty()).then(|| common_net::msg::orun::species::comparison().unwrap());
    let mut loaded = None;
    let mut coast = crate::scene::dewgullet::coast::Coast::default();
    let mut bowl = crate::scene::dewgullet::wash_bowl::Bowl::default();
    let mut outlet = crate::scene::dewgullet::waiting_step::Outlet::default();
    let mut family = crate::scene::dewgullet::FamilyFigures::default();
    let mut channel = crate::scene::dewgullet::ChannelFigures::default();
    let mut drummer = crate::scene::dewgullet::Drummer::default();
    let mut guide = foundry::Stage::default();
    let mut pollinator = crate::scene::dewgullet::Pollinator::default();
    let mut guides = crate::scene::dewgullet::Guides::default();
    let mut fish = crate::scene::dewgullet::Copperfin::default();
    let mut shell = crate::scene::dewgullet::Shellscript::default();
    let mut salt = crate::scene::dewgullet::Saltspoon::default();
    let mut tempertoe = crate::scene::dewgullet::Tempertoe::default();
    // Keep one more ring of chunks for mesh and light sampling.
    let draw = if panorama { 3 } else { 1 };
    let load = draw + 1;
    for (i, &(name, mask, diverted, eye, look, pulse)) in views.iter().enumerate() {
        coast.update(r, distant.get(i).copied(),true);
        let reading = pulse.filter(|_| name.contains("-bowl-"));
        let stair = pulse.filter(|_| name.contains("-step-"));
        let rider = reading.map(|p| bowl.study(r, p)).or_else(|| stair.map(|p| outlet.study(r, p)));
        bowl.update(r, reading, true);
        outlet.update(r, stair.or_else(|| pulse.filter(|_| name.contains("-branch-"))), true,
            tanks.get(i).and_then(|t| t.0.tank), false);
        let frame = animals.get(i);
        let basin = tanks.get(i);
        let (key, focus) = frame
            .map(|f| (f.focus.xy().as_::<i32>().wpos_to_cpos(), f.focus))
            .unwrap_or((key, focus));
        // Player trails are separate campaigns. Never carry a previous
        // campaign's changes across frames that share the arch chunk.
        if loaded != Some(key) || !public_turns.is_empty() || !turn.is_empty() || basin.is_some() || frame.is_some_and(|f| !f.edits.is_empty()) {
            for y in -load..=load {
                for x in -load..=load {
                    let k = key + Vec2::new(x, y);
                    let chunk = if world::mordane::contains(k) {
                        world::mordane::generate(k)
                    } else if world::pelagos::contains(k) {
                        world::pelagos::generate(k)
                    } else {
                        district::generate(k, Overlay::default()).unwrap()
                    };
                    grid.insert(k, Arc::new(chunk));
                }
            }
            loaded = Some(key);
        }
        let pose_time = name.strip_prefix("frame-")
            .map_or(1.85, |n| n.parse::<f32>().unwrap() / 24.0);
        let animal = frame.map(|frame| {
            let d = frame.animal;
            let definition = registry.as_ref().unwrap().get(&d.species).unwrap();
            let mut model = crate::scene::dewgullet::Carrier::new(r, definition);
            r.update_consts(&mut data.shadows, &[Shadow::new(d.pos, 1.42)]);
            model.update(r, d, pose_time, false);
            model
        });
        let mut colony=crate::scene::dewgullet::Colony::default();
        let mut shadows=usize::from(animal.is_some());
        if let Some((_, pos)) = &rider {
            r.update_consts(&mut data.shadows, &[Shadow::new(*pos, 0.7)]);
            shadows = 1;
        }
        let mut lights = 0;
        if let Some((p, _, _)) = refuge.get(i) {
            let glow = crate::scene::refuge_lights(p.refuge().unwrap());
            lights = glow.len();
            r.update_consts(&mut data.lights, &glow);
        }
        let relatives = frame.and_then(|f| f.animal.family);
        // A contact sheet reuses the same timestamp for unrelated poses.
        // Start each still at its recorded yaw and keep motion across film frames.
        if !name.starts_with("frame-") {
            family.reset_motion();
        }
        family.update(r, relatives, pose_time, Default::default(), None, wild::rinse(name), |p| p.distance(focus) < 65.);
        if let Some(f) = relatives {
            let glow = crate::scene::dewgullet::family_lights(f, Default::default()).collect::<Vec<_>>();
            lights = glow.len();
            if lights > 0 { r.update_consts(&mut data.lights, &glow); }
            let mut marks = vec![Shadow::new(frame.unwrap().animal.pos, 1.42)];
            marks.extend(crate::scene::dewgullet::family_shadows(f, Default::default())
                .chain(crate::scene::dewgullet::Pollinator::shadows(f.plot))
                .map(|(p, size)| Shadow::new(p, size)));
            shadows = marks.len();
            r.update_consts(&mut data.shadows, &marks);
        }
        if let Some(&pulse)=colonies.get(i) {
            use common_net::msg::orun::species;
            let base=crate::scene::dewgullet::Carrier::new(r,species::registry().unwrap().get(species::DEWGULLET).unwrap());
            let shoal = relatives.map(|f|f.shoal).unwrap_or_default();
            colony.respond(r,&base,pulse,pose_time,shoal,true);
            let mut marks=(0..6).filter(|&slot| !shoal.at_wheel(slot, false)).filter_map(|slot|Some(Shadow::new(pulse.wild(slot)?.0,0.7))).collect::<Vec<_>>();
            if let Some(f)=relatives {
                marks.extend(crate::scene::dewgullet::family_shadows(f, Default::default()).map(|(p, size)|Shadow::new(p,size)));
                marks.push(Shadow::new(frame.unwrap().animal.pos,1.42));
            }
            shadows=marks.len();
            r.update_consts(&mut data.shadows,&marks);
            assert_eq!(colony.visible().count(),pulse.colony.live.count_ones() as usize);
        }
        if name.starts_with("bank-") {
            channel.update(r, pulse.map(|p| p.joint), pose_time);
            let marks = crate::scene::dewgullet::ChannelFigures::positions(pulse.unwrap().joint)
                .map(|pos| Shadow::new(pos, 0.82));
            r.update_consts(&mut data.shadows, &marks);
            shadows = marks.len();
            assert_eq!(channel.visible().count(), 3);
        } else {
            channel.update(r, None, pose_time);
        }
        let west = name.starts_with("post-") || name.starts_with("clutch-") || name.starts_with("rack-");
        drummer.update(r, pulse.filter(|_| west), None);
        if west {
            let feet = crate::scene::dewgullet::Drummer::feet(pulse.unwrap());
            r.update_consts(&mut data.shadows, &[Shadow::new(feet, 0.84)]);
            shadows = 1;
            let glow = crate::scene::dewgullet::Drummer::lights(pulse.unwrap());
            r.update_consts(&mut data.lights, &glow);
            lights = glow.len();
            assert_eq!(drummer.visible().count(), 4);
        }
        if let Some((plot, opening)) = plots.get(i).copied().or_else(|| relatives.map(|f| (crate::scene::dewgullet::visible_plot(f), 0.))) {
            pollinator.update(r, Some(plot), pose_time, opening);
            if relatives.is_none() {
                let marks = crate::scene::dewgullet::Pollinator::shadows(plot)
                    .map(|(pos, size)| Shadow::new(pos, size)).collect::<Vec<_>>();
                shadows = marks.len();
                r.update_consts(&mut data.shadows, &marks);
            }
        } else {
            pollinator.update(r, None, pose_time, 0.);
        }
        let grove = groves.get(i).copied();
        pollinator.south(r, grove, pose_time);
        if let Some(g) = grove {
            let marks = crate::scene::dewgullet::Pollinator::grove_shadows(g)
                .map(|(pos, size)| Shadow::new(pos, size)).collect::<Vec<_>>();
            shadows = marks.len();
            r.update_consts(&mut data.shadows, &marks);
        }
        let reading = surveys.get(i).copied();
        guides.update(r, reading, pose_time);
        use crate::scene::dewgullet::FishRun;
        let school = match mask {
            5 if world::pelagos::contains(key) => Some((FishRun::Mouth, 1.85)),
            7 if world::pelagos::contains(key) => Some((FishRun::Canal, 5.7)),
            _ => None,
        };
        fish.update(r, school.map(|f| f.0), school.map_or(0., |f| f.1));
        use common_net::msg::orun::voyage::{Shore, TRAIL_MS};
        let shore = match (world::pelagos::contains(key), mask) {
            (true, 8) => Some(Shore::West),
            (true, 9) => Some(Shore::Crossing(TRAIL_MS / 2)),
            (true, 10) => Some(Shore::Learned),
            _ => None,
        };
        shell.update(r, shore, pose_time);
        use common_net::msg::orun::voyage::{Jaw, SaltUse};
        let jaw = match (world::pelagos::contains(key), mask) {
            (true, 11) => Some(Jaw::Caked),
            (true, 12) => Some(Jaw::Filtering),
            (true, 13) => Some(Jaw::Clean(SaltUse::Study)),
            _ => None,
        };
        let inlet = frame.filter(|f| matches!(name, "20-crust" | "21-clear")
            && f.animal.cistern.is_some()).map(|f| f.animal.crust);
        salt.update(r, jaw, inlet, pose_time);
        use crate::scene::dewgullet::Tapping;
        use common_net::msg::orun::voyage::furnace::{Face, Choice};
        let face = match mask {
            1 => Face::Split,
            2 => Face::Cut(Choice::Mine),
            3 => Face::Cut(Choice::Vent),
            _ => Face::Crust,
        };
        let tapping = if matches!(name, "bank-smith" | "bank-fired") {
            Some(Tapping::smith(2130, pulse.unwrap().joint.bank.ridge, name == "bank-fired"))
        } else { world::mordane::contains(key).then(|| {
            Tapping::at(face, if name == "31-tempertoe" { 2130 } else { 1760 })
        }) };
        tempertoe.update(r, tapping);
        if let Some(cue) = tapping {
            let mut marks = vec![Shadow::new(cue.position(), 0.94)];
            if name.starts_with("bank-") {
                marks.extend(crate::scene::dewgullet::ChannelFigures::positions(pulse.unwrap().joint)
                    .map(|pos| Shadow::new(pos, 0.82)));
            }
            shadows = marks.len();
            r.update_consts(&mut data.shadows, &marks);
            let glow = cue.lights();
            lights = glow.len();
            r.update_consts(&mut data.lights, &glow);
        }
        if jaw.is_some() {
            shadows = 1;
            r.update_consts(&mut data.shadows, &[Shadow::new(crate::scene::dewgullet::Saltspoon::perch(), 0.93)]);
        }
        if let Some((s, night)) = reading {
            use crate::scene::dewgullet::Guides;
            let marks = Guides::shadows(s, night)
                .map(|(pos, size)| Shadow::new(pos, size)).collect::<Vec<_>>();
            shadows = marks.len();
            r.update_consts(&mut data.shadows, &marks);
            let glow = Guides::lights(s, night).collect::<Vec<_>>();
            lights = glow.len();
            if lights > 0 { r.update_consts(&mut data.lights, &glow); }
        }
        let portrait = name.strip_prefix("guide-").map(|pose| {
            let (actor, pos) = guide.pose(r, pose);
            r.update_consts(&mut data.shadows, &[Shadow::new(pos, 0.90)]);
            shadows = 1;
            actor
        });
        let overlay = frame.map(|f| f.ground).unwrap_or(Overlay {
            felled: !work.is_empty() || crew.is_some() || !public_turns.is_empty() || freight.is_some() || drawing.is_some() || refits.is_some() || basin.is_some(),
            jug: basin.map(|b| b.0.jug).unwrap_or_default(),
            gallery: mask,
            diverted,
            ..Overlay::default()
        });
        // Apply each state to the preceding terrain, including backfill.
        for y in -load..=load {
            for x in -load..=load {
                let k = key + Vec2::new(x, y);
                let mut chunk = grid.remove(k).unwrap();
                if world::mordane::contains(k) {
                    world::mordane::restore(k, Arc::make_mut(&mut chunk), face);
                } else if world::pelagos::contains(k) {
                    use common_net::msg::orun::voyage::Walk;
                    let walk = match mask { 2 | 7 | 8 | 9 => Walk::Flooded, 3 | 10 => Walk::Bridged, _ => Walk::Dry };
                    world::pelagos::restore(k, Arc::make_mut(&mut chunk), diverted, mask == 1);
                    if let Some(chart) = crossings.get(i) {
                        world::pelagos::restore_crossing(k, Arc::make_mut(&mut chunk), chart.walk(), chart.installed_span());
                    } else {
                        world::pelagos::restore_walk(k, Arc::make_mut(&mut chunk), walk);
                    }
                    use common_net::msg::orun::voyage::{Branch, Intake};
                    let intake = match mask {
                        4 => Intake::Exposed,
                        5 => Intake::Set(Branch::Fish),
                        6 => Intake::Set(Branch::Draw),
                        _ => Intake::Hidden,
                    };
                    world::pelagos::restore_intake(k, Arc::make_mut(&mut chunk), intake);
                } else {
                    district::restore(k, Arc::make_mut(&mut chunk), overlay);
                    if let Some(p) = pulse && k == gallery::key() {
                        world::orun_sill::restore_ridge(k, Arc::make_mut(&mut chunk), p.joint.bank.ridge);
                    }
                }
                if relatives.is_some() || reading.is_some() {
                    world::orun_nursery::restore(k, Arc::make_mut(&mut chunk), relatives.is_some_and(|f| f.shaded));
                }
                if let Some(f) = frame && k == world::orun_cistern::key() {
                    world::orun_cistern::restore(Arc::make_mut(&mut chunk), f.animal.cistern);
                }
                if let Some(plate) = pulse.map(|p| p.plate)
                    && k == world::orun_plate::key()
                {
                    world::orun_plate::restore(Arc::make_mut(&mut chunk), plate);
                    if name.contains("-step-") || name.contains("-branch-") {
                        use common::vol::WriteVol;
                        for (pos, b) in world::orun_plate::surface(pulse.unwrap()) {
                            Arc::make_mut(&mut chunk).set(pos - k.cpos_to_wpos().with_z(0), b).unwrap();
                        }
                    }
                }
                grid.insert(k, chunk);
            }
        }
        // Replay only confirmed work from the two-peer test. The failed
        // attempt to dislodge a bearing must leave both blocks in place.
        use common::{orun::{Outcome, work::Tile}, vol::WriteVol};
        let treads = refuge.get(i).into_iter().flat_map(|(_, _, decks)| decks)
            .map(|deck| tread(r, deck)).collect::<Vec<_>>();
        if let Some((_, cells, _)) = refuge.get(i) {
            for &(pos, block) in cells {
                grid.set(pos, block).unwrap();
            }
        }
        if i > 0 && let Some(&(edit, result)) = work.get(i - 1)
            && result != Outcome::Bearing
        {
            grid.set(edit.pos, edit.tile.block()).unwrap();
        }
        if let Some(f) = frame {
            for edit in &f.edits {
                if grid.contains_key_real(edit.pos.xy().wpos_to_cpos()) {
                    grid.set(edit.pos, edit.tile.block()).unwrap();
                }
            }
        }
        if let Some(samples) = refits {
            for edit in &samples[i].1 {
                grid.set(edit.pos, edit.tile.block()).unwrap();
            }
        }
        if let Some((room, edits, _)) = basin {
            use common::orun::tank;
            grid.set(tank::header(), tank::cap()).unwrap();
            for edit in edits {
                grid.set(edit.pos, edit.tile.block()).unwrap();
            }
            if let Some(t) = room.tank {
                for (pos, block) in t.blocks() {
                    grid.set(pos, block).unwrap();
                }
            }
        }
        let mut builder = crate::scene::dewgullet::Builder::default();
        let mut saws = crate::scene::dewgullet::mill::Mills::default();
        if let Some(mill) = mills.get(i) {
            saws.update(r, std::slice::from_ref(mill), 1.67);
        }
        let mut racks = crate::scene::dewgullet::loft::Lofts::default();
        if let Some(rack) = lofts.get(i) {
            racks.update(r, std::slice::from_ref(rack), 1.67);
            if let Some(yard) = basin.and_then(|sample| sample.0.yard) {
                builder.update(r, Some(yard), 1.67);
                builder.update(r, Some(yard), 1.85);
            }
        }
        let mut marks = crate::scene::Debug::new();
        if let Some(lines) = service.get(i).filter(|lines| !lines.is_empty()) {
            let id = marks.add_shape(crate::scene::DebugShape::Drawing(lines.clone()));
            marks.set_context(id, [0.; 4], [1.; 4], [0., 0., 0., 1.]);
            marks.maintain(r);
        }
        if let Some(samples) = refits && matches!(name,"06-load" | "07-prop" | "10-floor" | "11-beam") {
            use common::orun::work::salvage::Review;
            let root = focus.as_::<i32>();
            let load = Review::survey(root,|p| samples[i].1.iter().find(|e|e.pos==p).map(|e|e.tile)).unwrap();
            let shore = (name == "07-prop").then(|| {
                let prop = root + Vec3::unit_y() - Vec3::unit_z();
                *load.shores.iter().find(|e|e.pos==prop && e.tile==Tile::Post).unwrap()
            });
            let lines = client::orun::salvage::marks(&load,shore,true);
            assert_eq!(lines.iter().filter(|(_,ink)| *ink==client::orun::drawing::Ink::Next).count(),1);
            let id = marks.add_shape(crate::scene::DebugShape::Drawing(lines));
            marks.set_context(id, [0.; 4], [1.; 4], [0., 0., 0., 1.]);
            marks.maintain(r);
        }
        if let Some(samples) = refits && name == "05-bearing" {
            use common::orun::work::{Bill, Refit, Tile};
            let (s, edits) = &samples[i];
            let at = |p| edits.iter().find(|e| e.pos == p).map(|e| e.tile);
            let base = focus.as_::<i32>() - Vec3::unit_z();
            let op = Refit::first(base, Tile::Footing).unwrap();
            let status = op.quote(Bill::available(*s, false), None, at).map(|_| ());
            assert_eq!(status, Err(Outcome::Bearing));
            let lines = client::orun::refit::marks(op, status, at);
            assert_eq!(lines[1].0, base + Vec3::unit_z());
            let id = marks.add_shape(crate::scene::DebugShape::Drawing(lines));
            marks.set_context(id, [0.; 4], [1.; 4], [0., 0., 0., 1.]);
            marks.maintain(r);
        }
        if name == "32-plan" && let Some(chart) = crossings.get(i) {
            let layout = chart.passage.as_ref().unwrap().span.unwrap().layout().unwrap();
            let lines = client::orun::VoyageCard::crossing_marks(&layout.parts, true, true);
            let id = marks.add_shape(crate::scene::DebugShape::Drawing(lines));
            marks.set_context(id, [0.; 4], [1.; 4], [0., 0., 0., 1.]);
            marks.maintain(r);
        }
        if let Some(samples) = drawing {
            use common::orun::{crew::centre, work::{Bill, plan::Site}};
            use client::orun::drawing::{Ink, Phase, View as DrawingView};
            let (s, edits) = &samples[i];
            for e in edits {
                grid.set(e.pos, e.tile.block()).unwrap();
            }
            let sheet = s.joinery.drawing.unwrap();
            let target = samples[1].0.joinery.drawing.unwrap().pin.unwrap();
            let source = Site { anchor: target.anchor - Vec3::unit_y(), turn: 0 };
            let lines = if let Some(pin) = sheet.pin {
                let at = |p| edits.iter().find(|e| e.pos == p).map(|e| e.tile);
                let mut view = DrawingView::default();
                view.phase = Phase::Build;
                view.span = sheet.span;
                view.landing = sheet.landing;
                if sheet.landing.is_some() {
                    view.mark_lane(&sheet.edits(pin).collect::<Vec<_>>(), pin.anchor, |p| {
                        common::orun::work::loft::contact(&grid, p, at(p))
                    });
                    assert!(!view.blocked_lane);
                }
                if let Some(y) = s.yard {
                    use common::orun::crew::Ground;
                    if let Some(j) = y.job {
                        view.assigned = j.assembly.and_then(|a|a.load).map(|tile|
                            common::orun::work::Edit {pos:j.target,tile});
                        let mut chalk = crate::scene::freight::Chalk::default();
                        let rack = if j.freight.is_some() { j.target } else { y.source };
                        let route = chalk.trace(y, rack, j.carrying, None, Ground { drips: &[], grid:&grid,actors:&[]});
                        assert!(route.trail.is_ok());
                        chalk.draw(&mut marks, Some(route));
                        marks.maintain(r);
                        if j.taps > 0 {
                            let mut previous = y;
                            previous.job.as_mut().unwrap().taps -= 1;
                            builder.update(r, Some(previous), 1.66);
                        }
                    }
                    builder.update(r, Some(y), 1.67);
                    builder.update(r, Some(y), 1.85);
                    r.update_consts(&mut data.shadows, &[Shadow::new(centre(y.feet), 1.1)]);
                    shadows = 1;
                }
                let feet = centre(pin.anchor + match sheet.landing {
                    // The keeper has just removed the far post on the east
                    // side. At all other captures they stand by the walk.
                    Some(_) if i == 5 => Vec3::new(1, -2, 0),
                    Some(_) => Vec3::new(-2, -1, 0),
                    None => Vec3::new(-2, 1, 0),
                });
                view.project(sheet.edits(pin).collect(), at, |e| {
                    if (sheet.span.is_some() || sheet.landing.is_some()) && e.pos.z == pin.anchor.z {
                        e.check_ground(&grid, at(e.pos - Vec3::unit_z()), false)?;
                    }
                    e.check(&grid, feet, Bill::available(*s,false), None, at, |_| false)
                });
                if sheet.landing.is_some() {
                    use common::orun::work::plan::Supplies;
                    assert_eq!(view.done, [0,0,5,9,11,5,11][i]);
                    assert_eq!(view.assigned.is_some(), matches!(i, 1|2));
                    assert_eq!(view.bill.boards, [8,7,3,3,0,0,0][i]);
                    let q = Supplies::for_parts(view.bill, Bill::available(*s, false));
                    assert_eq!(q.gather.fill, [4,0,0,0,0,6,0][i]);
                    assert_eq!(q.gather.logs, if i == 0 {6} else {0});
                    assert_eq!(q.gather.reeds, if i == 0 {6} else {0});
                } else if samples[1].0.yard.and_then(|y| y.job?.assembly?.supply).is_some() {
                    assert_eq!(view.done, [6,6,6,6,8,9][i]);
                    assert_eq!(view.bill.boards, [3,3,3,2,1,0][i]);
                    assert_eq!(view.assigned.is_some(), i == 3);
                } else if sheet.span.is_some() {
                    assert_eq!(view.unsupported, i == 0);
                    assert_eq!(view.done, [0,1,1,3,5,7][i]);
                    assert_eq!(view.bill.fill, [6,4,2,0,0,0][i]);
                    assert_eq!(view.bill.boards, [5,4,4,3,1,0][i]);
                    assert_eq!(view.assigned.is_some(), (2..=4).contains(&i));
                } else if s.yard.is_some() {
                    assert_eq!(view.done, [0,0,1,2,3,3][i]);
                    assert_eq!(view.bill.fill, [4,2,0,0,0,0][i]);
                    assert_eq!(view.bill.logs, i64::from(i<3));
                    assert_eq!(view.marks.iter().any(|(_,ink)| *ink==Ink::Assigned), (1..=3).contains(&i));
                } else {
                    assert_eq!(view.done, i-1);
                    assert_eq!(view.bill.fill, 2 * (4-i) as i64);
                    assert_eq!(view.next.is_some(), matches!(i,2|3));
                }
                view.marks
            } else {
                assert_eq!(i,0);
                sheet.edits(source).map(|e| (e.pos, Ink::Source)).collect()
            };
            if !lines.is_empty() {
                let id = marks.add_shape(crate::scene::DebugShape::Drawing(lines));
                marks.set_context(id,[0.;4],[1.;4],[0.,0.,0.,1.]);
                marks.maintain(r);
            }
        }
        if let Some((state, run, edits)) = public_turns.get(i) {
            use crate::scene::{dewgullet::Builder, freight::Chalk};
            use common::orun::crew::centre;
            for e in edits {
                grid.set(e.pos, e.tile.block()).unwrap();
            }
            let (feet, low) = if let Some(pack) = run {
                builder.update_caravan(r, Some(*pack), 1.67);
                (pack.feet.unwrap(), pack.mark())
            } else {
                builder.update(r, Builder::pose(*state), 1.67);
                let arch = state.arch_run.unwrap();
                (arch.feet, arch.mark())
            };
            if let Some(&road) = roads.get(i) {
                let run = run.unwrap();
                assert_eq!(run.surveyed, state.revision);
                let trail = crate::scene::freight::pack_marks(run, road, &grid, focus + eye);
                assert!(trail.is_some());
                Chalk::default().draw_pack(&mut marks, trail);
            } else {
                assert!(edits.iter().any(|e| e.pos == low && e.tile == common::orun::work::Tile::Floor));
                Chalk::default().draw(&mut marks, Some(Chalk::low_corner(low)));
            }
            marks.maintain(r);
            r.update_consts(&mut data.shadows, &[Shadow::new(centre(feet), 1.1)]);
            shadows = 1;
        }
        if let Some(samples) = freight {
            use common::orun::crew::{Ground, Pause, centre};
            let (state, edits) = &samples[i];
            for e in edits {
                grid.set(e.pos, e.tile.block()).unwrap();
            }
            let y = state.yard.unwrap();
            if let Some(j) = y.job {
                let actors = (j.pause == Some(Pause::Occupied)).then(|| centre(y.source));
                let mut drips = Vec::new();
                if eaves {
                    let mut weather = common::weather::WeatherGrid::new(Vec2::broadcast(4));
                    for (_, cell) in weather.iter_mut() {
                        cell.rain = 0.8;
                    }
                    let survey = common::orun::work::eaves::Survey {
                        grid: &grid,
                        tile: |p| edits.iter().find(|e| e.pos == p).map(|e| e.tile),
                    };
                    drips = survey.wet(edits.iter().copied(), &weather);
                    assert_eq!(drips.len(), usize::from(i < 2));
                }
                let ground = Ground { drips: &drips, grid: &grid, actors: actors.as_slice() };
                let mut chalk = crate::scene::freight::Chalk::default();
                let route = chalk.trace(y, j.target, j.carrying, j.freight, ground);
                if eaves {
                    let lane = y.source + Vec3::unit_x() * 2;
                    assert_eq!(route.trail.as_ref().unwrap().loaded.contains(&lane), i == 2);
                }
                if let Some(Pause::Turn(block)) = j.pause {
                    assert_eq!(route.trail, Err(block));
                    assert_eq!(block, y.feet + Vec3::unit_z() * 2);
                } else if actors.is_some() {
                    assert_eq!(route.trail, Err(y.source));
                } else {
                    assert!(route.trail.is_ok());
                }
                chalk.draw(&mut marks, Some(route));
                marks.maintain(r);
                if j.taps > 0 {
                    let mut previous = y;
                    previous.job.as_mut().unwrap().taps -= 1;
                    builder.update(r, Some(previous), 1.66);
                }
            }
            if let Some(&elapsed) = turn.get(i).filter(|&&t| t > 0.) {
                let prev = if y.job.unwrap().pause.is_some() { 1 } else { 2 };
                builder.update(r, samples[prev].0.yard, 0.);
                builder.update(r, Some(y), 1.);
                builder.update(r, Some(y), 1. + elapsed);
            } else {
                builder.update(r, Some(y), 1.67);
                builder.update(r, Some(y), 1.85);
            }
            r.update_consts(&mut data.shadows, &[Shadow::new(centre(y.feet), 1.1)]);
            shadows = 1;
        }
        if let Some((samples, edits)) = crew {
            for edit in &edits[..2 + i.saturating_sub(3)] {
                grid.set(edit.pos, edit.tile.block()).unwrap();
            }
            let yard = samples[i].yard.unwrap();
            // Sample the middle of the second stroke, with the same
            // time offset and transition as the live animation.
            if i == 3 {
                let mut previous = yard;
                previous.job.as_mut().unwrap().taps -= 1;
                builder.update(r, Some(previous), 1.66);
            }
            builder.update(r, Some(yard), 1.67);
            builder.update(r, Some(yard), 1.85);
            r.update_consts(&mut data.shadows, &[Shadow::new(common::orun::crew::centre(yard.feet), 1.1)]);
            shadows = 1;
        }
        let target = work.get(i);
        let preview = basin.and_then(|b| b.2);
        let mut models = Vec::new();
        for y in -draw..=draw {
            for x in -draw..=draw {
                let k = key + Vec2::new(x, y);
                let origin = k.cpos_to_wpos();
                let bounds = Aabr {
                    min: origin - Vec2::one(),
                    max: (k + Vec2::one()).cpos_to_wpos() + Vec2::one(),
                };
                let volume = grid.sample(bounds).unwrap();
                let min = volume.iter().map(|(_, c)| c.get_min_z()).min().unwrap();
                let max = volume.iter().map(|(_, c)| c.get_max_z()).max().unwrap();
                let range = Aabb {
                    min: bounds.min.with_z(min - 2),
                    max: bounds.max.with_z(max + 2),
                };
                let chunk = grid.get_key_real(k).unwrap();
                let blocks = BlocksOfInterest::from_blocks(
                    chunk.iter_changed().map(|(p, b)| (p, *b)),
                    chunk.meta().river_velocity(),
                    chunk.meta().temp(),
                    chunk.meta().humidity(),
                    chunk,
                );
                let (opaque, fluid, _, (_, atlas, extent, _, _, indices, _)) =
                    generate_mesh(&volume, (range, Vec2::broadcast(4096), &blocks));
                let [colors, kinds] = atlas.create_textures(r, extent);
                let textures = Arc::new(r.terrain_bind_atlas_textures(colors, kinds));
                let locals = r.create_terrain_bound_locals(&[TerrainLocals::new(
                    Vec3::zero(),
                    origin.as_::<f32>().with_z(0.),
                    Quaternion::identity(),
                    Vec2::zero(),
                    0.,
                )]);
                models.push((
                    r.create_model(&opaque).unwrap(),
                    r.create_model(&fluid),
                    textures,
                    locals,
                    indices,
                ));
            }
        }
        let view = Mat4::look_at_rh(eye, look, Vec3::unit_z());
        let proj = perspective_rh_zo_general(
            (if work.is_empty() && crew.is_none() && public_turns.is_empty() && freight.is_none() && drawing.is_none() && refits.is_none() && basin.is_none() { 68_f32 } else { 52_f32 }).to_radians(),
            size.x as f32 / size.y as f32,
            1. / FAR_PLANE,
            1. / NEAR_PLANE,
        );
        r.update_clouds_locals(CloudsLocals::new(proj.inverted(), view.inverted()));
        r.update_postprocess_locals(PostProcessLocals::new(proj.inverted(), view.inverted()));
        r.update_consts(&mut data.globals, &[Globals::new(
            view,
            proj,
            eye,
            focus,
            if panorama { 88. } else if skyline.is_some() {36.} else {80.},
            detail,
            heights,
            fixed_hour.unwrap_or_else(|| if !mills.is_empty() { 9.0 * 3600. } else if !lofts.is_empty() { 15.5 * 3600. } else if reading.is_some_and(|(_, night)| night) { 21. * 3600. } else { frame.map_or(11.0 * 3600., |f| f.hour) }),
            15.,
            15.,
            size.as_(),
            r.internal_resolution().as_(),
            Vec2::new(SHADOW_NEAR, SHADOW_FAR),
            lights,
            shadows,
            NUM_DIRECTED_LIGHTS,
            BlockKind::Air,
            target.map(|(edit, _)| edit.pos - focus.as_::<i32>())
                .or_else(|| preview.map(|p| p.outlet - focus.as_::<i32>())),
            0.90,
            // Keep the same exposure before and after a worker enters a drawing.
            if world::pelagos::contains(key) { -0.52 } else if !work.is_empty() || basin.is_some() { -0.24 } else if shadows != 0 || drawing.is_some() || refits.is_some() { -0.50 } else { 0.28 },
            (Vec3::zero(), -1000.),
            Vec2::zero(),
            0.5,
            CameraMode::Freefly,
            0.,
            0.,
            1.,
        ).with_work_mode(
            target.map(|(edit, result)| (edit.tile != Tile::Cut, *result != Outcome::Bearing))
                .or(preview.map(|_| (true, true))),
            preview.map(|p| p.turn),
        ).with_sill(pulse.filter(|p| key == gallery::key() || p.river_saw.is_some()).or_else(|| distant.get(i).copied()))]);
        photograph(r, &bindings, &dir.join(format!("{name}.png")), |r| {
            let mut frame = r.start_recording_frame(&bindings).unwrap().unwrap();
            frame.clear_shadows();
            {
                let mut pass = frame.first_pass().unwrap();
                if let Some(mesh) = &skyline { pass.draw_lod_terrain(mesh); }
                {
                    let mut terrain = pass.draw_terrain();
                    for (model, _, textures, locals, indices) in &models {
                        terrain.draw(model, textures, locals, indices, CullingMode::None);
                    }
                }
                for (model, locals) in &treads {
                    use crate::scene::figure::ModelEntry;
                    pass.draw_figures().draw(model.lod_model(0).unwrap(), locals, model.atlas_textures());
                }
                if let Some(animal) = animal.as_ref().or(portrait) {
                    animal.draw(&mut pass.draw_figures());
                }
                for member in colony.visible().chain(family.visible()).chain(builder.visible()).chain(racks.visible()).chain(saws.visible()).chain(channel.visible()).chain(drummer.visible()).chain(bowl.visible()).chain(outlet.visible()).chain(rider.iter().map(|(c, _)| c)).chain(pollinator.visible()).chain(guides.visible()).chain(fish.visible()).chain(shell.visible()).chain(salt.visible()).chain(tempertoe.visible()).chain(coast.visible()) {
                    member.draw(&mut pass.draw_figures());
                }
                pass.draw_skybox(&sky);
                if !public_turns.is_empty() || freight.is_some() || drawing.is_some() || refits.is_some() || !service.is_empty() || !crossings.is_empty() { marks.render(&mut pass.draw_debug()); }
                let mut fluid = pass.draw_fluid();
                for (_, model, _, locals, _) in &models {
                    if let Some(model) = model {
                        fluid.draw(model, locals);
                    }
                }
            }
            if let Some(mut pass) = frame.volumetric_pass() {
                pass.draw_clouds();
            }
            drop(frame.transparent_pass());
            frame.run_bloom_passes();
            frame.third_pass().draw_postprocess();
        });
        println!("Captured {name} via {:?}", r.graphics_backend());
    }
}
