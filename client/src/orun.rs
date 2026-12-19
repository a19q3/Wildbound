//! Orun has one outstanding settlement edit per local player and campaign.
//! A reconnect restores the exact command, even if the new character spawns
//! far from the original target. Only the server can resolve its outcome.
pub mod field;
pub mod nell;
pub mod sounding;
mod register;
mod invitation;
mod care;
mod crew;
pub mod drawing;
pub mod refit;
pub mod salvage;
pub mod service;
pub mod loft;
mod tank;
mod voyage;
mod spring;
mod mist;
pub use mist::MistCard;
mod temper;
mod wing;
pub use wing::WingCard;
mod wild;
pub use wild::WildCard;
pub use spring::SpringCard;
pub use voyage::VoyageCard;
pub(crate) use voyage::CutList;
pub use care::{FlowerCard, NightPlan, NurseryCard, PumpCard, TerraceCard};
mod terrain;
pub mod mill;
use crate::{Client, joyid};
use common::{
    comp::{CharacterState, PresenceKind},
    orun::{self, Command, Intent, Outcome, Profile, Receipt, Update, jug},
    uuid::Uuid,
};
pub use common_net::msg::orun::{
    dew::{Action as DewAction, Dew, Reply, Talk},
    nursery, pollen, pump, terrace,
};
use common_net::msg::{ClientGeneral, OrunStatus, orun::Layer, orun_profile};

pub(crate) struct Carrier {
    previous: Vec3<f32>,
    previous_young: Option<Vec3<f32>>,
    blend_seconds: f32,
    current: Dew,
    received: Instant,
}
pub use invitation::{Invitation, InviteAction};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;
pub(crate) use terrain::TerrainSync;
use tracing::{info, warn};
use vek::Vec3;

pub(crate) fn check_destination(
    advertised: Option<&Profile>,
    campaign: &str,
    solo: Option<&str>,
    selected: Option<String>,
) -> Result<Profile, crate::Error> {
    if common_net::msg::orun::is_solo(campaign) {
        if solo != Some(campaign) || advertised.is_none() {
            return Err(crate::Error::OrunCampaign);
        }
        return check_profile(advertised, campaign, None);
    }
    if solo.is_some() {
        return Err(crate::Error::OrunCampaign);
    }
    check_profile(advertised, campaign, selected)
}

/// Check the exact local profile before asking the player to sign in.
pub(crate) fn check_profile(
    advertised: Option<&Profile>,
    campaign: &str,
    selected: Option<String>,
) -> Result<Profile, crate::Error> {
    let remote = advertised.ok_or(crate::Error::OrunMismatch)?;
    let local = orun_profile(campaign.to_owned());
    if &local != remote {
        return Err(crate::Error::OrunMismatch);
    }
    if selected.is_some_and(|name| name != campaign) {
        return Err(crate::Error::OrunCampaign);
    }
    Ok(local)
}

#[derive(Clone, Copy, Debug)]
pub enum Feedback {
    Syncing,
    Refreshing,
    RoomRecovering,
    HostAway(u8),
    Sending,
    Recovering,
    Storage,
    Spilled,
    Declined,
    Result(Receipt),
}

struct Pending {
    command: Command,
    due: Instant,
    backoff: Duration,
    recovering: bool,
}

impl Pending {
    fn new(command: Command, now: Instant, recovering: bool) -> Self {
        Self {
            command,
            due: now,
            backoff: Duration::from_millis(750),
            recovering,
        }
    }

    fn poll(&mut self, now: Instant, room: OrunStatus) -> Option<Command> {
        if room != OrunStatus::Active || now < self.due {
            return None;
        }
        self.recovering |= self.backoff > Duration::from_millis(750);
        self.due = now + self.backoff;
        self.backoff = (self.backoff * 2).min(Duration::from_secs(4));
        Some(self.command)
    }
}

pub(crate) struct Journal {
    book: field::Book,
    margin: nell::Margin,
    path: PathBuf,
    package: [u8; 32],
    pending: Option<Pending>,
    mill: mill::Counter,
    carrier: Option<(Talk,Instant)>,
    confirmed: Option<Command>,
    feedback: Option<(Instant, Feedback)>,
    trace: bool,
}

impl Journal {
    fn account_path(root: &Path, profile: &Profile, actor: Uuid) -> io::Result<PathBuf> {
        let campaign = &profile.campaign;
        if campaign.is_empty()
            || campaign.len() > 64
            || !campaign
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
            || actor.is_nil()
        {
            return Err(io::Error::other("Invalid Orun account or campaign"));
        }
        Ok(root.join(format!("orun-{campaign}-{actor}.pending")))
    }

    fn open(root: &Path, profile: &Profile, actor: Uuid, now: Instant) -> io::Result<Self> {
        let path = Self::account_path(root, profile, actor)?;
        let mut journal = Self {
            book: field::Book::load(&path),
            margin: nell::Margin::load(&path),
            path,
            package: profile.package,
            pending: None,
            carrier: None,
            mill: Default::default(),
            confirmed: None,
            feedback: None,
            trace: std::env::var_os("ORUN_TRACE").is_some(),
        };
        if let Some(command) = journal.read()? {
            journal.pending = Some(Pending::new(command, now, true));
        }
        journal.restore_mill(now)?;
        journal.carrier = journal.read_carrier()?.map(|talk| (talk, now));
        Ok(journal)
    }

    fn read_carrier(&self) -> io::Result<Option<Talk>> {
        let bytes = match fs::read(self.path.with_extension("dew.pending")) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let (package, talk): ([u8; 32], Talk) = serde_json::from_slice(&bytes)?;
        if !orun::accepts_save(self.package, package)
            || talk.id.is_nil()
            || talk.individual.is_nil()
            || talk.sequence < 0
        {
            return Err(io::Error::other("Incompatible carrier interaction"));
        }
        Ok(Some(talk))
    }

    fn stage_carrier(&mut self, talk: Talk, now: Instant) -> io::Result<()> {
        if self.carrier.is_some() {
            return Ok(());
        }
        let mut file = NamedTempFile::new_in(self.path.parent().unwrap())?;
        serde_json::to_writer(&mut file, &(self.package, talk))?;
        file.as_file().sync_data()?;
        file.persist_noclobber(self.path.with_extension("dew.pending"))
            .map_err(|e| e.error)?;
        if matches!(self.feedback, Some((_, Feedback::Declined))) {
            self.feedback = None;
        }
        self.carrier = Some((talk, now));
        Ok(())
    }

    fn carrier_reply(&mut self, reply: Reply) -> io::Result<()> {
        if let Some((talk, _)) = self.carrier
            && talk.id == reply.id
        {
            self.note_encounter(talk, reply);
            if self.read_carrier()? == Some(talk) {
                fs::remove_file(self.path.with_extension("dew.pending"))?;
            }
            self.carrier = None;
            if talk.care.is_some() && reply.result == common_net::msg::orun::dew::Decision::Declined {
                self.feedback = Some((Instant::now(), Feedback::Declined));
            }
            if self.trace {
                info!(id=%reply.id,revision=reply.revision,result=?reply.result,replay=reply.replay,"carrier reply");
            }
        }
        Ok(())
    }

    fn read(&self) -> io::Result<Option<Command>> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let (package, command): ([u8; 32], Command) = serde_json::from_slice(&bytes)?;
        if !orun::accepts_save(self.package, package) || command.id.is_nil() || command.expected < 0 {
            return Err(io::Error::other("Incompatible pending Orun action"));
        }
        Ok(Some(command))
    }

    fn stage(&mut self, intent: Intent, expected: i64, now: Instant) -> io::Result<()> {
        if self.pending.is_some() || self.confirmed.is_some() {
            return Ok(());
        }
        let command = Command {
            id: Uuid::new_v4(),
            expected,
            intent,
        };
        let mut file = NamedTempFile::new_in(self.path.parent().unwrap())?;
        serde_json::to_writer(&mut file, &(self.package, command))?;
        file.as_file().sync_data()?;
        file.persist_noclobber(&self.path).map_err(|e| e.error)?;
        self.pending = Some(Pending::new(command, now, false));
        self.feedback = None;
        Ok(())
    }

    fn acknowledge(&mut self, receipt: Receipt, now: Instant) -> io::Result<()> {
        let Some(pending) = self.pending.as_mut().filter(|p| p.command.id == receipt.id) else {
            return Ok(());
        };
        if self.trace {
            info!(id=%receipt.id,revision=receipt.revision,outcome=?receipt.outcome,replay=receipt.replay,"orun receipt");
        }
        if matches!(receipt.outcome, Outcome::Busy | Outcome::Unavailable) {
            pending.recovering = true;
            return Ok(());
        }
        // Do not replay a confirmed action in this process even if cleanup
        // failed. A later connection may still retrieve its durable receipt.
        let command = pending.command;
        self.note_work(command.intent, receipt);
        self.confirmed = Some(command);
        self.pending = None;
        self.feedback = Some((now, Feedback::Result(receipt)));
        self.cleanup()
    }

    fn cleanup(&mut self) -> io::Result<()> {
        let Some(command) = self.confirmed else {
            return Ok(());
        };
        if self.read()? == Some(command) {
            fs::remove_file(&self.path)?;
        }
        self.confirmed = None;
        Ok(())
    }

    fn status(&self, now: Instant) -> Option<Feedback> {
        if self.carrier.is_some() {
            return Some(Feedback::Sending);
        }
        if let Some(pending) = &self.pending {
            return Some(if pending.recovering {
                Feedback::Recovering
            } else {
                Feedback::Sending
            });
        }
        self.feedback
            .filter(|(at, _)| now.duration_since(*at) < Duration::from_secs(4))
            .map(|(_, f)| f)
    }
}

impl Client {
    fn in_reach(&self, target: Vec3<f32>) -> bool {
        self.orun.is_some()
            && self
                .position()
                .is_some_and(|p| (p + Vec3::unit_z()).distance(target) <= orun::REACH)
    }

    pub(crate) fn receive_carrier_reply(&mut self, reply: Reply) {
        if let Some(journal) = &mut self.orun_journal
            && let Err(err) = journal.carrier_reply(reply)
        {
            self.storage_error(err, Instant::now());
        }
    }

    pub(crate) fn receive_dew(&mut self, current: Dew) {
        // Follow the observed cadence. A catch-up sample after unloading,
        // or a different individual, must never draw a path across the map.
        let received = Instant::now();
        let blend_seconds = self.orun_dew.as_ref()
            .map(|old| received.duration_since(old.received).as_secs_f32())
            .unwrap_or_default().clamp(1. / 30., 1.);
        let previous = self.dewgullet()
            .filter(|d| d.individual == current.individual && !current.sleeping
                && d.action == current.action && d.pos.distance(current.pos) <= 0.5 + 6. * blend_seconds)
            .map_or(current.pos, |d| d.pos);
        let previous_young = current.family.and_then(|f| {
            let y = f.child?;
            self.dewgullet()?.family?.child.filter(|old| f.night && old.birth.id == y.birth.id
                && old.action == y.action && old.pos.distance(y.pos) <= 0.5 + 6. * blend_seconds)
                .map(|old| old.pos)
        });
        self.orun_dew = Some(Carrier {
            previous_young,
            previous,
            blend_seconds,
            current,
            received,
        });
    }

    pub fn dewgullet(&self) -> Option<Dew> {
        let track = self.orun_dew.as_ref()?;
        if self.orun.is_none() || self.orun_status != OrunStatus::Active {
            return None;
        }
        let mut d = track.current;
        use common_net::msg::orun::voyage::{Port, delta};
        if self.orun_chart.port != Port::Orun {
            if self.orun_chart.passage.as_ref()?.pet()? != d.individual { return None; }
            d.pos = if self.orun_chart.port == Port::Mordane {
                common_net::msg::orun::voyage::furnace::furnace(-1, 12)
            } else { delta(if self.orun_chart.sample.is_some() { 22 } else { 2 }, 17) };
            d.family = None;
            d.service = None;
            d.route_blocked = false;
            return Some(d);
        }
        let t = (track.received.elapsed().as_secs_f32() / track.blend_seconds).min(1.);
        d.pos = track.previous + (d.pos - track.previous) * t;
        if let Some(old) = track.previous_young
            && let Some(y) = d.family.as_mut().and_then(|f| f.child.as_mut())
        {
            y.pos = old + (y.pos - old) * t;
        }
        Some(d)
    }

    // Nursery and pipe readings still arrive while the carrier is at sea.
    pub fn local_carrier(&self) -> Option<Dew> {
        if self.orun_chart.port == common_net::msg::orun::voyage::Port::Orun
            && self.orun_sailings.is_some_and(|b| b.carrier_away)
        {
            return None;
        }
        self.dewgullet()
    }

    pub fn handle_dew(&self, animal: Dew) -> bool {
        if self.orun_chart.port != common_net::msg::orun::voyage::Port::Orun
            || self.orun_sailings.is_some_and(|b| b.carrier_away)
            || self.orun_chart.passage.as_ref().and_then(|t| t.pet()) == Some(animal.individual)
        { return false; }
        // An idle carrier may be standing on the only watering prompt.
        // Keep the host's manual route usable while the drive is down.
        if self.orun_is_host && animal.service.is_some() && let Some(s) = self.orun
            && ((self.at_bed() && s.jug.carried > 0)
                || (self.at_pool() && s.jug.change(Intent::DrawWater).is_some()))
        {
            return false;
        }
        self.uid()
            .and_then(|uid| self.player_list.get(&uid))
            .is_some_and(|p| animal.can_handle(p.uuid))
            && self.position().is_some_and(|p| animal.nearby(p))
    }

    pub fn ring_offset(&self) -> Option<Vec3<f32>> {
        if self.orun_chart.port != common_net::msg::orun::voyage::Port::Orun {
            return None;
        }
        let delta = self.position()? - pump::ring();
        (delta.magnitude() < 8.).then_some(delta)
    }

    pub fn at_pump(&self) -> bool {
        self.orun.is_some() && self.position().is_some_and(|p| {
            (p + Vec3::unit_z()).distance(pump::trough()) <= pump::REACH
        })
    }

    pub fn at_cistern(&self) -> bool {
        self.orun.is_some()
            && self
                .position()
                .is_some_and(common_net::msg::orun::dew::by_tap)
    }

    pub fn at_takeoff(&self) -> bool {
        self.orun.is_some() && self.orun_chart.port == common_net::msg::orun::voyage::Port::Orun
            && self.position().is_some_and(|p| {
                (p + Vec3::unit_z()).distance(pump::takeoff()) <= pump::Control::FitBranch.reach()
            })
    }

    /// Keep ordinary interaction available to a wild encounter until the
    /// keeper deliberately fits the tee. The server prices and places it.
    pub fn tend_takeoff(&mut self) -> bool {
        use common::orun::step::branch::Setting;
        if !self.orun_is_host || !self.at_takeoff() { return false; }
        let (Some(room), Some(p)) = (self.orun, self.orun_pulse()) else { return false };
        let sneak = self.current::<CharacterState>().is_some_and(|s| s.is_stealthy());
        let control = match (p.joint.step.branch.setting, sneak) {
            (Setting::Bare, false) => return false,
            (Setting::Bare, true) if room.fill < 1 => return true,
            (Setting::Bare, true) => pump::Control::FitBranch,
            (_, true) => pump::Control::PackBranch,
            (_, false) => pump::Control::TurnBranch,
        };
        let _ = self.send_msg_err(ClientGeneral::OrunPump(pump::Operate {
            epoch: room.epoch, expected: room.revision, control,
        }));
        true
    }

    pub fn at_plate(&self) -> bool {
        self.orun.is_some() && self.position().is_some_and(|p| {
            (p + Vec3::unit_z()).distance(pump::plate()) <= pump::REACH
        })
    }

    /// Interpolate the last authoritative sample for sound and the needles.
    /// A stalled stream cannot keep playing beats indefinitely.
    pub fn orun_pulse(&self) -> Option<pump::Pulse> {
        let (mut pulse, at) = self.orun_pump?;
        if self.orun.is_none() || self.orun_status != OrunStatus::Active {
            return None;
        }
        pulse.ms = pulse.ms.saturating_add(at.elapsed().as_millis().min(1500) as i64);
        Some(pulse)
    }

    pub fn spring_sill(&self) -> Option<(Vec3<f32>, pump::Joint)> {
        let point = orun::gallery::cell(pump::SILL)?.as_::<f32>() + Vec3::broadcast(0.5);
        (self.position()?.distance(point) <= 14.).then_some((point, self.orun_pulse()?.joint))
    }

    /// The upper cell on the eastern face of the low passage rings hollow
    /// once dug. Backfill restores its original, muffled sound.
    pub fn orun_seam(&self) -> Option<(Vec3<f32>, bool)> {
        let room = self.orun?;
        let seam = orun::gallery::cell(19)?.as_::<f32>() + Vec3::new(1.01, 0.5, 0.5);
        self.in_reach(seam).then_some((seam, orun::gallery::is_open(room.gallery, 19)))
    }

    pub fn at_pool(&self) -> bool { self.in_reach(jug::pool()) }

    pub fn at_bed(&self) -> bool { self.in_reach(jug::bed()) }

    pub fn at_sluice(&self) -> bool { self.in_reach(orun::board()) }

    pub fn at_plank(&self) -> bool { self.in_reach(orun::plank_rim()) }

    pub fn near_arch(&self) -> bool {
        self.orun.is_some()
            && self
                .position()
                .is_some_and(|p| p.distance(orun::plank_rim()) <= 14.)
    }

    pub fn at_orchard(&self) -> bool { self.in_reach(orun::trunk()) }

    fn orun_ready(&self) -> bool {
        let Some(state) = self.orun else { return false };
        let sync = &self.orun_sync;
        if !sync.settled(&state) {
            return false;
        }
        if self.at_orchard() {
            state.route_mm.is_some() && sync.ready(Layer::Orchard, &state)
        } else if self.at_plank() {
            sync.ready(Layer::Tread, &state) && sync.ready(Layer::Splash, &state)
        } else if self.at_pool() {
            sync.ready(Layer::Shallows, &state)
        } else if self.at_bed() {
            sync.ready(Layer::Herbs, &state)
        } else if self.at_sluice() {
            sync.ready(Layer::Spring, &state)
        } else {
            true
        }
    }

    pub fn orun_feedback(&self) -> Option<Feedback> {
        match self.orun_status {
            OrunStatus::HostAway { seconds } => return Some(Feedback::HostAway(seconds)),
            OrunStatus::Recovering => return Some(Feedback::RoomRecovering),
            OrunStatus::Active => {},
        }
        if self.orun_storage_error.is_some() {
            return Some(Feedback::Storage);
        }
        if self.orun_sync.refreshing {
            return Some(Feedback::Refreshing);
        }
        if self.orun_journal.is_none() || !self.orun_ready() {
            return Some(Feedback::Syncing);
        }
        self.orun_journal.as_ref()?.status(Instant::now())
    }

    fn storage_error(&mut self, err: io::Error, now: Instant) {
        if self.orun_storage_error.is_none() {
            warn!(kind=?err.kind(),"Could not read or save pending Orun action");
        }
        self.orun_storage_error = Some(now);
    }

    /// The crosshair supplies the struck block and the empty block on its
    /// near face. Sneak switches to restoring a previously removed voxel.
    pub fn gallery_edit(&self, hit: Vec3<i32>, adjacent: Vec3<i32>) -> Option<orun::gallery::Edit> {
        let state = self.orun?;
        let dig = !self.current::<CharacterState>().is_some_and(|s| s.is_stealthy());
        let edit = orun::gallery::Edit {
            index: orun::gallery::index(if dig { hit } else { adjacent })?,
            dig,
        };
        edit.apply(state.gallery)?;
        self.in_reach(edit.target()?).then_some(edit)
    }

    /// Listed worlds share this one public repair. A private reservation
    /// still belongs to its assigned builder.
    pub fn can_fit_tread(&self) -> bool {
        if self.orun.is_some_and(|s| s.arch_run.is_some()) { return false; }
        match self.orun_builder {
            None => self.orun_land_registry || self.orun_is_host,
            Some(builder) => self.uid().and_then(|uid| self.player_list.get(&uid))
                .is_some_and(|player| player.uuid == builder),
        }
    }

    pub fn can_salvage_tread(&self) -> bool {
        (self.orun_land_registry || self.orun_is_host) && self.orun.is_some_and(|s| s.planked)
    }

    pub fn work_cycle(&self, edit: orun::work::Edit) -> Option<(i64, orun::work::Cycle)> {
        let c = self.orun_sync.patch(edit.pos)?.cycle(edit.pos)?;
        Some((c.left_ms(self.orun_pulse()?.ms), c))
    }

    // An order can remain unfunded. Interaction only requires access to the
    // actual station. The ordinary hand tool still requires a payable bill.
    pub fn can_operate(&self, req: orun::work::orders::Request) -> bool {
        self.orun_is_host || self.orun_workshop.zip(self.crew_player()).is_some_and(|(site, actor)| {
            let prior = self.orun_sync.patch(req.pos).and_then(|p| p.cycle(req.pos)).and_then(|c| c.order);
            req.permitted(site, actor, prior)
        })
    }

    pub fn order_station(&mut self, edit: orun::work::Edit, adjust: bool) -> bool {
        use orun::work::orders::{Action, Mode, Product, Request};
        let Some(room) = self.orun else { return false };
        let Some(product) = self.orun_sync.tile(edit.pos)
            .and_then(|t| Product::select(edit.tile, t)) else { return false };
        let cycle = self.orun_sync.patch(edit.pos).and_then(|p| p.cycle(edit.pos));
        if (!self.orun_is_host && !self.orun_workshop.is_some_and(|site| site.permits_station(edit.pos, product)))
            || !matches!(self.orun_feedback(), None | Some(Feedback::Result(_)))
            || room.tank.is_some_and(|t| t.plan.holds(edit.pos))
        { return !adjust; }
        let sneak = self.current::<CharacterState>().is_some_and(|s| s.is_stealthy());
        let order = cycle.and_then(|c| c.order);
        let (product, action) = if adjust && sneak {
            // The chalk selects the reserve even if this kiln is already
            // running another recipe that shares its fuel.
            (product, Action::SetAside)
        } else if adjust {
            let Some(o) = order.filter(|o| o.can_rush()) else { return false };
            (o.product, Action::Rush)
        } else if let Some(j) = room.yard.and_then(|y| y.job)
            && j.target == edit.pos && j.freight.is_some_and(|f| f.trips > 0)
        {
            if sneak && self.can_dispatch(j.recall()) { self.order_crew(j.recall()); }
            return true;
        } else if room.yard.is_some_and(|y| y.held(edit.pos)) {
            return true;
        } else if let Some(order) = order {
            if sneak {
                if room.yard.is_some_and(|y| y.job.is_none() && y.contains(edit.pos)) {
                    let cmd = orun::crew::Order::Supply {rack:edit.pos, product:order.product};
                    if self.can_dispatch(cmd) { self.order_crew(cmd); }
                }
                return true;
            }
            if order.mode == Mode::Finish { return true; }
            (order.product, Action::Stop)
        } else if cycle.is_some_and(|c| !c.warm()) {
            return true;
        } else if sneak {
            (product, Action::KeepFour)
        } else {
            (product, Action::MakeTwo)
        };
        let req = Request {pos:edit.pos, product, action};
        if !self.can_operate(req) { return !adjust; }
        if let Some(feet) = self.position()
            && req.check(&self.state().terrain(), feet, cycle,
                |p| self.orun_sync.tile(p), |p| self.orun_sync.protected(p)).is_ok()
        {
            self.stage_intent(Intent::Production(req), room.revision);
        }
        true
    }

    fn rack(&self, edit: orun::work::Edit) -> Option<orun::work::orders::Request> {
        use orun::work::orders::{Action, Product, Request};
        let selected = Product::select(edit.tile, self.orun_sync.tile(edit.pos)?)?;
        let cycle = self.orun_sync.patch(edit.pos)?.cycle(edit.pos);
        let active = cycle.and_then(|c| c.order);
        if self.orun_is_host && selected == Product::Boards
            && self.orun?.tank.is_some()
            && self.current::<CharacterState>().is_some_and(|s| s.is_stealthy())
        {
            return Some(Request {pos: edit.pos, product: selected, action: Action::RunSaw});
        }
        let (product, action) = match active {
            Some(o) => {
                let adjustment = o.shutters().filter(|_| {
                    self.current::<CharacterState>().is_some_and(|s| s.is_stealthy())
                });
                (o.product, adjustment.unwrap_or(Action::Collect))
            },
            None if selected == Product::Cord => (selected, Action::MakeTwo),
            None => return None,
        };
        Some(Request {pos: edit.pos, product, action})
    }

    pub fn work_preview(&self, edit: orun::work::Edit) -> Result<(), Outcome> {
        if !self.orun_coverage.includes(edit.pos) {
            return Err(Outcome::OutOfReach);
        }
        let room = self.orun.ok_or(Outcome::Unavailable)?;
        use orun::work::Tile;
        let site = self.orun_sync.tile(edit.pos);
        let shared = self.orun_workshop.is_some_and(|site| site.permits(edit))
            && !(edit.tile == Tile::Sleeve && site == Some(Tile::Kiln))
            && !(edit.tile == orun::work::Tile::Cut
                && !self.orun_workshop.is_some_and(|site| site.timber)
                && matches!(site, Some(Tile::Deck | Tile::Kiln)));
        if !self.orun_is_host && !shared {
            let Some(y) = room.yard else {return Err(Outcome::HostOnly)};
            if !y.contains(edit.pos) { return Err(Outcome::OutsideYard); }
            if !self.crew_player().is_some_and(|id| y.permits(id, edit)) {
                return Err(Outcome::HostOnly);
            }
        }
        let request = self.rack(edit);
        if room.tank.is_some_and(|t| t.plan.holds(edit.pos))
            || (room.yard.is_some_and(|y| y.held(edit.pos))
                && !request.is_some_and(|req| req.action.adjusts()))
        {
            return Err(Outcome::Reserved);
        }
        if !matches!(self.orun_feedback(), None | Some(Feedback::Result(_))) {
            return Err(Outcome::Busy);
        }
        let cycle = self.orun_sync.patch(edit.pos).and_then(|p| p.cycle(edit.pos));
        if let Some(req) = request {
            if !self.can_operate(req) { return Err(Outcome::HostOnly); }
            req.check(&self.state().terrain(), self.position().ok_or(Outcome::Unavailable)?,
                cycle, |p| self.orun_sync.tile(p), |p| self.orun_sync.protected(p))?;
            if req.action == orun::work::orders::Action::RunSaw {
                return req.run_saw(cycle, self.orun_pulse().ok_or(Outcome::Unavailable)?.ms,
                    self.bench_dry(edit.pos), orun::work::Bill::available(room, self.orun_builder.is_some()),
                    room.tank).map(|_| ());
            }
            return if req.action.adjusts() || req.action == orun::work::orders::Action::MakeTwo
                || cycle.and_then(|c| c.order).is_some_and(|o| o.ready > 0) {
                Ok(())
            } else { Err(Outcome::OrderActive) };
        }
        if edit.tile.processes(site) && let Some((ms, c)) = self.work_cycle(edit) {
            if c.blocked { return Err(Outcome::NeedVent); }
            if !c.warm() && ms > 0 { return Err(Outcome::Working); }
        }
        edit.check(&self.state().terrain(), self.position().ok_or(Outcome::Unavailable)?,
            orun::work::Bill::available(room, self.orun_builder.is_some()),
            cycle, |p| self.orun_sync.tile(p), |p| self.orun_sync.protected(p))?;
        if self.local_carrier().is_some_and(|dew| orun::work::occupied(edit.pos, dew.pos))
            || self.dewgullet().and_then(|d| d.family?.child).is_some_and(|y| orun::work::occupied(edit.pos, y.pos)) {
            return Err(Outcome::WorkOccupied);
        }
        Ok(())
    }

    pub fn installed_work(&self, pos: Vec3<i32>) -> Option<orun::work::Tile> {
        self.orun_sync.tile(pos)
    }

    pub fn sample_work(&self, pos: Vec3<i32>) -> orun::work::Tile {
        self.installed_work(pos).unwrap_or(orun::work::Tile::Fill)
    }

    pub fn do_work(&mut self, edit: orun::work::Edit) {
        if let Some(room) = self.orun && self.work_preview(edit).is_ok() {
            let action = self.rack(edit).map_or(Intent::Work(edit), Intent::Production);
            self.stage_intent(action, room.revision);
        }
    }

    pub fn clutch_trail(&self) -> Option<orun::clutch::Trail> {
        let orun::clutch::Nest::Held { keeper, .. } = self.orun_pulse()?.joint.clutch.nest else { return None };
        if self.player_list.get(&self.uid()?)?.uuid != keeper { return None; }
        Some(orun::clutch::Trail::from_feet(self.position()?))
    }

    pub fn west_post(&self) -> bool {
        let post = orun::warning::target();
        self.orun.is_some() && self.position().is_some_and(|p|
            p.x < post.x - 0.5 && (p + Vec3::unit_z()).distance(post) < 6.)
    }

    pub fn sill_action(&self, hit: Vec3<i32>) -> Option<Intent> {
        use orun::sill;
        let room = self.orun?;
        let pulse = self.orun_pulse()?;
        let joint = pulse.joint;
        let epoch = room.epoch;
        let event = joint.events;
        if let Some(high) = self.at_rack(hit) {
            let sneak = self.current::<CharacterState>().is_some_and(|s| s.is_stealthy());
            let task = joint.trial.rack.action(high, joint.clutch.taught(), sneak)?;
            return Some(Intent::TendSill { epoch, event, task });
        }
        let high = hit == orun::clutch::roof();
        if high || hit == orun::clutch::shelf() {
            let pos = self.position()?;
            let target = orun::clutch::target(high);
            if !self.in_reach(target) || (if high { pos.z < target.z - 0.1 } else { !self.west_post() }) {
                return None;
            }
            let keeper = self.player_list.get(&self.uid()?)?.uuid;
            let sneak = self.current::<CharacterState>().is_some_and(|s| s.is_stealthy());
            let task = joint.clutch.action(keeper, high, sneak && self.orun_is_host)?;
            return Some(Intent::TendSill { epoch, event, task });
        }
        if hit == orun::warning::post() && self.west_post() && self.in_reach(orun::warning::target()) {
            let sneak = self.current::<CharacterState>().is_some_and(|s| s.is_stealthy());
            return Some(Intent::TendSill { epoch, event, task: joint.trial.task(pulse.ms, sneak) });
        }
        if hit == sill::ridge() && joint.bank.ridge && self.in_reach(sill::ridge_target()) {
            return Some(Intent::TendSill { epoch, event, task: sill::Task::Scatter });
        }
        if hit != sill::lip() || !joint.exposed || !self.in_reach(sill::brush_target()) {
            return None;
        }
        if self.current::<CharacterState>().is_some_and(|s| s.is_stealthy()) {
            return Some(Intent::TendSill { epoch, event, task: joint.task(room.jug)? });
        }
        (joint.mineral > 0).then_some(Intent::ClearSill { epoch, event, mineral: joint.mineral })
    }

    pub fn orun_interact(&mut self, target: Option<orun::gallery::Edit>, sill_hit: Option<Vec3<i32>>) -> bool {
        let Some(snapshot) = self.orun else {
            return false;
        };
        let sneak = self.current::<CharacterState>().is_some_and(|s| s.is_stealthy());
        if self.tend_kiln(sneak, sill_hit) || self.sail_if_near(sneak) { return true; }
        let at_tap = self.at_cistern();
        if let Some(dew) = self.dewgullet()
            && (at_tap || (self.handle_dew(dew) && (!dew.working || sneak)))
        {
            let mut care = None;
            let install = if at_tap && let Some(card) = self.pump_card() {
                if !matches!(self.orun_feedback(), None | Some(Feedback::Result(_))) {
                    return true;
                }
                let Some(action) = card.action else { return true };
                care = Some(action);
                None
            } else if at_tap {
                if !self.orun_is_host { return true; }
                match (dew.cistern, sneak) {
                    (None, false) if dew.owner.is_some()
                        && snapshot.joinery.free_elbows(snapshot.tank.is_some(), false) > 0 => Some(true),
                    (Some(0), true) => Some(false),
                    _ => return true,
                }
            } else { None };
            let talk = Talk {
                care,
                install,
                id: common::uuid::Uuid::new_v4(),
                individual: dew.individual,
                epoch: snapshot.epoch,
                sequence: dew.sequence,
            };
            let now = Instant::now();
            if let Some(journal) = &mut self.orun_journal
                && let Err(err) = journal.stage_carrier(talk, now)
            {
                self.storage_error(err, now);
            }
            return true;
        }
        let intent = if let Some(hit) = sill_hit {
            let Some(action) = self.sill_action(hit) else { return true };
            let rescue = matches!(action, Intent::TendSill { task, .. } if task.carry());
            let brush = self.orun_land_registry && matches!(action, Intent::ClearSill { .. });
            if !(self.orun_is_host || rescue || brush) || !self.orun_sync.ready(Layer::Gallery(pump::SILL), &snapshot) {
                return true;
            }
            action
        } else if let Some(edit) = target {
            if !(self.orun_is_host || self.orun_land_registry) || !self.orun_sync.ready(Layer::Gallery(edit.index), &snapshot) {
                return true;
            }
            Intent::Gallery(edit)
        } else if self.ring_offset().is_some() && self.position().is_some_and(pump::aligned) {
            if self.orun_is_host && self.orun_pulse().is_some_and(|p| p.sight.is_none()) {
                let _ = self.send_msg_err(ClientGeneral::OrunPump(pump::Operate {
                    expected: snapshot.revision,
                    epoch: snapshot.epoch,
                    control: pump::Control::Sight,
                }));
                return true;
            }
            return false;
        } else if self.at_pump() || self.at_plate() {
            if self.orun_is_host && self.orun_pulse().is_some()
                && matches!(self.orun_feedback(), None | Some(Feedback::Result(_)))
            {
                let sneak = self.current::<CharacterState>().is_some_and(|s| s.is_stealthy());
                let control = match (self.at_plate(), sneak) {
                    (true, false) => pump::Control::Transfer,
                    (true, true) => pump::Control::Brace,
                    (false, true) => pump::Control::Restart,
                    (false, false) => pump::Control::Bowl,
                };
                let _ = self.send_msg_err(ClientGeneral::OrunPump(pump::Operate {
                    expected: snapshot.revision,
                    epoch: snapshot.epoch,
                    control,
                }));
            }
            return true;
        } else if self.at_sluice() {
            if !(self.orun_is_host || self.orun_land_registry) {
                return true;
            }
            Intent::SetSluice {
                diverted: !snapshot.diverted,
            }
        } else if self.at_plank() {
            // Deliberate salvage. An extra tap of Interact after fitting
            // must not remove the new crossing.
            let ready = if snapshot.planked {
                self.can_salvage_tread() && self.current::<CharacterState>()
                    .is_some_and(|s| s.is_stealthy())
            } else {
                self.can_fit_tread() && snapshot.logs > 0
            };
            if !ready {
                return true;
            }
            Intent::SetPlank {
                fitted: !snapshot.planked,
            }
        } else if self.orun_is_host
            && self.at_pool()
            && snapshot.jug.change(Intent::DrawWater).is_some()
        {
            Intent::DrawWater
        } else if self.orun_is_host
            && self.at_bed()
            && snapshot.jug.change(Intent::WaterHerbs).is_some()
        {
            Intent::WaterHerbs
        } else if self.at_orchard() && !snapshot.felled {
            Intent::FellOrchardTree
        } else {
            return false;
        };
        self.stage_intent(intent, snapshot.revision);
        true
    }

    fn stage_intent(&mut self, intent: Intent, revision: i64) {
        if self.orun_status != OrunStatus::Active
            || !self.orun_ready()
            || self.orun_storage_error.is_some()
        {
            return;
        }
        let Some(journal) = &mut self.orun_journal else { return };
        let now = Instant::now();
        if let Err(err) = journal.stage(intent, revision, now) {
            self.storage_error(err, now);
        }
    }

    pub(crate) fn receive_orun(&mut self, update: Update) {
        if self.server_info.orun.is_none() {
            return;
        }
        if self.orun.is_none_or(|old| {
            (old.epoch, old.revision) <= (update.state.epoch, update.state.revision)
        }) {
            if !update.is_host || self.orun.is_some_and(|old| old.epoch != update.state.epoch) {
                self.orun_invitation = Invitation::Idle;
            }
            if self
                .orun
                .is_some_and(|old| update.state.jug.spilled > old.jug.spilled && update.state.jug.carried < old.jug.carried)
                && let Some(journal) = self.orun_journal.as_mut()
            {
                journal.feedback = Some((Instant::now(), Feedback::Spilled));
            }
            self.orun = Some(update.state);
            self.orun_is_host = update.is_host;
            self.orun_land_registry = update.land_registry;
            self.orun_coverage = update.coverage;
            self.orun_workshop = update.workshop;
        }
        if let Some(receipt) = update.receipt
            && let Some(journal) = &mut self.orun_journal
        {
            let now = Instant::now();
            if let Err(err) = journal.acknowledge(receipt, now) {
                self.storage_error(err, now);
            }
        }
    }

    pub(crate) fn tick_orun(&mut self) -> Result<(), crate::Error> {
        self.tick_rinse(Instant::now());
        if self.orun.is_none() || !matches!(self.presence, Some(PresenceKind::Character(_))) {
            self.flower_visit = None;
            return Ok(());
        }
        let now = Instant::now();
        self.flower_visit = self.position()
            .filter(|_| self.orun_status == OrunStatus::Active && self.orun_dew.is_some())
            .and_then(|pos| pollen::Approach::sample(self.flower_visit, pos, now));
        self.orun_invitation.poll(now);
        if let Some(at) = self.orun_storage_error {
            if now.duration_since(at) < Duration::from_secs(4) {
                return Ok(());
            }
            if let Some(journal) = &mut self.orun_journal {
                if let Err(err) = journal.cleanup() {
                    self.storage_error(err, now);
                    return Ok(());
                }
                self.orun_storage_error = None;
            }
        }
        if self.orun_journal.is_none() {
            // The roster may arrive a frame later than the settlement snapshot.
            let Some(identity) = joyid::profile() else {
                return Ok(());
            };
            let Some(profile) = self.server_info.orun.as_ref() else {
                return Ok(());
            };
            if profile.campaign != self.server_info.admission.campaign
                || self
                    .uid()
                    .and_then(|uid| self.player_list.get(&uid))
                    .map(|p| p.uuid)
                    != Some(identity.player)
            {
                return Ok(());
            }
            match Journal::open(&common_base::userdata_dir(), profile, identity.player, now) {
                Ok(journal) => {
                    self.orun_journal = Some(journal);
                    self.orun_storage_error = None;
                },
                Err(err) => {
                    self.storage_error(err, now);
                    return Ok(());
                },
            }
        }
        if self.orun_status == OrunStatus::Active
            && let Some((req,due))=self.orun_journal.as_mut().and_then(|j|j.mill.pending.as_mut())
            && *due <= now
        {
            *due = now + Duration::from_secs(2);
            let message=ClientGeneral::OrunMill(*req);
            self.send_msg_err(message)?;
        }
        self.inspect_crossing();
        if self.orun_status == OrunStatus::Active
            && self.orun_dew.is_some()
            && let Some(journal) = &mut self.orun_journal
            && let Some((talk, due)) = &mut journal.carrier
            && *due <= now
        {
            *due = now + Duration::from_secs(1);
            let message = ClientGeneral::OrunDew(*talk);
            self.send_msg_err(message)?;
        }
        if let Some(journal) = &mut self.orun_journal
            && let Some(pending) = &mut journal.pending
            && let Some(command) = pending.poll(now, self.orun_status)
        {
            if journal.trace {
                info!(id=%command.id,expected=command.expected,intent=?command.intent,retry=pending.recovering,"orun input");
            }
            self.send_msg_err(ClientGeneral::Orun(command))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(cmd: Command, outcome: Outcome, replay: bool) -> Receipt {
        Receipt {
            id: cmd.id,
            outcome,
            replay,
            revision: cmd.expected + 1,
        }
    }

    #[test]
    fn lost_bowl_reply_keeps_the_original_command_across_restart() {
        let root = tempfile::tempdir().unwrap();
        let profile = orun_profile("carrier".into());
        let actor = Uuid::new_v4();
        let now = Instant::now();
        let open = || Journal::open(root.path(), &profile, actor, now).unwrap();
        let talk = Talk {
            care: None,
            install: None,
            id: Uuid::new_v4(),
            individual: Uuid::new_v4(),
            epoch: 7,
            sequence: 18,
        };
        open().stage_carrier(talk, now).unwrap();
        let mut journal = open();
        let mut reply = Reply {
            id: Uuid::new_v4(),
            revision: 2,
            replay: true,
            result: common_net::msg::orun::dew::Decision::Befriend,
        };
        journal.carrier_reply(reply).unwrap();
        assert_eq!(open().carrier.unwrap().0, talk);
        reply.id = talk.id;
        journal.carrier_reply(reply).unwrap();
        assert!(open().carrier.is_none());
    }

    #[test]
    fn silt_build_pending_files_recover_but_do_not_change_login_scope() {
        let root = tempfile::tempdir().unwrap();
        let actor = Uuid::new_v4();
        let room = orun_profile("garden".into());
        let mut old = room.clone();
        old.package = orun::V6_SILT_PACKAGE;
        assert!(check_profile(Some(&old), "garden", None).is_err());
        let now = Instant::now();
        let open = |p: &Profile| Journal::open(root.path(), p, actor, now);
        let mut first = open(&old).unwrap();
        first.stage(Intent::DrawWater, 7, now).unwrap();
        let cmd = first.read().unwrap().unwrap();
        assert_eq!(open(&room).unwrap().read().unwrap(), Some(cmd));
        old.package[0] ^= 1;
        assert!(open(&old).is_err());

        let other = Uuid::new_v4();
        let open = |p: &Profile| Journal::open(root.path(), p, other, now);
        let talk = Talk {
            care: None, install: None, individual: Uuid::new_v4(),
            id: Uuid::new_v4(), epoch: 3, sequence: 12,
        };
        old.package = orun::V6_SILT_PACKAGE;
        open(&old).unwrap().stage_carrier(talk, now).unwrap();
        assert_eq!(open(&room).unwrap().carrier.unwrap().0, talk);
        old.package[0] ^= 1;
        assert!(open(&old).is_err());
    }

    #[test]
    fn a_pending_pipe_from_before_copper_keeps_its_receipt_but_requires_a_current_peer() {
        let dir = tempfile::tempdir().unwrap();
        let actor = Uuid::new_v4();
        let now = Instant::now();
        let current = orun_profile("foundry".into());
        let old = Profile {
            campaign: "foundry".into(),
            protocol: 43,
            package: orun::V6_PACKAGE,
        };
        assert!(check_profile(Some(&old), "foundry", None).is_err());
        let mut journal = Journal::open(dir.path(), &old, actor, now).unwrap();
        let pipe = Intent::Work(orun::work::Edit {
            pos: orun::tank::header() + Vec3::unit_y() + Vec3::unit_z(),
            tile: orun::work::Tile::Sleeve,
        });
        journal.stage(pipe, 31, now).unwrap();
        let sent = journal.read().unwrap().unwrap();
        drop(journal);
        let reopened = Journal::open(dir.path(), &current, actor, now).unwrap();
        let replay = reopened.read().unwrap().unwrap();
        assert_eq!(replay, sent);
        assert_eq!(replay.digest(), sent.digest());
    }

    #[test]
    fn reconnect_replays_exactly_the_selected_parents() {
        let root = tempfile::tempdir().unwrap();
        let actor = Uuid::new_v4();
        let room = orun_profile("garden".into());
        let now = Instant::now();
        let open = || Journal::open(root.path(), &room, actor, now).unwrap();
        let individual = Uuid::new_v4();
        let pair = Talk {
            care: Some(nursery::Care::Pair([individual, Uuid::new_v4()])),
            install: None, individual, id: Uuid::new_v4(), epoch: 3, sequence: 12,
        };
        open().stage_carrier(pair, now).unwrap();
        let mut journal = open();
        assert!(matches!(journal.status(now), Some(Feedback::Sending)));
        journal.stage_carrier(Talk { id: Uuid::new_v4(), ..pair }, now).unwrap();
        assert_eq!(open().carrier.unwrap().0, pair);
        journal.carrier_reply(Reply {
            id: pair.id, revision: 12, replay: true,
            result: common_net::msg::orun::dew::Decision::Incubating,
        }).unwrap();
        assert!(open().carrier.is_none());
    }

    #[test]
    fn in_process_destination_is_bound_to_the_selected_owner() {
        use common_net::msg::orun::solo_campaign;
        let id = solo_campaign(Uuid::new_v4());
        let other = solo_campaign(Uuid::new_v4());
        let profile = orun_profile(id.clone());
        let check =
            |expected| check_destination(Some(&profile), &id, expected, Some("multiplayer".into()));
        assert_eq!(check(Some(&id)).unwrap(), profile);
        assert!(check(None).is_err());
        assert!(check(Some(&other)).is_err());
        assert!(check_destination(None, &id, Some(&id), None).is_err());
        assert!(check_destination(None, "sandbox", Some(&id), None).is_err());
        let mut stale = profile.clone();
        stale.package[0] ^= 1;
        assert!(check_destination(Some(&stale), &id, Some(&id), None).is_err());
    }

    #[test]
    fn room_protocol_and_ticket_scope_are_checked_before_sign_in() {
        let profile = orun_profile("pool".into());
        let mut old = Profile::new("pool".into());
        // Campaign and pending action identity from the last protocol 14 build.
        let original = "d23bfd6311749672bda2fe7b953e82be79c829b4cf954c2798b38492711774bb";
        assert_eq!(profile.package.map(|b| format!("{b:02x}")).concat(), original);
        old.protocol = 14;
        assert_eq!(old.package, profile.package);
        assert_ne!(old.protocol, profile.protocol);
        assert!(check_profile(Some(&old), "pool", None).is_err());
        old.protocol = 5;
        assert!(check_profile(Some(&old), "pool", None).is_err());
        old.protocol = profile.protocol;
        old.package[0] ^= 1;
        assert!(check_profile(Some(&old), "pool", None).is_err());
        assert!(matches!(
            check_profile(Some(&profile), "pool", Some("arch".into())),
            Err(crate::Error::OrunCampaign)
        ));
        assert!(matches!(
            check_profile(Some(&profile), "arch", Some("pool".into())),
            Err(crate::Error::OrunMismatch)
        ));
        assert_eq!(check_profile(Some(&profile), "pool", None).unwrap(), profile);
        assert!(matches!(
            check_destination(None, "sandbox", None, None),
            Err(crate::Error::OrunMismatch)
        ));
    }

    #[test]
    fn reconnect_recovers_only_the_original_players_command() {
        let root = tempfile::tempdir().unwrap();
        let profile = Profile::new("first".into());
        let (actor, other) = (Uuid::new_v4(), Uuid::new_v4());
        let now = Instant::now();
        let open = |profile: &Profile, actor| Journal::open(root.path(), profile, actor, now);
        let mut journal = open(&profile, actor).unwrap();
        journal.stage(Intent::FellOrchardTree, 0, now).unwrap();
        let original = journal
            .pending
            .as_mut()
            .unwrap()
            .poll(now, OrunStatus::Active)
            .unwrap();
        drop(journal);
        assert!(open(&profile, other).unwrap().pending.is_none());
        assert!(
            open(&Profile::new("second".into()), actor)
                .unwrap()
                .pending
                .is_none()
        );
        let mut mismatch = profile.clone();
        mismatch.package[0] ^= 1;
        assert!(open(&mismatch, actor).is_err());
        let mut restored = open(&profile, actor).unwrap();
        assert!(matches!(restored.status(now), Some(Feedback::Recovering)));
        assert_eq!(
            restored
                .pending
                .as_mut()
                .unwrap()
                .poll(now, OrunStatus::Active),
            Some(original)
        );
        restored
            .acknowledge(reply(original, Outcome::Felled, true), now)
            .unwrap();
        assert!(matches!(
            restored.status(now),
            Some(Feedback::Result(Receipt { replay: true, .. }))
        ));
        assert!(restored.status(now + Duration::from_secs(5)).is_none());
        assert!(open(&profile, actor).unwrap().pending.is_none());
    }

    #[test]
    fn protocol_five_watering_journal_recovers_only_player_actions() {
        assert!(serde_json::to_vec(&Intent::Spill).is_err());
        assert!(serde_json::from_str::<Intent>(r#""Spill""#).is_err());
        let dir = tempfile::tempdir().unwrap();
        let profile = orun_profile("upper".into());
        let previous = Profile {
            protocol: 5,
            ..profile.clone()
        };
        let actor = Uuid::new_v4();
        let now = Instant::now();
        let open = || Journal::open(dir.path(), &profile, actor, now).unwrap();
        for (intent, outcome) in [
            (Intent::DrawWater, Outcome::Filled),
            (Intent::WaterHerbs, Outcome::Watered),
        ] {
            let mut journal = Journal::open(dir.path(), &previous, actor, now).unwrap();
            journal.stage(intent, 3, now).unwrap();
            let cmd = journal.read().unwrap().unwrap();
            assert_eq!(cmd.intent, intent);
            drop(journal);
            let mut restored = open();
            assert_eq!(
                restored
                    .pending
                    .as_mut()
                    .unwrap()
                    .poll(now, OrunStatus::Active),
                Some(cmd)
            );
            restored
                .acknowledge(reply(cmd, outcome, true), now)
                .unwrap();
            assert!(open().pending.is_none());
        }
    }

    #[test]
    fn host_absence_and_recovery_pause_even_a_due_retry() {
        let now = Instant::now();
        let command = Command {
            id: Uuid::new_v4(),
            expected: 8,
            intent: Intent::FellOrchardTree,
        };
        let mut pending = Pending::new(command, now, true);
        for seconds in (0..=90).rev() {
            let at = now + Duration::from_secs(90 - u64::from(seconds));
            assert!(pending.poll(at, OrunStatus::HostAway { seconds }).is_none());
        }
        let restored = now + Duration::from_secs(100);
        assert!(pending.poll(restored, OrunStatus::Recovering).is_none());
        assert_eq!(pending.poll(restored, OrunStatus::Active), Some(command));
        assert!(pending.poll(restored, OrunStatus::Active).is_none());
    }

    #[test]
    fn input_spam_and_transient_rejections_preserve_one_id_and_back_off() {
        let root = tempfile::tempdir().unwrap();
        let now = Instant::now();
        let mut j = Journal::open(
            root.path(),
            &Profile::new("race".into()),
            Uuid::new_v4(),
            now,
        )
        .unwrap();
        j.stage(Intent::FellOrchardTree, 8, now).unwrap();
        let first = j
            .pending
            .as_mut()
            .unwrap()
            .poll(now, OrunStatus::Active)
            .unwrap();
        for n in 0..50 {
            j.stage(Intent::SetSluice { diverted: true }, 9, now)
                .unwrap();
            assert_eq!(
                j.pending
                    .as_mut()
                    .unwrap()
                    .poll(now + Duration::from_millis(n), OrunStatus::Active),
                None
            );
        }
        let mut time = now;
        for interval in [750, 1500, 3000, 4000, 4000] {
            let transient = if interval == 750 {
                Outcome::Busy
            } else {
                Outcome::Unavailable
            };
            j.acknowledge(reply(first, transient, false), time).unwrap();
            assert_eq!(j.read().unwrap(), Some(first));
            time += Duration::from_millis(interval);
            let p = j.pending.as_mut().unwrap();
            assert!(
                p.poll(time - Duration::from_millis(1), OrunStatus::Active)
                    .is_none()
            );
            assert_eq!(p.poll(time, OrunStatus::Active), Some(first));
        }
        j.acknowledge(reply(first, Outcome::Stale, false), time)
            .unwrap();
        j.stage(Intent::SetSluice { diverted: true }, 9, time)
            .unwrap();
        let second = j
            .pending
            .as_mut()
            .unwrap()
            .poll(time, OrunStatus::Active)
            .unwrap();
        assert_ne!(second.id, first.id);
        assert_eq!(second.expected, 9);
        j.acknowledge(reply(first, Outcome::Stale, true), time)
            .unwrap();
        assert_eq!(j.read().unwrap(), Some(second));
        j.acknowledge(reply(second, Outcome::Opened, false), time)
            .unwrap();
        assert!(j.read().unwrap().is_none());
    }

    #[test]
    fn failed_or_conflicting_writes_never_send_or_replace_an_action() {
        let root = tempfile::tempdir().unwrap();
        let now = Instant::now();
        let actor = Uuid::new_v4();
        let profile = Profile::new("storage".into());
        let mut j = Journal::open(root.path(), &profile, actor, now).unwrap();
        let mut second = Journal::open(root.path(), &profile, actor, now).unwrap();
        j.stage(Intent::FellOrchardTree, 2, now).unwrap();
        let cmd = j.read().unwrap().unwrap();
        assert!(
            second
                .stage(Intent::SetSluice { diverted: true }, 3, now)
                .is_err()
        );
        assert!(second.pending.is_none());
        assert_eq!(j.read().unwrap().unwrap(), cmd);
        fs::write(&j.path, b"{").unwrap();
        assert!(
            j.acknowledge(reply(cmd, Outcome::Felled, false), now)
                .is_err()
        );
        assert!(j.pending.is_none());
        assert!(j.cleanup().is_err());
        assert!(Journal::open(root.path(), &profile, actor, now).is_err());
        assert_eq!(fs::read(&j.path).unwrap(), b"{");
        fs::write(
            &j.path,
            serde_json::to_vec(&(profile.package, cmd)).unwrap(),
        )
        .unwrap();
        j.cleanup().unwrap();
        assert!(j.read().unwrap().is_none());
    }
}
