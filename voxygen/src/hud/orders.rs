//! Hold the existing pet key and use a hotbar binding. Lock the individual
//! at key-down so two companions crossing cannot swap the destination.
use super::{
    Client, EcsEntity, Fonts, GameInput, GlobalState, Hud, Ids, Join, Localization, WinEvent,
    WorldExt,
};
use common::comp::{
    Alignment, CharacterActivity, Pos,
    controller::{ORDER_DISTANCE, PetOrder},
};
use conrod_core::{
    Color, Colorable, Positionable, UiCell, Widget,
    widget::{Rectangle, Text},
};

const KEYS: [(GameInput, PetOrder); 4] = [
    (GameInput::Slot1, PetOrder::Follow),
    (GameInput::Slot2, PetOrder::Hold),
    (GameInput::Slot3, PetOrder::Guard),
    (GameInput::Slot4, PetOrder::Recall),
];

fn nearest(client: &Client, locked: Option<EcsEntity>) -> Option<(EcsEntity, PetOrder, f32)> {
    let uid = client.uid()?;
    let origin = client.position()?;
    let ecs = client.state().ecs();
    (
        &ecs.entities(),
        &ecs.read_storage::<Alignment>(),
        &ecs.read_storage::<CharacterActivity>(),
        &ecs.read_storage::<Pos>(),
    )
        .join()
        .filter_map(|(e, alignment, activity, pos)| {
            let order = activity.range_order?;
            let d = origin.distance(pos.0);
            (*alignment == Alignment::Owned(uid)
                && locked.is_none_or(|id| id == e)
                && d <= ORDER_DISTANCE)
                .then_some((e, order, d))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2).then_with(|| a.0.id().cmp(&b.0.id())))
}

#[derive(Default)]
pub(super) struct Whistle {
    locked: Option<EcsEntity>,
    consumed: [bool; 4],
}

impl Whistle {
    fn input(
        &mut self,
        key: GameInput,
        down: bool,
        target: Option<EcsEntity>,
    ) -> (bool, Option<(EcsEntity, PetOrder)>) {
        if key == GameInput::StayFollow {
            let was = self.locked;
            self.locked = if down { was.or(target) } else { None };
            return (was.is_some() || self.locked.is_some(), None);
        }
        let Some(i) = KEYS.iter().position(|(slot, _)| key == *slot) else {
            return (false, None);
        };
        if self.consumed[i] {
            self.consumed[i] = down;
            return (true, None);
        }
        if down && let Some(id) = self.locked {
            self.consumed[i] = true;
            return (true, Some((id, KEYS[i].1)));
        }
        (false, None)
    }

    pub(super) fn draw(
        &self,
        ui: &mut UiCell<'_>,
        ids: &Ids,
        fonts: &Fonts,
        lang: &Localization,
        client: &Client,
        state: &GlobalState,
    ) {
        let Some((pet, order, distance)) = nearest(client, self.locked) else {
            return;
        };
        let key = |k| {
            state
                .settings
                .controls
                .get_binding(k)
                .map(|b| b.display_string())
                .unwrap_or_default()
        };
        let label = |o| {
            lang.get_msg(match o {
                PetOrder::Follow => "orun-order-follow",
                PetOrder::Hold => "orun-order-hold",
                PetOrder::Guard => "orun-order-guard",
                PetOrder::Recall => "orun-order-recall",
            })
        };
        let open = self.locked.is_some();
        let busy = order == PetOrder::Guard
            && client
                .state()
                .ecs()
                .read_storage::<common::comp::CharacterState>()
                .get(pet)
                .is_some_and(|s| s.is_attack());
        let mode = if busy {
            lang.get_msg("orun-order-intercept")
        } else {
            label(order)
        };
        let status = format!(
            "[{}]  {}   ·   {}   ·   {:.0} m",
            key(GameInput::StayFollow),
            lang.get_msg("orun-order-whistle"),
            mode,
            distance
        );
        Rectangle::fill_with(
            [if open { 552. } else { 318. }, if open { 68. } else { 33. }],
            Color::Rgba(0.95, 0.91, 0.79, 0.96),
        )
        .mid_top_with_margin_on(ui.window, 64.)
        .set(ids.order_paper, ui);
        let mut line = |id, y, s: &str, c| {
            Text::new(s)
                .color(c)
                .font_id(fonts.cyri.conrod_id)
                .font_size(fonts.cyri.scale(16))
                .mid_top_with_margin_on(ids.order_paper, y)
                .graphics_for(ids.order_paper)
                .set(id, ui);
        };
        line(
            ids.order_line,
            7.,
            &status,
            Color::Rgba(0.07, 0.30, 0.25, 1.),
        );
        if open {
            let choices = KEYS
                .map(|(k, o)| format!("[{}] {}", key(k), label(o)))
                .join("     ");
            line(
                ids.order_options,
                37.,
                &choices,
                Color::Rgba(0.43, 0.16, 0.06, 1.),
            );
        }
    }
}

impl Hud {
    pub(crate) fn command_input(&mut self, event: &WinEvent, client: &mut Client) -> bool {
        if matches!(event, WinEvent::Focused(false)) {
            self.orders = Whistle::default();
        }
        let WinEvent::InputUpdate(key, down) = *event else {
            return false;
        };
        if self.typing()
            || self.show.esc_menu
            || self.show.diary
            || self.show.map
            || self.show.bag
            || self.chalk.is_some()
        {
            self.orders.locked = None;
            return false;
        }
        let target = (key == GameInput::StayFollow && down)
            .then(|| nearest(client, None).map(|(e, _, _)| e))
            .flatten();
        let (consumed, action) = self.orders.input(key, down, target);
        if let Some((pet, order)) = action {
            client.set_pet_order(pet, order);
        }
        consumed
    }
}

#[test]
fn orun_orders_capture_one_press_and_never_redirect_during_a_crossing() {
    use specs::{Builder, World};
    let mut world = World::new();
    let a = world.create_entity().build();
    let b = world.create_entity().build();
    let mut input = Whistle::default();
    assert!(!input.input(GameInput::StayFollow, true, None).0);
    assert!(!input.input(GameInput::Slot1, true, None).0);
    assert!(input.input(GameInput::StayFollow, true, Some(a)).0);
    input.input(GameInput::StayFollow, true, Some(b));
    for (key, order) in KEYS {
        assert_eq!(input.input(key, true, None), (true, Some((a, order))));
        assert_eq!(input.input(key, true, None), (true, None));
        assert_eq!(input.input(key, false, None), (true, None));
    }
    input.input(GameInput::Slot4, true, None);
    input.input(GameInput::StayFollow, false, None);
    assert!(input.input(GameInput::Slot4, false, None).0);
    assert!(!input.input(GameInput::Slot4, true, None).0);
}
