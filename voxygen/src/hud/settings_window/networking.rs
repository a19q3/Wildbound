use crate::{
    GlobalState,
    hud::{MENU_BG, TEXT_COLOR, img_ids::Imgs},
    session::settings_change::{Networking as NetworkingChange, Networking::*},
    ui::{ImageSlider, ToggleButton, fonts::Fonts},
};
use conrod_core::{
    Colorable, Labelable, Positionable, Sizeable, Widget, WidgetCommon, color,
    widget::{self, Button, DropDownList, Rectangle, Text, TextEdit},
    widget_ids,
};
use i18n::Localization;

widget_ids! {
    struct Ids {
        window,
        window_r,
        account_title,
        account_help,
        name_bg,
        name_field,
        name_bind,
        guest_title,
        guest_help,
        guest_bg,
        guest_field,
        guest_search,
        guest_confirm,
        guest_reset,
        guest_work,
        terrain_vd_text,
        terrain_vd_slider,
        terrain_vd_value,
        entity_vd_text,
        entity_vd_slider,
        entity_vd_value,
        player_physics_behavior_text,
        player_physics_behavior_list,
        lossy_terrain_compression_button,
        lossy_terrain_compression_label,
        third_party_integrations_title,
        enable_discord_integration_text,
        enable_discord_integration_button
    }
}

#[derive(WidgetCommon)]
pub struct Networking<'a> {
    global_state: &'a GlobalState,
    imgs: &'a Imgs,
    fonts: &'a Fonts,
    localized_strings: &'a Localization,
    client: &'a client::Client,
    #[conrod(common_builder)]
    common: widget::CommonBuilder,
}
impl<'a> Networking<'a> {
    pub fn new(
        global_state: &'a GlobalState,
        imgs: &'a Imgs,
        fonts: &'a Fonts,
        localized_strings: &'a Localization,
        client: &'a client::Client,
    ) -> Self {
        Self {
            global_state,
            imgs,
            fonts,
            localized_strings,
            client,
            common: widget::CommonBuilder::default(),
        }
    }
}

pub struct State {
    ids: Ids,
    name: String,
    guest: String,
}

impl Widget for Networking<'_> {
    type Event = Vec<NetworkingChange>;
    type State = State;
    type Style = ();

    fn init_state(&self, id_gen: widget::id::Generator) -> Self::State {
        State {
            ids: Ids::new(id_gen),
            name: String::new(),
            guest: String::new(),
        }
    }

    fn style(&self) -> Self::Style {}

    fn update(self, args: widget::UpdateArgs<Self>) -> Self::Event {
        common_base::prof_span!("Networking::update");
        let widget::UpdateArgs { state, ui, .. } = args;

        let mut events = Vec::new();

        Rectangle::fill_with(args.rect.dim(), color::TRANSPARENT)
            .xy(args.rect.xy())
            .graphics_for(args.id)
            .scroll_kids()
            .scroll_kids_vertically()
            .set(state.ids.window, ui);
        Rectangle::fill_with([args.rect.w() / 2.0, args.rect.h()], color::TRANSPARENT)
            .top_right()
            .parent(state.ids.window)
            .set(state.ids.window_r, ui);

        // View Distance
        Text::new(&self.localized_strings.get_msg("hud-settings-view_distance"))
            .top_left_with_margins_on(state.ids.window, 10.0, 10.0)
            .font_size(self.fonts.cyri.scale(14))
            .font_id(self.fonts.cyri.conrod_id)
            .color(TEXT_COLOR)
            .set(state.ids.terrain_vd_text, ui);

        let terrain_view_distance = self.global_state.settings.graphics.terrain_view_distance;
        let server_view_distance_limit =
            self.client.server_view_distance_limit().unwrap_or(u32::MAX);
        if let Some(new_val) = ImageSlider::discrete(
            terrain_view_distance,
            1,
            client::MAX_SELECTABLE_VIEW_DISTANCE,
            self.imgs.slider_indicator,
            self.imgs.slider,
        )
        .w_h(104.0, 22.0)
        .down_from(state.ids.terrain_vd_text, 8.0)
        .track_breadth(12.0)
        .slider_length(10.0)
        .soft_max(server_view_distance_limit)
        .pad_track((5.0, 5.0))
        .set(state.ids.terrain_vd_slider, ui)
        {
            events.push(NetworkingChange::AdjustTerrainViewDistance(new_val));
        }

        Text::new(&if terrain_view_distance <= server_view_distance_limit {
            format!("{terrain_view_distance}")
        } else {
            format!("{terrain_view_distance} ({server_view_distance_limit})")
        })
        .right_from(state.ids.terrain_vd_slider, 8.0)
        .font_size(self.fonts.cyri.scale(14))
        .font_id(self.fonts.cyri.conrod_id)
        .color(TEXT_COLOR)
        .set(state.ids.terrain_vd_value, ui);

        // Entity View Distance
        Text::new(
            &self
                .localized_strings
                .get_msg("hud-settings-entity_view_distance"),
        )
        .down_from(state.ids.terrain_vd_slider, 10.0)
        .font_size(self.fonts.cyri.scale(14))
        .font_id(self.fonts.cyri.conrod_id)
        .color(TEXT_COLOR)
        .set(state.ids.entity_vd_text, ui);

        let soft_entity_vd_max = server_view_distance_limit.min(terrain_view_distance);
        let entity_view_distance = self.global_state.settings.graphics.entity_view_distance;
        if let Some(new_val) = ImageSlider::discrete(
            entity_view_distance,
            1,
            client::MAX_SELECTABLE_VIEW_DISTANCE,
            self.imgs.slider_indicator,
            self.imgs.slider,
        )
        .w_h(104.0, 22.0)
        .down_from(state.ids.entity_vd_text, 8.0)
        .track_breadth(12.0)
        .slider_length(10.0)
        .soft_max(soft_entity_vd_max)
        .pad_track((5.0, 5.0))
        .set(state.ids.entity_vd_slider, ui)
        {
            events.push(NetworkingChange::AdjustEntityViewDistance(new_val));
        }

        Text::new(&if entity_view_distance <= soft_entity_vd_max {
            format!("{entity_view_distance}")
        } else {
            format!("{entity_view_distance} ({soft_entity_vd_max})")
        })
        .right_from(state.ids.entity_vd_slider, 8.0)
        .font_size(self.fonts.cyri.scale(14))
        .font_id(self.fonts.cyri.conrod_id)
        .color(TEXT_COLOR)
        .set(state.ids.entity_vd_value, ui);

        // Player physics behavior
        Text::new(
            &self
                .localized_strings
                .get_msg("hud-settings-player_physics_behavior"),
        )
        .down_from(state.ids.entity_vd_slider, 8.0)
        .font_size(self.fonts.cyri.scale(14))
        .font_id(self.fonts.cyri.conrod_id)
        .color(TEXT_COLOR)
        .set(state.ids.player_physics_behavior_text, ui);

        let player_physics_selected = self
            .global_state
            .settings
            .networking
            .player_physics_behavior as usize;

        if let Some(clicked) = DropDownList::new(
            &["Client-authoritative", "Server-authoritative"],
            Some(player_physics_selected),
        )
        .w_h(200.0, 30.0)
        .color(MENU_BG)
        .label_color(TEXT_COLOR)
        .label_font_id(self.fonts.cyri.conrod_id)
        .down_from(state.ids.player_physics_behavior_text, 8.0)
        .set(state.ids.player_physics_behavior_list, ui)
        {
            match clicked {
                0 => events.push(ChangePlayerPhysicsBehavior {
                    server_authoritative: false,
                }),
                _ => events.push(ChangePlayerPhysicsBehavior {
                    server_authoritative: true,
                }),
            }
        }

        // Lossy terrain compression
        Text::new(
            &self
                .localized_strings
                .get_msg("hud-settings-lossy_terrain_compression"),
        )
        .font_size(self.fonts.cyri.scale(14))
        .font_id(self.fonts.cyri.conrod_id)
        .right_from(state.ids.player_physics_behavior_text, 64.0)
        .color(TEXT_COLOR)
        .set(state.ids.lossy_terrain_compression_label, ui);

        let lossy_terrain_compression = ToggleButton::new(
            self.global_state
                .settings
                .networking
                .lossy_terrain_compression,
            self.imgs.checkbox,
            self.imgs.checkbox_checked,
        )
        .w_h(18.0, 18.0)
        .right_from(state.ids.lossy_terrain_compression_label, 10.0)
        .hover_images(self.imgs.checkbox_mo, self.imgs.checkbox_checked_mo)
        .press_images(self.imgs.checkbox_press, self.imgs.checkbox_checked)
        .set(state.ids.lossy_terrain_compression_button, ui);

        if self
            .global_state
            .settings
            .networking
            .lossy_terrain_compression
            != lossy_terrain_compression
        {
            events.push(NetworkingChange::ToggleLossyTerrainCompression(
                lossy_terrain_compression,
            ));
        }

        #[cfg(feature = "discord")]
        {
            // Third party integrations
            Text::new(
                &self
                    .localized_strings
                    .get_msg("hud-settings-third_party_integrations"),
            )
            .down_from(state.ids.player_physics_behavior_list, 16.0)
            .font_size(self.fonts.cyri.scale(18))
            .font_id(self.fonts.cyri.conrod_id)
            .color(TEXT_COLOR)
            .set(state.ids.third_party_integrations_title, ui);

            // Toggle Discord integration
            let enable_discord_integration = ToggleButton::new(
                self.global_state
                    .settings
                    .networking
                    .enable_discord_integration,
                self.imgs.checkbox,
                self.imgs.checkbox_checked,
            )
            .w_h(18.0, 18.0)
            .down_from(state.ids.third_party_integrations_title, 8.0)
            .hover_images(self.imgs.checkbox_mo, self.imgs.checkbox_checked_mo)
            .press_images(self.imgs.checkbox_press, self.imgs.checkbox_checked)
            .set(state.ids.enable_discord_integration_button, ui);

            if self
                .global_state
                .settings
                .networking
                .enable_discord_integration
                != enable_discord_integration
            {
                events.push(ToggleDiscordIntegration(
                    !self
                        .global_state
                        .settings
                        .networking
                        .enable_discord_integration,
                ));
            }

            Text::new(
                &self
                    .localized_strings
                    .get_msg("hud-settings-enable_discord_integration"),
            )
            .right_from(state.ids.enable_discord_integration_button, 10.0)
            .font_size(self.fonts.cyri.scale(14))
            .font_id(self.fonts.cyri.conrod_id)
            .graphics_for(state.ids.enable_discord_integration_button)
            .color(TEXT_COLOR)
            .set(state.ids.enable_discord_integration_text, ui);
        }

        if let Some(profile) = client::joyid::profile() {
            use client::joyid::NameStatus;
            #[cfg(feature = "discord")]
            let anchor = state.ids.enable_discord_integration_button;
            #[cfg(not(feature = "discord"))]
            let anchor = state.ids.player_physics_behavior_list;
            let title = self.localized_strings.get_msg_ctx(
                "orun-account",
                &i18n::fluent_args! { "name" => profile.name.as_str() },
            );
            let title = format!("{title} · #{:08x}", profile.player.as_fields().0);
            Text::new(&title)
                .down_from(anchor, 24.0)
                .font_size(self.fonts.cyri.scale(18))
                .font_id(self.fonts.cyri.conrod_id)
                .color(TEXT_COLOR)
                .set(state.ids.account_title, ui);
            let help = match profile.status {
                NameStatus::Named => "orun-name-bound",
                NameStatus::Saved => "orun-name-saved",
                NameStatus::Saving => "orun-name-saving",
                NameStatus::Retry => "orun-name-retry",
                NameStatus::Unnamed => "orun-name-hint",
            };
            Text::new(&self.localized_strings.get_msg(help))
                .down_from(state.ids.account_title, 8.0)
                .w(args.rect.w() - 40.0)
                .font_size(self.fonts.cyri.scale(14))
                .font_id(self.fonts.cyri.conrod_id)
                .color(TEXT_COLOR)
                .set(state.ids.account_help, ui);
            if matches!(profile.status, NameStatus::Unnamed | NameStatus::Retry) {
                Rectangle::fill([252.0, 30.0])
                    .down_from(state.ids.account_help, 10.0)
                    .color(color::rgba(0.0, 0.0, 0.0, 0.7))
                    .set(state.ids.name_bg, ui);
                if let Some(name) = TextEdit::new(&state.name)
                    .middle_of(state.ids.name_bg)
                    .w_h(236.0, 20.0)
                    .font_id(self.fonts.cyri.conrod_id)
                    .font_size(self.fonts.cyri.scale(14))
                    .color(TEXT_COLOR)
                    .set(state.ids.name_field, ui)
                    && !name.contains(['\n', '\r'])
                    && name.chars().count() <= 24
                    && name.len() <= 32
                {
                    state.update(|s| s.name = name);
                }
                if Button::image(self.imgs.button)
                    .hover_image(self.imgs.button_hover)
                    .press_image(self.imgs.button_press)
                    .w_h(120.0, 30.0)
                    .right_from(state.ids.name_bg, 8.0)
                    .label(&self.localized_strings.get_msg("orun-name-bind"))
                    .label_font_size(self.fonts.cyri.scale(14))
                    .label_color(TEXT_COLOR)
                    .label_font_id(self.fonts.cyri.conrod_id)
                    .set(state.ids.name_bind, ui)
                    .was_clicked()
                {
                    self.global_state
                        .tokio_runtime
                        .spawn(client::joyid::choose_name(
                            profile.player,
                            state.name.clone(),
                        ));
                }
            }
            let Some(invite) = self.client.orun_invitation() else {
                return events;
            };
            use client::orun::{Invitation, InviteAction};
            let anchor = if matches!(profile.status, NameStatus::Unnamed | NameStatus::Retry) {
                state.ids.name_bg
            } else {
                state.ids.account_help
            };
            let text = self.localized_strings;
            let font = &self.fonts.cyri;
            Text::new(&text.get_msg("orun-visitor-title"))
                .down_from(anchor, 24.0)
                .font_size(font.scale(18))
                .font_id(font.conrod_id)
                .color(TEXT_COLOR)
                .set(state.ids.guest_title, ui);
            let help = match invite {
                Invitation::Idle => text.get_msg("orun-visitor-help"),
                Invitation::Searching(_) => text.get_msg("orun-visitor-searching"),
                Invitation::Missing => text.get_msg("orun-visitor-missing"),
                Invitation::Review(id, name) => text.get_msg_ctx(
                    "orun-visitor-review",
                    &i18n::fluent_args! { "name" => name.as_str(), "id" => format!("{:08x}", id.as_fields().0) },
                ),
                Invitation::Sending(..) => text.get_msg("orun-visitor-sending"),
                Invitation::Allowed(_, name) => text.get_msg_ctx(
                    "orun-visitor-allowed",
                    &i18n::fluent_args! { "name" => name.as_str() },
                ),
                Invitation::Full => text.get_msg("orun-visitor-full"),
                Invitation::Retry => text.get_msg("orun-visitor-retry"),
            };
            Text::new(&help)
                .down_from(state.ids.guest_title, 8.0)
                .w(args.rect.w() - 40.0)
                .font_size(font.scale(14))
                .font_id(font.conrod_id)
                .color(TEXT_COLOR)
                .set(state.ids.guest_help, ui);
            let button = || {
                Button::image(self.imgs.button)
                    .hover_image(self.imgs.button_hover)
                    .press_image(self.imgs.button_press)
                    .w_h(136.0, 30.0)
                    .label_font_size(font.scale(14))
                    .label_color(TEXT_COLOR)
                    .label_font_id(font.conrod_id)
            };
            if let Some(builder) = self.client.orun_builder {
                let label = text.get_msg_ctx(
                    "orun-work-revoke",
                    &i18n::fluent_args! { "id" => format!("{:08x}", builder.as_fields().0) },
                );
                if button().w(256.)
                    .right_from(state.ids.guest_title, 16.)
                    .label(&label)
                    .set(state.ids.guest_work, ui)
                    .was_clicked()
                {
                    events.push(OrunVisitor(InviteAction::AssignTread(None)));
                }
            } else if let Invitation::Allowed(id, _) = invite
                && self.client.orun.is_some_and(|s| s.logs > 0 && !s.planked)
                && button().w(256.)
                    .right_from(state.ids.guest_title, 16.)
                    .label(&text.get_msg("orun-work-assign"))
                    .set(state.ids.guest_work, ui)
                    .was_clicked()
            {
                events.push(OrunVisitor(InviteAction::AssignTread(Some(*id))));
            }
            if matches!(invite, Invitation::Idle | Invitation::Missing) {
                Rectangle::fill([300.0, 30.0])
                    .down_from(state.ids.guest_help, 10.0)
                    .color(color::rgba(0.0, 0.0, 0.0, 0.7))
                    .set(state.ids.guest_bg, ui);
                if let Some(name) = TextEdit::new(&state.guest)
                    .middle_of(state.ids.guest_bg)
                    .w_h(284.0, 20.0)
                    .font_id(font.conrod_id)
                    .font_size(font.scale(14))
                    .color(TEXT_COLOR)
                    .set(state.ids.guest_field, ui)
                    && !name.contains(['\n', '\r'])
                    && name.chars().count() <= 24
                    && name.len() <= 32
                {
                    state.update(|s| s.guest = name);
                }
                if button()
                    .right_from(state.ids.guest_bg, 8.0)
                    .label(&text.get_msg("orun-visitor-search"))
                    .set(state.ids.guest_search, ui)
                    .was_clicked()
                {
                    events.push(OrunVisitor(InviteAction::Search(state.guest.clone())));
                }
            } else if !matches!(invite, Invitation::Sending(..)) {
                let (reset, label) = if let Invitation::Review(id, _) = invite {
                    if button()
                        .down_from(state.ids.guest_help, 10.0)
                        .label(&text.get_msg("orun-visitor-confirm"))
                        .set(state.ids.guest_confirm, ui)
                        .was_clicked()
                    {
                        events.push(OrunVisitor(InviteAction::Confirm(*id)));
                    }
                    (
                        button().right_from(state.ids.guest_confirm, 8.0),
                        "orun-visitor-cancel",
                    )
                } else {
                    let label = if matches!(invite, Invitation::Searching(_)) {
                        "orun-visitor-cancel"
                    } else {
                        "orun-visitor-again"
                    };
                    (button().down_from(state.ids.guest_help, 10.0), label)
                };
                if reset
                    .label(&text.get_msg(label))
                    .set(state.ids.guest_reset, ui)
                    .was_clicked()
                {
                    state.update(|s| s.guest.clear());
                    events.push(OrunVisitor(InviteAction::Reset));
                }
            }
        }
        events
    }
}
