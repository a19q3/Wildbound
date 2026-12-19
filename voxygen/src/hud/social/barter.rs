//! The Social panel lists a single bag slot per side. Editing a draft is
//! local. Only the two server-issued offer rows can be confirmed.
use super::{Event, Social, State, TEXT_COLOR, TEXT_COLOR_3};
use crate::hud::util;
use client::Client;
use common::{
    comp::Item,
    trade::{self, Action, Outcome, Request, Terms, Trade},
};
use conrod_core::{
    Colorable, Labelable, Positionable, Sizeable, UiCell, Widget,
    widget::{Button, Text},
};

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Choice {
    meeting: Option<u64>,
    index: usize,
    quantity: u32,
}

pub(in crate::hud) fn notice(client: &Client, open: bool) -> Option<&'static str> {
    if let Some(t) = &client.barter {
        return (!open).then_some(if !t.joined && Some(t.parties[1]) == client.uid() {
            "orun-barter-incoming"
        } else {
            "orun-barter-resume"
        });
    }
    let (outcome, at) = client.barter_notice?;
    (at.elapsed().as_secs() < 5).then_some(match outcome {
        Outcome::Completed => "orun-barter-done",
        Outcome::Cancelled => "orun-barter-cancelled",
        Outcome::Expired => "orun-barter-time",
        Outcome::Busy => "orun-barter-busy",
        Outcome::Changed => "orun-barter-changed",
        Outcome::Full => "orun-barter-full",
        Outcome::Unavailable => "orun-barter-away",
    })
}

fn offered_goods(quantity: u32, name: &str) -> String {
    format!("{quantity} x {name}")
}

pub(super) fn draw(
    panel: &Social<'_>,
    state: &State,
    ui: &mut UiCell<'_>,
    t: &Trade,
    events: &mut Vec<Event>,
) -> Choice {
    let ids = &state.ids;
    let i18n = panel.localized_strings;
    let font = &panel.fonts.cyri;
    let me = usize::from(panel.client.uid() == Some(t.parties[1]));
    let peer = panel
        .client
        .player_list()
        .get(&t.parties[1 - me])
        .map(|p| p.player_alias.as_str())
        .unwrap_or("...");
    let mut choice = if state.choice.meeting == Some(t.key.id) {
        state.choice
    } else {
        Choice {
            meeting: Some(t.key.id),
            index: 0,
            quantity: 1,
        }
    };
    let label = |ui: &mut UiCell<'_>, id, top, text: &str, highlight| {
        Text::new(text)
            .w(268.0)
            .mid_top_with_margin_on(ids.frame, top)
            .center_justify()
            .font_id(font.conrod_id)
            .font_size(font.scale(15))
            .color(if highlight { TEXT_COLOR } else { TEXT_COLOR_3 })
            .set(id, ui);
    };
    let button = |ui: &mut UiCell<'_>, id, top, left, width, text: &str| {
        Button::image(panel.imgs.button)
            .top_left_with_margins_on(ids.frame, top, left)
            .w_h(width, 28.0)
            .hover_image(panel.imgs.button_hover)
            .press_image(panel.imgs.button_press)
            .label(text)
            .label_font_id(font.conrod_id)
            .label_font_size(font.scale(14))
            .label_color(TEXT_COLOR)
            .set(id, ui)
            .was_clicked()
    };
    let mut send = |action| events.push(Event::Barter(Request::Act(t.key, action)));
    label(
        ui,
        ids.peer,
        50.,
        &format!("{} · {peer}", i18n.get_msg("orun-barter")),
        true,
    );
    if button(
        ui,
        ids.cancel,
        410.,
        20.,
        126.,
        &i18n.get_msg("orun-barter-cancel"),
    ) {
        send(Action::Cancel);
    }
    if !t.joined {
        label(
            ui,
            ids.tip,
            169.,
            &i18n.get_msg(if me == 0 {
                "orun-barter-wait"
            } else {
                "orun-barter-question"
            }),
            true,
        );
        if me == 1
            && button(
                ui,
                ids.join,
                410.,
                164.,
                126.,
                &i18n.get_msg("orun-barter-join"),
            )
        {
            send(Action::Join);
        }
        return choice;
    }
    let name = |item: &Item| {
        let (mut title, _) = util::item_text(item, i18n, panel.item_i18n);
        if let Some(n) = util::item_durability(item) {
            title.push_str(&format!("  [{n}/{}]", Item::MAX_DURABILITY));
        }
        title
    };
    for (id, top, i, key) in [
        (ids.give, 85., me, "orun-barter-give"),
        (ids.take, 147., 1 - me, "orun-barter-take"),
    ] {
        let goods = t.offers[i]
            .as_ref()
            .map(|o| offered_goods(o.terms.quantity.get(), &name(&o.item)))
            .unwrap_or_else(|| "-".into());
        label(
            ui,
            id,
            top,
            &format!("{}\n{goods}", i18n.get_msg(key)),
            true,
        );
    }
    let bags = panel.client.inventories();
    let choices: Vec<_> = bags
        .get(panel.client.entity())
        .into_iter()
        .flat_map(|i| i.slots_with_id())
        .filter_map(|(slot, item)| Some((slot, item.as_ref().filter(|i| trade::eligible(i))?)))
        .collect();
    if choices.is_empty() {
        label(ui, ids.tip, 237., &i18n.get_msg("orun-barter-empty"), false);
    } else {
        let count = choices.len();
        choice.index %= count;
        if button(ui, ids.previous, 258., 20., 45., "<") {
            choice.index = (choice.index + count - 1) % count;
            choice.quantity = 1;
        }
        if button(ui, ids.next, 258., 245., 45., ">") {
            choice.index = (choice.index + 1) % count;
            choice.quantity = 1;
        }
        let (slot, item) = choices[choice.index];
        let total = item.amount();
        choice.quantity = choice.quantity.clamp(1, total);
        label(
            ui,
            ids.candidate,
            211.,
            &format!(
                "{}  {}/{}\n{}",
                i18n.get_msg("orun-barter-bag"),
                choice.index + 1,
                count,
                name(item)
            ),
            true,
        );
        if button(ui, ids.less, 258., 71., 32., "-") {
            choice.quantity = choice.quantity.saturating_sub(1).max(1);
        }
        if button(ui, ids.more, 258., 207., 32., "+") {
            choice.quantity = choice.quantity.saturating_add(1).min(total);
        }
        label(
            ui,
            ids.amount,
            263.,
            &format!("{} / {total}", choice.quantity),
            true,
        );
        if button(
            ui,
            ids.stack,
            296.,
            20.,
            126.,
            &i18n.get_msg("orun-barter-stack"),
        ) {
            choice.quantity = total;
        }
        if button(
            ui,
            ids.offer,
            296.,
            164.,
            126.,
            &i18n.get_msg("orun-barter-offer"),
        ) && let Some(terms) = Terms::new(slot, item, choice.quantity)
        {
            send(Action::Offer(terms));
        }
    }
    let tip = if !t.ready() {
        "orun-barter-both"
    } else if t.confirmed[me] {
        "orun-barter-locked"
    } else if t.confirmed[1 - me] {
        "orun-barter-ready"
    } else {
        "orun-barter-check"
    };
    label(ui, ids.ready, 345., &i18n.get_msg(tip), true);
    if t.ready()
        && !t.confirmed[me]
        && button(
            ui,
            ids.confirm,
            410.,
            164.,
            126.,
            &i18n.get_msg("orun-barter-confirm"),
        )
    {
        send(Action::Confirm);
    }
    choice
}

#[test]
fn barter_identifies_each_sealed_shipment_in_the_offer_and_bag() {
    use crate::ui::ice::RawFont;
    use common::{assets::AssetExt, comp::item::ItemI18n, orun::crew::caravan::Waybill, uuid::Uuid};
    use common_net::msg::orun::parcel::Timber;
    use conrod_core::text;

    let names = ItemI18n::new_expect();
    for locale in ["en", "zh-Hans"] {
        let handle = i18n::LocalizationHandle::load_expect(locale);
        let lang = handle.read();
        let face = &lang.fonts()["cyri"];
        let raw = RawFont::load(&face.asset_key).unwrap().cloned();
        let font = text::Font::from_bytes(raw.0).unwrap();
        let scale = text::f32_pt_to_scale(face.scale(15) as f32);
        for (kind, saw) in [(Timber::Log, None), (Timber::Pair, Some(24))] {
            let mut item = Item::new_from_asset_expect(kind.asset());
            let (plain, _) = util::item_text(&item, &lang, &names);
            item.seal_freight(Waybill {
                lot: Uuid::from_u128(0xc08efa21 << 96),
                dispatch: Uuid::from_u128(1),
                origin: 13,
                saw,
                from: 35,
                deliveries: 46,
            });
            let (title, desc) = util::item_text(&item, &lang, &names);
            assert_eq!(title, format!("{plain}  #C08EFA21"));
            let route = desc.lines().last().unwrap();
            for field in ["13", "35", "46"] {
                assert!(route.contains(field), "{locale} {route}");
            }
            assert_eq!(route.contains("24"), saw.is_some(), "{locale} {route}");
            let offer = offered_goods(1, &title);
            let meter = format!("#C08EFA21   {route}");
            let small = text::f32_pt_to_scale(face.scale(13) as f32);
            for (label, size, width) in [(offer, scale, 268), (meter, small, 430)] {
                for glyph in font.layout(&label, size, text::rt::point(0., 0.)) {
                    assert_ne!(glyph.id().0, 0, "{locale} {label}");
                    if let Some(bounds) = glyph.pixel_bounding_box() {
                        assert!(bounds.max.x <= width, "{locale} {label} {bounds:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn barter_buttons_fit_and_both_locales_render() {
    use crate::ui::ice::RawFont;
    use common::assets::AssetExt;
    use conrod_core::text;

    for locale in ["en", "zh-Hans"] {
        let handle = i18n::LocalizationHandle::load_expect(locale);
        let lang = handle.read();
        let face = &lang.fonts()["cyri"];
        let raw = RawFont::load(&face.asset_key).unwrap().cloned();
        let font = text::Font::from_bytes(raw.0).unwrap();
        let scale = text::f32_pt_to_scale(face.scale(15) as f32);
        for suffix in [
            "",
            "-incoming",
            "-resume",
            "-done",
            "-cancelled",
            "-time",
            "-busy",
            "-changed",
            "-full",
            "-away",
            "-cancel",
            "-wait",
            "-question",
            "-join",
            "-give",
            "-take",
            "-bag",
            "-empty",
            "-stack",
            "-offer",
            "-both",
            "-locked",
            "-ready",
            "-check",
            "-confirm",
        ] {
            let key = format!("orun-barter{suffix}");
            let label = lang.get_msg(&key);
            assert!(label != key && !label.contains('{'), "{locale} {key}");
            let button = matches!(
                suffix,
                "" | "-cancel" | "-join" | "-stack" | "-offer" | "-confirm"
            );
            for glyph in font.layout(&label, scale, text::rt::point(0., 0.)) {
                assert_ne!(glyph.id().0, 0, "{locale} {label}");
                if button && let Some(bounds) = glyph.pixel_bounding_box() {
                    assert!(bounds.max.x <= 110, "{locale} {label} {bounds:?}");
                }
            }
        }
    }
}
