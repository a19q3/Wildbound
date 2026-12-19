//! Display only committed crew steps. The pile stays anchored while cargo
//! changes parent on pickup, and a paused order never loops the last strike.
use super::*;
use common::orun::crew::{
    self, STEP_MS, Yard,
    caravan::{Leg, Run},
    centre,
};

#[derive(Default)]
pub struct Builder {
    cached: Option<Carrier>,
    sample: Option<Yard>,
    from: Vec3<f32>,
    moved: f32,
    hit: Option<f32>,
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
                pause: run.stalled.then_some(crew::Pause::Obstacle),
                freight: Some(crew::Freight {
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
            self.hit = None;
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
        let t = ((time - self.moved) / interval).clamp(0., 1.);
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
        let face = if t < 1. && delta != Vec3::zero() {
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
        if face.xy() != Vec2::zero() {
            model.yaw = (-face.x).atan2(face.y);
        }
        let root = Mat4::<f32>::rotation_z(model.yaw);
        let tr = Mat4::<f32>::translation_3d;
        let pivot = |at: Vec3<f32>, m: Mat4<f32>| tr(at) * m * tr(-at);
        let breath = (time * 3.8).sin();
        let torso =
            root * tr(Vec3::new(
                0.,
                0.,
                0.012 * breath + 0.044 * stride.abs() - 0.052 * swing,
            )) * pivot(
                Vec3::new(0., 0., 0.48),
                Mat4::rotation_y(0.068 * stride) * Mat4::rotation_x(-0.17 * swing),
            );
        let mut bones = [Mat4::scaling_3d(Vec3::broadcast(0.00001)); 16];
        bones[0] = torso;
        bones[1] = torso
            * pivot(
                Vec3::new(0., 0.1, 0.83),
                Mat4::rotation_x(0.05 * breath - 0.12 * swing),
            );
        if time.rem_euclid(3.89) > 0.12 {
            bones[7] = bones[1];
        }
        for (i, sign) in [-1., 1.].into_iter().enumerate() {
            let wave = stride * sign;
            bones[2 + i] = root * tr(Vec3::new(0., 0.15 * wave, 0.134 * wave.max(0.)));
            let strike = if i == 1 { swing } else { 0. };
            bones[4 + i] = torso
                * tr(Vec3::new(-0.145 * strike, 0.105 * strike, 0.))
                * pivot(
                    Vec3::new(sign * 0.42, 0., 0.65),
                    Mat4::rotation_x(1.15 * strike - 0.23 * wave),
                );
        }
        let pile = tr(centre(y.source) - pos);
        if let Some(run) = run {
            let cargo = if run.leg == Leg::Boards { 10 } else { 10 + usize::from(run.price.logs()) };
            bones[cargo] = torso * tr(Vec3::new(0., -0.456, 0.53));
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
                        torso * tr(Vec3::new(0., -0.456, 0.53))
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
