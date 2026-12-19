//! Native pose studies. No room snapshots, game clock or issuer needed.
use super::*;
use crate::{
    render::Renderer,
    scene::dewgullet::{Builder, Carrier, ChannelFigures, Garden, Guides, Pollinator},
};
use common::{
    orun::{
        crew::{self, Haul, Yard},
        sill::{Seal, Siphon},
    },
    uuid::Uuid,
};
use common_net::msg::orun::{pump::Joint, species};

#[derive(Default)]
pub(super) struct Stage {
    carrier: Option<Carrier>,
    moltbag: Option<Carrier>,
    builder: Builder,
    channel: ChannelFigures,
    pollinator: Pollinator,
    garden: Garden,
    guides: Guides,
}

fn mark() -> Vec3<i32> { common::orun::sill::ridge() + Vec3::unit_x() }

impl Stage {
    pub(super) fn pose(&mut self, r: &mut Renderer, pose: &str) -> (&Carrier, Vec3<f32>) {
        let (id, angle) = pose.split_once('-').unwrap();
        let work = angle == "work";
        // Keep the sun and lens fixed across the standing views.
        let facing: Vec3<i32> = match angle {
            "front" | "work" => Vec3::unit_x(),
            "side" => Vec3::unit_y(),
            "back" | "boards" | "charcoal" | "pipes" | "copper" => -Vec3::unit_x(),
            _ => unreachable!(),
        };
        let yaw = (-(facing.x as f32)).atan2(facing.y as f32);
        let feet = mark();
        let pos = crew::centre(feet);
        let figure = match id {
            "001" => {
                let carrier = self.carrier.get_or_insert_with(|| {
                    Carrier::new(
                        r,
                        species::registry()
                            .unwrap()
                            .get(species::DEWGULLET)
                            .unwrap(),
                    )
                });
                carrier.pose_for_guide(r, pos, yaw, work);
                &*carrier
            },
            "002" => {
                use common::orun::work::orders::Product;
                let product = match angle {
                    "boards" => Some(Product::Boards),
                    "charcoal" => Some(Product::Charcoal),
                    "pipes" => Some(Product::Sleeves),
                    "copper" => Some(Product::Copper),
                    _ => None,
                };
                let mut yard = Yard {
                    source: feet + facing * 4,
                    worker: Uuid::nil(),
                    feet,
                    grant: None,
                    job: (work || product.is_some()).then_some(Haul {
                        id: Uuid::nil(),
                        actor: Uuid::nil(),
                        workshop: None,
                        target: feet + facing,
                        epoch: 1,
                        route_revision: 1,
                        cursor: 1,
                        carrying: true,
                        taps: u8::from(work),
                        assembly: None,
                        freight: product.map(|product| {
                            let mut f = crew::Freight::pair(product, None);
                            f.axis = f.pickup_axis(feet + facing, feet);
                            f
                        }),
                        pause: None,
                    }),
                };
                self.builder.update(r, Some(yard), 1.66);
                if let Some(job) = &mut yard.job && work {
                    job.taps += 1;
                    self.builder.update(r, Some(yard), 1.67);
                }
                self.builder.update(r, Some(yard), 1.85);
                self.builder.visible().next().unwrap()
            },
            "055" => self.moltbag.insert(Carrier::moltbag_guide(r, pos, yaw, work)),
            "003" => self.pollinator.pose_for_guide(r, pos, yaw, work),
            "022" | "033" | "034" => self.guides.pose(r, id, pos, yaw, work),
            "004" | "013" | "026" => self.garden.pose(r, id, pos, yaw, work),
            _ => {
                let mut joint = Joint::default();
                let slot = match id {
                    "005" => {
                        if work {
                            joint.bank.siphon = Siphon::Running;
                        }
                        0
                    },
                    "007" => {
                        joint.bank.ridge = work;
                        1
                    },
                    "008" => {
                        if work {
                            joint.bank.seal = Seal::Wet(4);
                        }
                        2
                    },
                    _ => unreachable!(),
                };
                &self.channel.pose_at(r, joint, 1.85, [pos; 3], [yaw; 3])[slot]
            },
        };
        (figure, pos)
    }
}

#[test]
#[ignore = "requires Vulkan and ORUN_FRAME_DIR"]
fn photograph_cargo() {
    let dir = std::path::PathBuf::from(std::env::var_os("ORUN_FRAME_DIR").unwrap());
    let focus = mark().as_::<f32>();
    let look = Vec3::new(0.5, 0.5, 0.79);
    let views = ["guide-002-boards", "guide-002-charcoal", "guide-002-pipes", "guide-002-copper"]
        .map(|name| (name, 0, false, look + Vec3::new(1.9, -1.35, 1.05), look, None));
    capture(&dir, gallery::key(), focus, &views);
}

#[test]
#[ignore = "requires Vulkan and ORUN_FOUNDRY_DIR"]
fn photograph_cast() {
    let output = std::env::var_os("ORUN_FOUNDRY_DIR").unwrap();
    let focus = mark().as_::<f32>();
    let look = Vec3::new(0.5, 0.5, 0.765);
    let mut names = Vec::new();
    for id in ["001", "002", "003", "004", "005", "007", "008", "013", "022", "026", "033", "034", "055"] {
        for pose in ["front", "side", "back", "work"] {
            let offset = if id=="013" && pose=="work" {
                Vec3::new(2.65, -2.9, 1.15)
            } else if id == "055" && pose == "work" {
                Vec3::new(2.35, -2.35, 0.98)
            } else if pose == "work" {
                Vec3::new(1.66, -1.50, 0.55)
            } else {
                Vec3::new(2.12, 0., 0.23)
            };
            names.push((format!("guide-{id}-{pose}"), offset));
        }
    }
    let views = names
        .iter()
        .map(|(name, offset)| (name.as_str(), 0, false, look + *offset, look, None))
        .collect::<Vec<_>>();
    capture(Path::new(&output), gallery::key(), focus, &views);
}
