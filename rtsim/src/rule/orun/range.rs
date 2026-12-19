//! A feeding range advances once per observed second. The native world owns
//! movement and damage. Only a sampled death removes an individual here.
use common::{comp::quadruped_small::Species, uuid::Uuid};
use serde::{Deserialize, Serialize};
use vek::Vec3;

pub type Point = Vec3<f32>;
const MATURE: u32 = 90;
const SEASON: u32 = 60;
const RULES: u8 = 3;

mod molt;
pub use molt::Chase;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guild {
    pub body: Species,
    pub hunter: bool,
    pub nocturnal: bool,
    pub appetite: u8,
    pub boldness: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cover {
    Open,
    Eave,
    Drip,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    pub at: Point,
    pub food: u8,
    pub moisture: u8,
    pub shelter: u8,
    pub rain: bool,
    pub cover: Cover,
}

impl Patch {
    fn wet(self) -> bool { self.cover == Cover::Drip || (self.rain && self.cover == Cover::Open) }

    fn limit(self) -> u8 {
        self.food
            .min(self.shelter)
            .min(self.moisture.saturating_add(3 * u8::from(self.wet())))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Visitor {
    pub id: Uuid,
    pub at: Point,
    pub quiet: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Sighting {
    pub id: u32,
    pub at: Point,
    /// Zero denotes a confirmed loss. An unseen animal is omitted.
    pub health: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Survey {
    pub night: bool,
    pub patches: Vec<Patch>,
    pub visitors: Vec<Visitor>,
    pub seen: Vec<Sighting>,
    /// Direct player attacks sampled from the native combat system.
    pub strikes: Vec<(u32, Uuid)>,
    pub obscured: Vec<(u32, Uuid)>,
    /// Only complete walks from a live sighting to a sampled bed.
    pub walks: Vec<(u32, Point, u16)>,
}

impl Survey {
    pub fn trace(&mut self, mut distance: impl FnMut(Point, Point) -> Option<u16>) {
        self.walks.clear();
        for s in self.seen.iter().filter(|s| s.health > 0.) {
            for bed in &self.patches {
                if bed.limit() > 0
                    && let Some(n) = distance(s.at, bed.at)
                {
                    self.walks.push((s.id, bed.at, n));
                }
            }
        }
    }

    fn steps(&self, id: u32, at: Point) -> Option<u16> {
        self.walks
            .iter()
            .find(|&&(who, to, _)| who == id && to == at)
            .map(|w| w.2)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Goal {
    Linger,
    CutOff,
    Graze(Point),
    Migrate(Point),
    Flee(Point),
    Stalk(u32),
    Follow(Uuid),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Animal {
    pub id: u32,
    pub parents: Option<[u32; 2]>,
    pub guild: Guild,
    pub age: u32,
    pub hunger: u8,
    pub health: f32,
    pub at: Point,
    pub goal: Goal,
    pub keeper: Option<Uuid>,
    pub chase: Option<Chase>,
    pub molt_ready: u64,
    pub approach: Option<(Uuid, u8)>,
}

impl Animal {
    pub fn young(&self) -> bool { self.age < MATURE }

    pub fn trust(&self) -> u8 {
        if self.rescuer().is_some() {
            2
        } else {
            7 - self.guild.boldness / 2
        }
    }

    pub fn scale(&self) -> f32 {
        let adult = 0.88 + f32::from(self.guild.appetite) * 0.045;
        if self.young() { adult * 0.65 } else { adult }
    }

    fn near(&self, p: Point, radius: f32) -> bool { self.at.distance_squared(p) <= radius * radius }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Herd {
    rules: u8,
    seed: u64,
    pub beat: u64,
    pub animals: Vec<Animal>,
    pub births: u32,
    pub losses: u32,
    pub meals: u64,
    pub hunts: u64,
    pub founders: u32,
    pub beds: Vec<Patch>,
    available: Vec<u8>,
}

fn draw(mut seed: u64) -> u32 {
    seed = (seed ^ (seed >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    seed = (seed ^ (seed >> 27)).wrapping_mul(0x94d049bb133111eb);
    (seed ^ (seed >> 31)) as u32
}

/// Rebuilt from the committed goals on each observed beat. A place is not
/// a withdrawal. A hungry grazer also holds a portion until it arrives.
#[derive(Clone, Copy)]
struct Places {
    free: u8,
    portions: u8,
}

struct Trip {
    animal: usize,
    danger: Option<Point>,
    meal: bool,
    held: Option<usize>,
}

impl Herd {
    pub fn settle(seed: u64, beds: Vec<Patch>, fauna: &[Guild]) -> Option<Self> {
        if beds.len() < 2
            || fauna.is_empty()
            || fauna
                .iter()
                .any(|g| g.boldness > 10 || !(1..=10).contains(&g.appetite))
        {
            return None;
        }
        let mut herd = Self {
            rules: RULES,
            seed,
            beat: 0,
            animals: vec![],
            births: 0,
            losses: 0,
            meals: 0,
            hunts: 0,
            founders: 0,
            available: beds.iter().map(|b| b.food).collect(),
            beds,
        };
        // Colonise the richest banks first, leaving a refuge if possible.
        let mut sites: Vec<_> = (0..herd.beds.len()).collect();
        sites.sort_by_key(|&i| std::cmp::Reverse(herd.beds[i].limit()));
        for (i, guild) in fauna.iter().enumerate() {
            let bed = herd.beds[sites[i % sites.len()]];
            let n = if guild.hunter {
                u8::from(herd.founders >= 3)
            } else if guild.body == Species::Moltbag {
                bed.limit().min(1)
            } else {
                bed.limit().min(3)
            };
            for j in 0..n {
                let roll = draw(seed.wrapping_add(u64::from(herd.founders)));
                let mut kind = *guild;
                kind.boldness = (kind.boldness + (roll % 5) as u8).min(10);
                kind.appetite += (roll / 5 % 3) as u8;
                herd.founders += 1;
                herd.animals.push(Animal {
                    id: herd.founders,
                    parents: None,
                    guild: kind,
                    health: 1.,
                    age: MATURE,
                    hunger: if guild.hunter { 34 } else { 50 },
                    at: if guild.body == Species::Moltbag {
                        bed.at + Vec3::unit_y() * 0.8
                    } else {
                        bed.at + Vec3::unit_x() * (f32::from(j) - 1.) * 0.8
                    },
                    goal: Goal::Linger,
                    keeper: None,
                    approach: None,
                    chase: None,
                    molt_ready: 0,
                });
            }
        }
        (herd.founders > 0).then_some(herd)
    }

    pub fn valid(&self) -> bool {
        self.rules == RULES
            && self.beds.len() == self.available.len()
            && self.beds.len() >= 2
            && self
                .founders
                .checked_add(self.births)
                .and_then(|n| n.checked_sub(self.losses))
                == Some(self.animals.len() as u32)
            && self.animals.windows(2).all(|pair| pair[0].id < pair[1].id)
            && self.animals.iter().all(|a| {
                a.id > 0
                    && a.id <= self.founders + self.births
                    && a.at.into_array().into_iter().all(f32::is_finite)
                    && a.health > 0.
                    && a.health <= 1.
                    && a.guild.boldness <= 10
                    && a.valid_chase(self.beat)
                    && a.parents.is_none_or(|[x, y]| x > 0 && x < y && y < a.id)
                    && a.keeper.is_none_or(|k| {
                        !k.is_nil()
                            && a.approach.is_none()
                            && !self
                                .animals
                                .iter()
                                .any(|b| b.id < a.id && b.keeper == Some(k))
                    })
            })
    }

    /// A missing chunk has no authority to move a bed or reset its forage.
    pub fn advance(&mut self, survey: &Survey) {
        if survey.visitors.is_empty() {
            return;
        }
        self.beat += 1;
        for (i, bed) in self.beds.iter_mut().enumerate() {
            let Some(&reading) = survey.patches.iter().find(|p| p.at == bed.at) else {
                continue;
            };
            *bed = reading;
            let interval = if bed.wet() {
                5
            } else if bed.moisture >= 5 {
                8
            } else {
                16
            };
            self.available[i] =
                (self.available[i] + u8::from(self.beat % interval == 0)).min(bed.food);
        }
        let seen = |id| survey.seen.iter().find(|s| s.id == id);
        self.resolve_chases(survey);
        let mut fed = Vec::new();
        self.animals.retain_mut(|a| {
            let Some(s) = seen(a.id) else {
                a.approach = None;
                return true;
            };
            if s.health <= 0. {
                self.losses += 1;
                if !a.guild.hunter {
                    fed.push((a.id, s.at));
                }
                return false;
            }
            if s.health < a.health {
                a.approach = None;
            }
            a.health = s.health;
            a.at = s.at;
            a.age = a.age.saturating_add(1);
            a.hunger = a.hunger.saturating_add(a.guild.appetite).min(100);
            true
        });
        for (id, point) in fed {
            if let Some(hunter) = self
                .animals
                .iter_mut()
                .find(|a| a.goal == Goal::Stalk(id) && a.near(point, 5.) && seen(a.id).is_some())
            {
                hunter.hunger = 0;
                self.hunts += 1;
            }
        }
        let live = self.animals.clone();
        let claimed: Vec<_> = live.iter().filter_map(|a| a.keeper).collect();
        let focus = Self::focus(&live, survey, &claimed);
        let mut trips = vec![];
        for (i, a) in self.animals.iter_mut().enumerate() {
            if seen(a.id).is_none() {
                if matches!(
                    a.goal,
                    Goal::Migrate(_) | Goal::Graze(_) | Goal::Flee(_) | Goal::CutOff
                ) {
                    a.goal = Goal::Linger;
                }
                continue;
            }
            if a.diverted() {
                a.approach = None;
                a.goal = a.scent().map_or(Goal::Linger, Goal::Migrate);
                continue;
            }
            let nearby = |b: &&Animal| b.id != a.id && seen(b.id).is_some();
            let distance = |b: &&Animal| a.at.distance_squared(b.at) as u32;
            let awake = a.guild.nocturnal == survey.night;
            let prey = live
                .iter()
                .filter(nearby)
                .filter(|b| {
                    !b.guild.hunter
                        && b.keeper.is_none()
                        && a.near(b.at, if awake { 48. } else { 32. })
                })
                .min_by_key(distance);
            let predator = live
                .iter()
                .filter(nearby)
                .filter(|b| {
                    b.guild.hunter
                        && !b.diverted()
                        && b.hunger >= 60
                        && b.keeper.is_none()
                        && a.near(b.at, 13. - f32::from(a.guild.boldness) * 0.6)
                })
                .min_by_key(distance);
            let keeper = a
                .keeper
                .and_then(|k| survey.visitors.iter().find(|v| v.id == k));
            let human = survey
                .visitors
                .iter()
                .filter(|v| a.near(v.at, 5.) && !survey.obscured.contains(&(a.id, v.id)))
                .min_by_key(|v| {
                    (
                        a.rescuer() != Some(v.id),
                        (a.at.distance_squared(v.at) * 100.) as u32,
                        v.id,
                    )
                });
            let threat = if !a.guild.hunter {
                predator
                    .map(|p| p.at)
                    .or_else(|| live.iter().find_map(|b| b.fresh_trail(a.id, self.beat)))
            } else {
                None
            }
            .or_else(|| {
                human
                    .filter(|v| {
                        !v.quiet
                            && a.rescuer() != Some(v.id)
                            && a.keeper.is_none()
                            && a.near(v.at, 5. - f32::from(a.guild.boldness) * 0.32)
                    })
                    .map(|v| v.at)
            });
            if let Some(danger) = threat {
                a.approach = None;
                trips.push(Trip {
                    animal: i,
                    danger: Some(danger),
                    meal: false,
                    held: None,
                });
                continue;
            }
            if let Some(v) = keeper {
                a.goal = Goal::Follow(v.id);
                continue;
            }
            if a.guild.hunter
                && a.hunger >= 60
                && a.keeper.is_none()
                && !a.young()
                && let Some(b) = prey
            {
                a.approach = None;
                a.goal = if a.near(b.at, if awake { 22. } else { 11. }) {
                    Goal::Stalk(b.id)
                } else {
                    Goal::Migrate(b.at)
                };
                continue;
            }
            // Only settled, unclaimed adults accept a quiet approach.
            if let Some(v) = human.filter(|v| focus.contains(&(a.id, v.id))) {
                let count = a.approach.filter(|p| p.0 == v.id).map_or(1, |p| p.1 + 1);
                if count >= a.trust() {
                    a.keeper = Some(v.id);
                    a.chase = None;
                    a.approach = None;
                    a.goal = Goal::Follow(v.id);
                } else {
                    a.approach = Some((v.id, count));
                    a.goal = Goal::Linger;
                }
                continue;
            }
            a.approach = None;
            trips.push(Trip {
                animal: i,
                danger: None,
                meal: !a.guild.hunter && a.hunger >= 50,
                held: None,
            });
        }
        let spare = self.assign(survey, &mut trips);
        if self.beat % u64::from(SEASON) == 0 {
            self.breed(survey, &spare);
        }
    }

    fn assign(&mut self, survey: &Survey, trips: &mut [Trip]) -> Vec<Places> {
        let mut places: Vec<_> = self
            .beds
            .iter()
            .zip(&self.available)
            .map(|(b, &portions)| Places {
                free: b.limit(),
                portions,
            })
            .collect();
        // Honour valid departures before admitting new travellers, even when
        // the returning traveller sorts after the newcomer. A missing route,
        // confirmed loss, hunt or change of intent releases the old booking.
        for trip in trips.iter_mut() {
            let a = &self.animals[trip.animal];
            let to = match a.goal {
                Goal::Graze(p) | Goal::Migrate(p) if trip.danger.is_none() => p,
                Goal::Flee(p) if trip.danger.is_some() => p,
                _ => continue,
            };
            if let Some(i) = self.beds.iter().position(|b| b.at == to)
                && survey.steps(a.id, to).is_some()
                && places[i].free > 0
                && (!trip.meal || places[i].portions > 0)
            {
                trip.held = Some(i);
                places[i].free -= 1;
                places[i].portions -= u8::from(trip.meal);
            }
        }
        for trip in trips {
            let a = &mut self.animals[trip.animal];
            if let Some(i) = trip.held {
                places[i].free += 1;
                places[i].portions += u8::from(trip.meal);
            }
            let mut reachable = false;
            let best = self
                .beds
                .iter()
                .enumerate()
                .filter_map(|(i, b)| {
                    let steps = survey.steps(a.id, b.at)?;
                    reachable = true;
                    if places[i].free == 0
                        || (trip.meal && places[i].portions == 0)
                        || (trip.danger.is_none() && !a.guild.hunter && self.available[i] == 0)
                    {
                        return None;
                    }
                    let score = if let Some(danger) = trip.danger {
                        // A safe ledge must take the animal farther from danger.
                        if b.at.distance_squared(danger) <= a.at.distance_squared(danger) {
                            return None;
                        }
                        i32::from(steps) - 3 * b.at.distance(danger) as i32
                    } else {
                        let penalty = if b.cover == Cover::Drip {
                            45
                        } else if b.wet() && (b.shelter < 4 || (a.young() && a.hunger < 75)) {
                            30
                        } else {
                            0
                        };
                        i32::from(steps) + penalty - i32::from(places[i].portions)
                    };
                    let cost = score - 2 * i32::from(trip.held == Some(i));
                    let tie = draw(
                        self.seed
                            ^ self.beat.rotate_left(17)
                            ^ (u64::from(a.id) << 32)
                            ^ (u64::from(RULES) << 24)
                            ^ i as u64,
                    );
                    Some((cost, tie, i, steps))
                })
                .min();
            let Some((_, _, i, steps)) = best else {
                a.goal = if !reachable && survey.patches.iter().any(|b| b.limit() > 0) {
                    Goal::CutOff
                } else {
                    Goal::Linger
                };
                continue;
            };
            places[i].free -= 1;
            places[i].portions -= u8::from(trip.meal);
            let to = self.beds[i].at;
            a.goal = if trip.danger.is_some() {
                Goal::Flee(to)
            } else if steps <= 2 && a.near(to, 2.8) {
                if trip.meal {
                    self.available[i] -= 1;
                    a.hunger = 0;
                    self.meals += 1;
                }
                Goal::Linger
            } else if steps < 10 {
                Goal::Graze(to)
            } else {
                Goal::Migrate(to)
            };
        }
        places
    }

    fn breed(&mut self, survey: &Survey, spare: &[Places]) {
        // A roaming group still occupies space when it leaves its bed.
        let limit: usize = self.beds.iter().map(|p| usize::from(p.limit())).sum();
        if self.animals.len() >= limit {
            return;
        }
        for (i, bed) in self.beds.iter().enumerate() {
            if spare[i].free == 0 || spare[i].portions < 2 || !survey.patches.contains(bed) {
                continue;
            }
            let here = |a: &&Animal| a.near(bed.at, 5.);
            if self.animals.iter().filter(here).count() >= usize::from(bed.limit()) {
                continue;
            }
            let ready = |a: &&Animal| {
                here(a)
                    && a.keeper.is_none()
                    && !a.young()
                    && !a.guild.hunter
                    && a.guild.nocturnal == survey.night
                    && a.health > 0.7
                    && a.hunger < 75
                    && survey.steps(a.id, bed.at).is_some_and(|n| n <= 5)
                    && matches!(a.goal, Goal::Linger)
            };
            let mut adults = self.animals.iter().filter(ready);
            let Some((x, y)) = adults.clone().find_map(|x| {
                adults.next();
                adults
                    .clone()
                    .find(|y| y.guild.body == x.guild.body)
                    .map(|y| (x, y))
            }) else {
                continue;
            };
            let roll = draw(self.seed ^ self.beat ^ u64::from(x.id));
            let mut guild = x.guild;
            if roll & 1 == 0 {
                guild.boldness = y.guild.boldness;
            }
            if roll & 2 == 0 {
                guild.appetite = y.guild.appetite;
            }
            self.births += 1;
            let child = Animal {
                id: self.founders + self.births,
                parents: Some([x.id, y.id]),
                guild,
                age: 0,
                hunger: 0,
                health: 1.,
                at: x.at,
                keeper: None,
                approach: None,
                chase: None,
                molt_ready: 0,
                goal: Goal::Linger,
            };
            self.available[i] -= 2;
            self.animals.push(child);
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn start() -> (Herd, Survey) {
        let grazer = Guild {
            body: Species::Hare,
            hunter: false,
            nocturnal: false,
            appetite: 2,
            boldness: 3,
        };
        let beds = [0., 12., 24.].map(|x| Patch {
            at: Point::unit_x() * x,
            food: 8,
            moisture: 5,
            shelter: 6,
            rain: false,
            cover: Cover::Open,
        });
        let herd = Herd::settle(5, beds.to_vec(), &[grazer, Guild {
            body: Species::Fox,
            hunter: true,
            ..grazer
        }])
        .unwrap();
        let mut survey = Survey {
            patches: beds.to_vec(),
            visitors: vec![Visitor {
                id: Uuid::from_u128(8),
                at: Vec3::broadcast(50.),
                quiet: false,
            }],
            seen: herd
                .animals
                .iter()
                .map(|a| Sighting {
                    id: a.id,
                    at: a.at,
                    health: 1.,
                })
                .collect(),
            ..Default::default()
        };
        survey.trace(|a, b| Some(a.distance(b).round() as u16));
        (herd, survey)
    }

    #[test]
    fn a_roof_shelters_the_young_but_rain_only_grows_the_exposed_bed() {
        let (mut herd, mut frame) = start();
        frame.seen.truncate(1);
        frame.seen[0].at = frame.patches[0].at;
        for patch in &mut frame.patches {
            patch.rain = true;
        }
        frame.patches[1].cover = Cover::Eave;
        herd.animals[0].age = 0;
        herd.animals[0].hunger = 0;
        herd.animals[0].guild.hunter = false;
        herd.available.fill(1);
        herd.beat = 4;
        herd.advance(&frame);
        let ledge = Goal::Migrate(frame.patches[1].at);
        assert_eq!(herd.animals[0].goal, ledge);
        assert_eq!(herd.available, [2, 1, 2]);

        herd.animals[0].hunger = 75;
        herd.advance(&frame);
        assert_eq!(herd.animals[0].goal, Goal::Linger);
        assert_eq!(herd.meals, 1);
        herd.animals[0].age = MATURE;
        herd.advance(&frame);
        assert_eq!(herd.animals[0].goal, Goal::Linger);
        frame.patches[0].cover = Cover::Drip;
        herd.advance(&frame);
        assert_eq!(herd.animals[0].goal, ledge);
        frame.patches[0].cover = Cover::Open;
        herd.advance(&frame);
        assert_eq!(herd.animals[0].goal, Goal::Linger);
    }

    #[test]
    fn a_single_portion_is_not_claimed_by_three_grazers_and_rain_reopens_the_patch() {
        let (mut herd, mut frame) = start();
        herd.available[0] = 1;
        herd.advance(&frame);
        assert_eq!((herd.meals, herd.available[0]), (1, 0));
        assert_eq!(herd.animals[1].goal, Goal::Migrate(herd.beds[1].at));
        herd.beat = 4;
        let mut dry = herd.clone();
        dry.advance(&frame);
        frame.patches[0].rain = true;
        herd.advance(&frame);
        assert_eq!((dry.meals, herd.meals), (1, 2));
        let frozen = herd.clone();
        frame.visitors.clear();
        herd.advance(&frame);
        assert_eq!(herd, frozen);
    }

    #[test]
    fn a_late_arrival_cannot_take_a_meal_held_across_restore_until_the_road_closes() {
        let (mut herd, mut frame) = start();
        herd.available = vec![0, 1, 1];
        let bank = herd.beds[1].at;
        let hill = herd.beds[2].at;
        frame.seen.retain(|s| s.id == 2);
        herd.advance(&frame);
        assert_eq!(herd.animals[1].goal, Goal::Migrate(bank));
        assert_eq!((herd.meals, herd.available[1]), (0, 1));
        let mut saved: Herd =
            rmp_serde::from_slice(&rmp_serde::to_vec_named(&herd).unwrap()).unwrap();
        frame.seen.push(Sighting {
            id: 1,
            at: bank,
            health: 1.,
        });
        frame.trace(|a, b| Some(a.distance(b).round() as u16));
        for h in [&mut herd, &mut saved] {
            h.advance(&frame);
            assert_eq!(h.animals[0].goal, Goal::Migrate(hill));
            assert_eq!(h.animals[1].goal, Goal::Migrate(bank));
            assert_eq!((h.meals, h.available[1]), (0, 1));
        }
        assert_eq!(herd, saved);
        frame.walks.retain(|&(id, p, _)| !(id == 2 && p == bank));
        herd.advance(&frame);
        assert_eq!(herd.animals[0].goal, Goal::Linger);
        assert_eq!(herd.animals[1].goal, Goal::Migrate(hill));
        assert_eq!((herd.meals, herd.available[1]), (1, 0));
        frame.seen[0].at = hill;
        frame.trace(|a, b| Some(a.distance(b).round() as u16));
        herd.advance(&frame);
        herd.advance(&frame);
        assert_eq!((herd.meals, herd.available[2]), (2, 0));
    }

    #[test]
    fn a_refuge_has_finite_space_and_a_missing_walk_is_not_a_flight_path() {
        let (mut herd, mut frame) = start();
        frame.seen.truncate(3);
        frame.visitors[0].at = Point::zero();
        frame.patches[1].shelter = 1;
        let refuge = frame.patches[1].at;
        frame.trace(|_, b| (b == refuge).then_some(12));
        herd.advance(&frame);
        assert_eq!(
            herd.animals
                .iter()
                .filter(|a| a.goal == Goal::Flee(refuge))
                .count(),
            1
        );
        assert_eq!(herd.meals, 0);
        frame.walks.clear();
        herd.advance(&frame);
        assert!(herd.animals[..3].iter().all(|a| a.goal == Goal::CutOff));
        frame.seen.remove(0);
        frame.trace(|_, b| (b == refuge).then_some(12));
        herd.advance(&frame);
        assert_eq!(herd.animals[0].goal, Goal::Linger);
        assert_eq!(herd.animals[1].goal, Goal::Flee(refuge));
    }

    #[test]
    fn the_nursery_cannot_spend_an_incoming_meal_or_use_a_parent_behind_a_wall() {
        let (mut herd, mut frame) = start();
        herd.beat = u64::from(SEASON - 1);
        herd.available[0] = 2;
        for a in &mut herd.animals[..2] {
            a.hunger = 0;
        }
        frame.seen.truncate(3);
        frame.seen[2].at = herd.beds[1].at;
        frame.trace(|a, b| (b == Point::zero()).then_some(a.distance(b) as u16));
        let mut control = herd.clone();
        let mut separated = herd.clone();
        herd.advance(&frame);
        assert_eq!(herd.animals[2].goal, Goal::Migrate(Point::zero()));
        assert_eq!((herd.births, herd.available[0]), (0, 2));
        frame.seen.pop();
        frame.trace(|a, b| (b == Point::zero()).then_some(a.distance(b) as u16));
        control.advance(&frame);
        assert_eq!((control.births, control.available[0]), (1, 0));
        frame.walks.retain(|w| w.0 != 2);
        separated.advance(&frame);
        assert_eq!((separated.births, separated.available[0]), (0, 2));
    }

    #[test]
    fn flight_and_hunger_use_live_distance_and_a_loss_is_consumed_once() {
        let (mut herd, mut frame) = start();
        frame.seen[3].at = Vec3::unit_y() * 3.;
        herd.animals[3].hunger = 60;
        herd.advance(&frame);
        assert!(matches!(herd.animals[0].goal, Goal::Flee(_)));
        let Goal::Stalk(id) = herd.animals[3].goal else {
            panic!("expected pursuit")
        };
        frame.seen.iter_mut().find(|s| s.id == id).unwrap().health = 0.;
        herd.advance(&frame);
        assert_eq!(herd.animals.last().unwrap().hunger, 0);
        herd.advance(&frame);
        assert_eq!((herd.losses, herd.hunts), (1, 1));
        assert!(herd.valid());
    }

    #[test]
    fn a_disturbance_interrupts_approach_and_one_keeper_cannot_claim_the_whole_group() {
        let (mut herd, mut frame) = start();
        frame.visitors[0].at = herd.animals[0].at;
        frame.visitors[0].quiet = true;
        frame
            .obscured
            .extend(herd.animals.iter().map(|a| (a.id, frame.visitors[0].id)));
        herd.advance(&frame);
        assert!(herd.animals.iter().all(|a| a.approach.is_none()));
        frame.obscured.clear();
        herd.advance(&frame);
        assert!(herd.animals[0].approach.is_some());
        frame.visitors[0].quiet = false;
        herd.advance(&frame);
        assert_eq!(herd.animals[0].approach, None);
        assert!(matches!(herd.animals[0].goal, Goal::Flee(_)));
        frame.visitors[0].quiet = true;
        for _ in 0..9 {
            herd.advance(&frame);
        }
        assert_eq!(
            herd.animals.iter().filter(|a| a.keeper.is_some()).count(),
            1
        );
        assert_eq!(herd.animals[0].goal, Goal::Follow(frame.visitors[0].id));
        assert!(herd.valid());
    }

    #[test]
    fn a_brood_inherits_two_traits_and_survives_a_handoff_without_a_second_birth() {
        let (mut herd, mut frame) = start();
        herd.beat = u64::from(SEASON - 1);
        let mut dry = herd.clone();
        frame.patches[0].moisture = 2;
        dry.advance(&frame);
        assert_eq!(dry.births, 0);
        frame.patches[0].rain = true;
        let mut restored: Herd =
            rmp_serde::from_slice(&rmp_serde::to_vec_named(&herd).unwrap()).unwrap();
        herd.advance(&frame);
        restored.advance(&frame);
        assert_eq!(herd, restored);
        let child = herd.animals.last().unwrap();
        let [x, y] = child.parents.unwrap();
        let parents = [x, y].map(|id| herd.animals.iter().find(|a| a.id == id).unwrap().guild);
        assert!(child.young() && parents.iter().any(|p| p.boldness == child.guild.boldness));
        assert!(parents.iter().any(|p| p.appetite == child.guild.appetite));
        assert_eq!(herd.births, 1);
        assert!(herd.valid());
    }
}
