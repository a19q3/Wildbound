//! Matched-seed coasts. New sites compete for measured water and food.
//! Published addresses never go back through the siting algorithm.
use super::{
    super::drainage::habitat::{Cell, Habitat, Link, Spring, Stock},
    Body, Shell, Specimen, Spine,
};
use sha2::{Digest, Sha256};
use std::{cmp::Reverse, io};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Coast {
    Pelagos,
    Mordane,
    Thess,
    Nivora,
    Vaelora,
    Avarn,
    Pilgrim,
}

impl Specimen {
    /// Keep ALL as the original three-way inheritance experiment.
    pub const FOUNDERS: [Self; 9] = [
        Self::Orun,
        Self::Coast(Coast::Pelagos),
        Self::Coast(Coast::Mordane),
        Self::Coast(Coast::Thess),
        Self::Coast(Coast::Nivora),
        Self::Coast(Coast::Vaelora),
        Self::Coast(Coast::Avarn),
        Self::Iria,
        Self::Coast(Coast::Pilgrim),
    ];
}

pub(super) struct Profile {
    pub(super) name: &'static str,
    pub(super) body: Body,
    pub(super) moisture: f32,
}

impl Coast {
    pub(super) fn profile(self) -> Profile {
        // Pilot values at the same 32 m sampling interval. A coast contributes
        // anatomy, never hand-placed springs, roads or guaranteed trade goods.
        let (name, length, bend, uplift, width, ribs, strength, fracture, heat, moisture) =
            match self {
                Self::Pelagos => (
                    "pelagos", 0.79, 0.19, 0.07, 0.84, 11., 0.43, 0.065, 0.06, 0.26,
                ),
                Self::Mordane => (
                    "mordane", 0.84, -0.06, 0.20, 0.72, 22., 0.95, 0.125, 0.96, -0.18,
                ),
                Self::Thess => (
                    "thess", 0.86, 0.16, 0.10, 0.69, 13., 0.55, 0.072, 0.18, 0.32,
                ),
                Self::Nivora => (
                    "nivora", 0.91, -0.04, 0.21, 0.61, 8., 0.86, 0.079, 0.03, 0.03,
                ),
                Self::Vaelora => (
                    "vaelora", 0.80, 0.17, 0.23, 0.77, 14., 0.97, 0.067, 0.12, -0.04,
                ),
                Self::Avarn => (
                    "avarn", 0.76, -0.18, 0.12, 0.75, 9., 0.79, 0.098, 0.23, -0.21,
                ),
                Self::Pilgrim => (
                    "pilgrim", 0.93, 0.09, 0.15, 0.83, 19., 0.72, 0.044, 0.13, 0.16,
                ),
            };
        Profile {
            name,
            body: Body {
                spine: Spine {
                    length,
                    bend,
                    uplift,
                    inlet: false,
                },
                shell: Shell {
                    width,
                    ribs,
                    strength,
                    fracture,
                    heat,
                },
            },
            moisture,
        }
    }
}

#[derive(Debug, Eq, PartialEq, serde::Serialize)]
pub struct Crossing {
    pub springs: Link,
    pub residents: [u8; 2],
    pub freight: Vec<Cell>,
    pub detour: Vec<Cell>,
}

/// A proposed pair of hamlets. A blocked intake is excluded only at
/// founding. Residents of an occupied site would need repair or supply.
pub fn settle(h: &Habitat, seed: u32, lost: Option<Spring>) -> io::Result<Option<Crossing>> {
    let water = h.pulse(None, None)?;
    let capacity = |s: Spring| {
        let Stock {
            wet,
            forage,
            shelter,
        } = water.stock[&s];
        (wet * 2).min(forage).min(shelter)
    };
    let mut choices = Vec::new();
    for (&link, road) in h.corridors() {
        let [a, b] = link.0;
        if lost.is_some_and(|s| link.0.contains(&s)) || road.path.len() < 3 {
            continue;
        }
        let residents = link.0.map(capacity);
        let support = residents[0].min(residents[1]);
        if support == 0 || h.patches()[&a].seam == h.patches()[&b].seam {
            continue;
        }
        let climb: u32 = road
            .path
            .windows(2)
            .map(|w| h.height_cm(w[0]).abs_diff(h.height_cm(w[1])))
            .sum();
        // Compare equivalent supply and haul cost bands before drawing
        // among comparable candidates. No landscape RNG is advanced.
        let draw = Sha256::new()
            .chain_update(seed.to_le_bytes())
            .chain_update(a.0.to_le_bytes())
            .chain_update(b.0.to_le_bytes())
            .finalize();
        let cost = (road.path.len() - 1) as u32 * 32 + climb / 10;
        choices.push(((Reverse(support), cost / 128, draw), link, residents));
    }
    choices.sort_unstable();
    for (_, springs, residents) in choices {
        let freight = &h.corridors()[&springs].path;
        let cut = freight[freight.len() / 2];
        if let Some(detour) = h.path(springs, Some(cut)) {
            return Ok(Some(Crossing {
                springs,
                residents,
                freight: freight.clone(),
                detour,
            }));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, fs};

    /// Export only measured fields and generated paths. The viewer has
    /// no random draws, movement rules or separate model of the coast.
    fn sample(
        body: Specimen,
        h: &Habitat,
        site: &Crossing,
        alternate: &Crossing,
    ) -> io::Result<serde_json::Value> {
        use super::super::super::drainage::habitat::xy;
        let mut heights = Vec::new();
        let mut cover = Vec::new();
        let mut flow = Vec::new();
        for cell in 0..=u16::MAX {
            // Zero for sea, negative for inland water. Offset land and
            // water by one so the shoreline at datum stays unambiguous.
            let z = 1 + h.height_cm(cell).max(0) / 100;
            heights.push(if h.ocean(cell) {
                0
            } else if h.fresh_water(cell) {
                -z
            } else {
                z
            });
            cover.push(h.cover(cell));
            let [x, y] = xy(cell);
            flow.push(
                h.drainage()
                    .runoff(vek::Vec2::new(x as i32, y as i32))
                    .unwrap(),
            );
        }
        Ok(serde_json::json!({
            "name":body.name(), "anatomy":body.body(), "moisture":body.moisture(),
            "seeds":body.seeds(), "height":heights, "cover":cover, "flow":flow,
            "springs":h.patches().keys().collect::<Vec<_>>(),
            "corridors":h.corridors().len(), "site":site, "alternate":alternate,
            "lost":settle(h, body.seeds().settlement, Some(site.springs.0[0]))?,
        }))
    }

    #[test]
    fn nine_coasts_and_a_child_find_water_and_a_second_road() -> io::Result<()> {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(8)
            .build()
            .unwrap();
        let [_, sea, forge, ..] = Specimen::FOUNDERS;
        let child = forge.cross(sea, 1).unwrap();
        assert_eq!(child.parents(), Some([forge.id(), sea.id()]));
        assert_ne!(child.seeds(), forge.seeds());
        let mut pins = BTreeSet::new();
        let mut bodies = BTreeSet::new();
        let output = std::env::var_os("ORUN_FRONTIER_DIR").map(std::path::PathBuf::from);
        let mut atlas = Vec::new();
        let mut rerouted = 0;
        for body in Specimen::FOUNDERS.into_iter().chain([child]) {
            assert!(body.body().valid());
            assert!(bodies.insert(body.id()));
            if body != child {
                assert_eq!(body.seeds(), Specimen::Orun.seeds());
            }
            let dir = std::env::temp_dir()
                .join(format!("wildbound-coast-{:016x}", rand::random::<u64>()));
            let (h, pin) = Habitat::birth(body, &pool, &dir)?;
            assert!(pins.insert(pin));
            let seed = body.seeds().settlement;
            let site = settle(&h, seed, None)?.unwrap_or_else(|| {
                panic!(
                    "{}: no viable link from {} springs and {} paths",
                    body.name(),
                    h.patches().len(),
                    h.corridors().len()
                )
            });
            let banks = site.springs.0.map(|s| h.patches()[&s].bank);
            for path in [&site.freight, &site.detour] {
                assert_eq!([path[0], *path.last().unwrap()], banks);
                assert!(path.windows(2).all(|w| h.step(w[0], w[1])));
            }
            assert!(!site.detour.contains(&site.freight[site.freight.len() / 2]));
            let lost = site.springs.0[0];
            if let Some(other) = settle(&h, seed, Some(lost))? {
                assert!(!other.springs.0.contains(&lost));
            }
            let (restored, relief) = body.reopen(&body.archive(pin)?)?;
            assert_eq!((restored, relief), (body, pin));
            let frozen = Habitat::reopen(restored, relief, &h.archive()?)?;
            assert_eq!(frozen.digest(), h.digest());
            assert_eq!(settle(&frozen, seed, None)?.as_ref(), Some(&site));
            if body == child {
                frozen.verify(restored, &pool, &dir, relief)?;
            }
            let alternate = settle(&h, seed.wrapping_add(1), None)?.unwrap();
            if output.is_some() {
                atlas.push(sample(body, &h, &site, &alternate)?);
            }
            if alternate.springs != site.springs {
                rerouted += 1;
            }
            println!(
                "coast {}: {} springs, {} corridors, banks {:?}, support {:?}, haul {} steps, \
                 bypass {} steps",
                body.name(),
                h.patches().len(),
                h.corridors().len(),
                banks,
                site.residents,
                site.freight.len() - 1,
                site.detour.len() - 1
            );
            fs::remove_dir_all(dir)?;
        }
        assert!(rerouted > 0);
        if let Some(output) = output {
            fs::create_dir_all(&output)?;
            fs::write(output.join("survey.json"), serde_json::to_vec(&atlas)?)?;
        }
        Ok(())
    }
}
