//! Display only committed crew steps. The pile stays anchored while cargo
//! changes parent on pickup, and a paused order never loops the last strike.
use super::*;
use common::orun::crew::{
    self, STEP_MS, Yard,
    caravan::{Leg, Run, Trail},
    centre,
};

#[derive(Default)]
pub struct Builder {
    cached: Option<Carrier>,
    sample: Option<Yard>,
    caravan: Option<Run>,
    from: Vec3<f32>,
    moved: f32,
    hit: Option<f32>,
    turn_since: Option<f32>,
    lift: Option<(f32, f32, SetDown)>,
}

/// One failed turn, followed by a quiet wait. A new observer sees the
/// resting pose, never a second attempt. The load stays on the same receipt.
#[derive(Clone, Copy, Default)]
struct SetDown {
    down: f32,
    crouch: f32,
    shuffle: f32,
    step: f32,
    look: f32,
}

impl SetDown {
    fn sample(t: f32) -> Self {
        let ease = |start: f32, end: f32| {
            let x = ((t - start) / (end - start)).clamp(0., 1.);
            x * x * (3. - 2. * x)
        };
        let back = ease(0.65, 1.13);
        Self {
            down: ease(0.08, 0.49),
            crouch: ease(0., 0.34) - ease(0.48, 0.76),
            shuffle: 0.055 * ease(0.21, 0.56) - 0.085 * back + 0.06 * ease(1.19, 1.54),
            step: -(back * std::f32::consts::TAU).sin(),
            look: ease(0.43, 0.74) - ease(1.15, 1.63),
        }
    }

    fn lifting(self, t: f32) -> Self {
        let remaining = 1. - (t / 0.34).clamp(0., 1.);
        Self {
            down: self.down * remaining,
            shuffle: self.shuffle * remaining,
            look: self.look * remaining,
            crouch: self.crouch * remaining + self.down * 0.8 * (remaining * std::f32::consts::PI).sin(),
            step: 0.,
        }
    }

    fn ceiling(y: Yard, run: Option<Run>) -> Option<Vec3<i32>> {
        if let Some(r) = run {
            return match r.trail {
                Trail::Turn(p) if r.feet.is_some() => Some(p),
                _ => None,
            };
        }
        let j = y.job?;
        if j.carrying && j.taps == 0 && let Some(crew::Pause::Turn(block)) = j.pause {
            Some(block)
        } else {
            None
        }
    }
}

impl Builder {
    /// The work crew carries five products. The caravan carries one of
    /// three strapped log bundles or a board pair. Each rig fits 16 bones.
    pub(super) fn parts(caravan: bool) -> Vec<Segment> {
        let asset = DotVox::load_expect("voxygen.voxel.orun.wedgeknuckle");
        let vox = asset.read();
        assert_eq!(vox.0.models.len(), 10);
        let loads = DotVox::load_expect("voxygen.voxel.orun.wedge_loads");
        let cargo = loads.read();
        assert_eq!(cargo.0.models.len(), 8);
        let indices: &[usize] = if caravan { &[0, 5, 6, 7] } else { &[0, 1, 2, 3, 4] };
        (0..10)
            .map(|i| Segment::from_vox_model_index(&vox.0, i, None))
            .chain(indices.iter().map(|&i| Segment::from_vox_model_index(&cargo.0, i, None)))
            .collect()
    }

    /// Draw the public trip instead of a second, idle copy at the flag.
    pub(crate) fn pose(state: common::orun::Snapshot) -> Option<Yard> {
        use crew::ArchLeg;
        let mut yard = state.yard?;
        if let Some(run) = state.arch_run {
            yard.feet = run.feet;
            yard.job = Some(crew::Haul {
                id: run.order,
                actor: run.actor,
                workshop: None,
                target: run.bench,
                epoch: state.epoch,
                route_revision: state.revision,
                cursor: run.cursor,
                carrying: run.leg == ArchLeg::Loaded,
                taps: run.taps,
                pause: run.pause,
                freight: Some(crew::Freight {
                    axis: run.axis,
                    product: common::orun::work::orders::Product::Boards,
                    trips: u8::from(run.leg != ArchLeg::Home),
                    beam: Some(common::orun::plank_cells()[1]),
                }),
                assembly: None,
            });
        }
        Some(yard)
    }

    pub(crate) fn select_detail(&mut self, view: View) {
        if let Some(model) = &mut self.cached {
            model.select_detail(view);
        }
    }

    pub fn visible(&self) -> impl Iterator<Item = &Carrier> {
        self.cached.iter().filter(|_| self.sample.is_some())
    }

    pub fn update(&mut self, renderer: &mut Renderer, yard: Option<Yard>, time: f32) {
        self.animate(renderer, yard, time, None);
    }

    pub fn update_caravan(&mut self, renderer: &mut Renderer, run: Option<Run>, time: f32) {
        let yard = run.and_then(|r| {
            Some(Yard {
                worker: r.carrier,
                source: r.farm,
                feet: r.feet?,
                grant: None,
                job: None,
            })
        });
        self.animate(renderer, yard, time, run);
    }

    fn animate(
        &mut self,
        renderer: &mut Renderer,
        yard: Option<Yard>,
        time: f32,
        run: Option<Run>,
    ) {
        let Some(y) = yard else {
            self.sample = None;
            self.caravan = None;
            self.hit = None;
            self.turn_since = None;
            self.lift = None;
            return;
        };
        let model = self.cached.get_or_insert_with(|| {
            let parts = Self::parts(run.is_some());
            Carrier::build_mesh(
                renderer,
                parts,
                48,
                "wildbound:wedgeknuckle".parse().unwrap(),
                true,
            )
        });
        let old = self
            .sample
            .replace(y)
            .filter(|s| s.worker == y.worker && s.source == y.source);
        let previous = std::mem::replace(&mut self.caravan, run);
        let ceiling = SetDown::ceiling(y, run);
        let same = old.is_some_and(|prev| {
            if let Some(r) = run {
                previous.is_some_and(|last| last.order == r.order && last.leg == r.leg)
            } else {
                prev.job.map(|j| j.id) == y.job.map(|j| j.id)
                    && prev.job.is_some_and(|j| j.carrying)
                    && y.job.is_some_and(|j| j.carrying)
            }
        });
        if !same || ceiling.is_some() {
            self.lift = None;
        } else if let Some(start) = self.turn_since {
            self.lift = Some((time, model.yaw, SetDown::sample(time - start)));
        }
        let mut gesture = if let Some(block) = ceiling {
            if !same {
                self.turn_since = Some(time - 2.);
            } else if old.and_then(|y| SetDown::ceiling(y, previous)) != Some(block) {
                self.turn_since = Some(time);
            }
            SetDown::sample(time - self.turn_since.unwrap_or(time))
        } else {
            self.turn_since = None;
            SetDown::default()
        };
        let dest = centre(y.feet);
        if old.is_none_or(|s| s.feet != y.feet) {
            self.from = old
                .filter(|s| centre(s.feet).distance(dest) < 1.5)
                .map_or(dest, |s| centre(s.feet));
            self.moved = time;
        }
        let interval = if run.is_some() {
            1.
        } else {
            STEP_MS as f32 * 0.001
        };
        let mut t = ((time - self.moved) / interval).clamp(0., 1.);
        // Take the same load back up before rotating it through the new
        // opening. Finish at the next server beat, even on a slow frame.
        if let Some((start, _, placed)) = self.lift {
            let phase = ((time - start) / interval).clamp(0., 1.);
            gesture = placed.lifting(phase);
            t = ((t - 0.34) / 0.66).max(0.);
            if phase >= 1. {
                self.lift = None;
            }
        }
        let delta = dest - self.from;
        let pos = self.from + delta * t;
        model.framing = Some((pos, 1.5));
        let stride = if delta != Vec3::zero() && t < 1. {
            (t * std::f32::consts::TAU).sin()
        } else {
            0.
        };
        let tap = y.job.filter(|j| j.pause.is_none() && j.taps > 0);
        if let Some(j) = tap {
            if old
                .and_then(|s| s.job)
                .is_some_and(|prev| prev.id == j.id && prev.taps < j.taps)
            {
                self.hit = Some(time);
            }
        } else {
            self.hit = None;
        }
        let swing = self.hit.map_or(0., |start| {
            let u = ((time - start) / interval).clamp(0., 1.);
            (u * std::f32::consts::PI).sin().powi(2)
        });
        let mut face = if t < 1. && delta != Vec3::zero() {
            delta
        } else if let Some(run) = run {
            centre(run.destination()) - pos
        } else if let Some(j) = y.job {
            let next = match j.freight {
                Some(f) if j.carrying => f.beam.unwrap_or(y.source),
                Some(f) if f.trips == 0 => y.source,
                None if !j.carrying || j.assembly.is_some_and(|a| a.remaining == 0) => y.source,
                _ => j.target,
            };
            centre(next) - pos
        } else if y.feet != y.source {
            centre(y.source) - pos
        } else {
            Vec3::unit_y()
        };
        // Keep a loaded pair square to its last committed stride, even
        // when the flag lies diagonally across a low passage.
        let axis = run.map(|r| r.axis).or_else(|| {
            let j = y.job.filter(|j| j.carrying && j.taps == 0)?;
            Some(j.freight?.axis)
        });
        if let Some(axis) = axis {
            let sign = |v: f32| if v < 0. { -1. } else { 1. };
            face = match axis {
                crew::LoadAxis::Free => face,
                crew::LoadAxis::X => Vec3::unit_x() * sign(if delta.x != 0. { delta.x } else { face.x }),
                crew::LoadAxis::Y => Vec3::unit_y() * sign(if delta.y != 0. { delta.y } else { face.y }),
            };
        }
        if face.xy() != Vec2::zero() {
            let yaw = (-face.x).atan2(face.y);
            model.yaw = if let Some((start, old, _)) = self.lift {
                let turn = (yaw - old).sin().atan2((yaw - old).cos());
                old + turn * (((time - start) / interval - 0.34) / 0.32).clamp(0., 1.)
            } else {
                yaw
            };
        }
        let root = Mat4::<f32>::rotation_z(model.yaw);
        let tr = Mat4::<f32>::translation_3d;
        let pivot = |at: Vec3<f32>, m: Mat4<f32>| tr(at) * m * tr(-at);
        let breath = (time * 3.8).sin();
        let stance = root * tr(Vec3::unit_y() * gesture.shuffle)
            * Mat4::rotation_z(-0.48 * gesture.down);
        let torso =
            stance * tr(Vec3::new(
                0.,
                0.,
                0.012 * breath + 0.044 * stride.abs() - 0.052 * swing - 0.13 * gesture.crouch,
            )) * pivot(
                Vec3::new(0., 0., 0.48),
                Mat4::rotation_y(0.068 * stride) * Mat4::rotation_x(-0.17 * swing + 0.19 * gesture.crouch),
            );
        let mut bones = [Mat4::scaling_3d(Vec3::broadcast(0.00001)); 16];
        bones[0] = torso;
        bones[1] = torso
            * pivot(
                Vec3::new(0., 0.1, 0.83),
                Mat4::rotation_z(-0.56 * gesture.look)
                    * Mat4::rotation_x(0.05 * breath - 0.12 * swing + 0.24 * gesture.look),
            );
        if time.rem_euclid(3.89) > 0.12 {
            bones[7] = bones[1];
        }
        for (i, sign) in [-1., 1.].into_iter().enumerate() {
            let wave = (stride + 0.63 * gesture.step) * sign;
            bones[2 + i] = stance * tr(Vec3::new(0., 0.15 * wave, 0.134 * wave.max(0.)));
            let strike = if i == 1 { swing } else { 0. };
            bones[4 + i] = torso
                * tr(Vec3::new(-0.145 * strike, 0.105 * strike, 0.))
                * pivot(
                    Vec3::new(sign * 0.42, 0., 0.65),
                    Mat4::rotation_x(1.15 * strike - 0.23 * wave - 0.68 * gesture.crouch),
                );
        }
        let pile = tr(centre(y.source) - pos);
        // Contact stays fixed while the boots shuffle under a long load.
        let strapped = if gesture.down > 0. {
            root * tr(Vec3::new(0., -0.456 + 0.10 * gesture.down, 0.53 * (1. - gesture.down)))
        } else {
            torso * tr(Vec3::new(0., -0.456, 0.53))
        };
        if let Some(run) = run {
            let cargo = if run.leg == Leg::Boards { 10 } else { 10 + usize::from(run.price.logs()) };
            bones[cargo] = strapped;
        } else {
            bones[8] = pile;
        }
        if let Some(j) = y.job {
            // A layer of loose spoil marks the striking surface. Only the
            // committed footing in TerrainGrid can support a deck.
            let wood = j.assembly.and_then(|a| a.load).is_some_and(|tile| {
                let cost = tile.cost();
                cost.boards > 0 || cost.logs > 0
            });
            if j.taps > 0 && j.freight.is_none() && !wood {
                let height = 0.65 + 0.15 * f32::from(j.taps);
                bones[9] = tr(centre(j.target) - pos) * Mat4::scaling_3d(Vec3::new(1., 1., height));
            }
            if let Some(f) = j.freight {
                use common::orun::work::orders::Product;
                if j.carrying {
                    let bone = match f.product {
                        Product::Boards => 10,
                        Product::Charcoal => 11,
                        Product::Sleeves => 12,
                        Product::Copper => 13,
                        Product::Cord => 14,
                    };
                    bones[bone] = if let Some(p) = f.beam.filter(|_| j.taps > 0) {
                        // The pair is only a visual until the ledger commits.
                        let lift = 0.08 * f32::from(crew::TAPS - j.taps);
                        tr(centre(p) - pos + Vec3::unit_z() * lift)
                            * Mat4::scaling_3d(Vec3::new(0.81, 1.36, 1.0))
                    } else {
                        strapped
                    };
                }
            } else if wood {
                bones[10] = if j.taps == 0 {
                    torso * tr(Vec3::new(0., -0.456, 0.53))
                } else {
                    let lift = 0.08 * f32::from(crew::TAPS - j.taps);
                    tr(centre(j.target) - pos + Vec3::unit_z() * lift)
                        * Mat4::scaling_3d(Vec3::new(0.81, 1.36, 1.0))
                };
            } else if j.taps == 0 {
                bones[6] = if j.carrying {
                    torso
                } else {
                    pile * tr(Vec3::new(0., -0.23, -0.437))
                };
            }
        }
        let scale = Mat4::scaling_3d(Vec3::broadcast(2. / model.grid as f32));
        let data = bones.map(|m| FigureBoneData::new(m * scale, m.map_cols(Vec4::normalized)));
        renderer.update_consts(&mut model.locals.0, &[FigureLocals::new(
            root,
            Rgb::one(),
            pos,
            Vec2::zero(),
            false,
            1.,
            (Vec3::zero(), 0.),
        )]);
        renderer.update_consts(&mut model.locals.1, &data);
    }
}

#[test]
fn a_failed_turn_sets_the_pair_down_once_and_lifts_before_the_next_stride() {
    let t = SetDown::sample;
    assert_eq!(t(0.).down, 0.);
    assert!(t(0.34).crouch > 0.99);
    let waiting = t(2.);
    assert_eq!(waiting.down, 1.);
    assert!(t(0.55).shuffle > t(1.13).shuffle);
    assert_eq!(waiting.shuffle, t(29.).shuffle);
    assert_eq!(waiting.down, t(29.).down);
    assert_eq!(waiting.look, 0.);
    assert_eq!(waiting.lifting(0.).down, 1.);
    assert!((waiting.lifting(0.17).down - 0.5).abs() < 0.001);
    assert_eq!(waiting.lifting(0.34).down, 0.);
}
