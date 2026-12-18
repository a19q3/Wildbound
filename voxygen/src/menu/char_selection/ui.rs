use crate::{
    GlobalState,
    render::UiDrawer,
    ui::{
        self,
        fonts::IcedFonts as Fonts,
        ice::{
            Element, IcedRenderer, IcedUi as Ui,
            component::{
                neat_button,
                tooltip::{self, WithTooltip},
            },
            style,
            widget::{
                AspectRatioContainer, BackgroundContainer, Image, MouseDetector, Overlay, Padding,
                TooltipManager, mouse_detector,
            },
        },
        img_ids::ImageGraphic,
    },
    window,
};
use client::{Client, ServerInfo};
use common::{
    character::{
        CharacterId, CharacterItem, MAX_CHARACTERS_PER_PLAYER, MAX_NAME_LENGTH,
        register::{self, Application, Entry, Keepsake, Origin},
    },
    comp::{self, Inventory, humanoid},
    uuid::Uuid,
};
use common_i18n::Content;

use i18n::{Localization, LocalizationHandle};
use rand::{RngExt, rng};

use crate::settings::Settings;

use iced::{
    Align, Button, Color, Column, Container, HorizontalAlignment, Length, Row, Scrollable, Slider,
    Space, Text, TextInput, button, scrollable, slider, text_input,
};
use vek::Rgba;

pub const TEXT_COLOR: iced::Color = iced::Color::from_rgb(1.0, 1.0, 1.0);
pub const DISABLED_TEXT_COLOR: iced::Color = iced::Color::from_rgba(1.0, 1.0, 1.0, 0.2);
pub const TOOLTIP_BACK_COLOR: Rgba<u8> = Rgba::new(20, 18, 10, 255);
const FILL_FRAC_ONE: f32 = 0.77;
const FILL_FRAC_TWO: f32 = 0.53;
const TOOLTIP_HOVER_DUR: std::time::Duration = std::time::Duration::from_millis(150);
const TOOLTIP_FADE_DUR: std::time::Duration = std::time::Duration::from_millis(350);
const BANNER_ALPHA: u8 = 210;
// Buttons in the bottom corners
const SMALL_BUTTON_HEIGHT: u16 = 31;

// TODO: use for info popup frame/background
const UI_MAIN: Rgba<u8> = Rgba::new(156, 179, 179, 255); // Greenish Blue

image_ids_ice! {
    struct Imgs {
        <ImageGraphic>
        frame_bottom: "voxygen.element.ui.generic.frames.banner_bot",

        slider_range: "voxygen.element.ui.generic.slider.track",
        slider_indicator: "voxygen.element.ui.generic.slider.indicator",

        char_selection: "voxygen.element.ui.generic.frames.selection",
        char_selection_hover: "voxygen.element.ui.generic.frames.selection_hover",
        char_selection_press: "voxygen.element.ui.generic.frames.selection_press",

        delete_button: "voxygen.element.ui.char_select.icons.bin",
        delete_button_hover: "voxygen.element.ui.char_select.icons.bin_hover",
        delete_button_press: "voxygen.element.ui.char_select.icons.bin_press",

        edit_button: "voxygen.element.ui.char_select.icons.pen",
        edit_button_hover: "voxygen.element.ui.char_select.icons.pen_hover",
        edit_button_press: "voxygen.element.ui.char_select.icons.pen_press",

        name_input: "voxygen.element.ui.generic.textbox",


        // Hardcore icon
        hardcore: "voxygen.element.ui.map.icons.dif_map_icon",

        // Dice icons
        dice: "voxygen.element.ui.char_select.icons.dice",
        dice_hover: "voxygen.element.ui.char_select.icons.dice_hover",
        dice_press: "voxygen.element.ui.char_select.icons.dice_press",

        // Species Icons
        human_m: "voxygen.element.ui.char_select.portraits.human_m",
        human_f: "voxygen.element.ui.char_select.portraits.human_f",

        // Icon Borders
        icon_border: "voxygen.element.ui.generic.buttons.border",
        icon_border_mo: "voxygen.element.ui.generic.buttons.border_mo",
        icon_border_press: "voxygen.element.ui.generic.buttons.border_press",
        icon_border_pressed: "voxygen.element.ui.generic.buttons.border_pressed",

        button: "voxygen.element.ui.generic.buttons.button",
        button_hover: "voxygen.element.ui.generic.buttons.button_hover",
        button_press: "voxygen.element.ui.generic.buttons.button_press",

        // Tooltips
        tt_edge: "voxygen.element.ui.generic.frames.tooltip.edge",
        tt_corner: "voxygen.element.ui.generic.frames.tooltip.corner",


    }
}

pub enum Event {
    Logout,
    Play(CharacterId),
    Spectate,
    AddCharacter(Application),
    EditCharacter {
        alias: String,
        character_id: CharacterId,
        body: comp::Body,
    },
    DeleteCharacter(CharacterId),
    ClearCharacterListError,
    SelectCharacter(Option<CharacterId>),
    ShowRules,
}

#[expect(clippy::large_enum_variant)]
enum Mode {
    Select {
        info_content: Option<InfoContent>,

        characters_scroll: scrollable::State,
        character_buttons: Vec<button::State>,
        new_character_button: button::State,
        logout_button: button::State,
        rule_button: button::State,
        enter_world_button: button::State,
        spectate_button: button::State,
        yes_button: button::State,
        no_button: button::State,
    },
    CreateOrEdit {
        name: String,
        body: humanoid::Body,
        inventory: Box<Inventory>,
        entry: Entry,

        body_type_buttons: [button::State; 2],
        origin_buttons: [button::State; 6],
        keepsake_buttons: [button::State; 6],
        sliders: Sliders,

        left_scroll: scrollable::State,
        right_scroll: scrollable::State,
        name_input: text_input::State,
        back_button: button::State,
        create_button: button::State,
        rand_character_button: button::State,
        turn_button: button::State,
        rear: bool,
        rand_name_button: button::State,

        character_id: Option<CharacterId>,
    },
}

impl Mode {
    pub fn select(info_content: Option<InfoContent>) -> Self {
        Self::Select {
            info_content,
            characters_scroll: Default::default(),
            character_buttons: Vec::new(),
            new_character_button: Default::default(),
            logout_button: Default::default(),
            rule_button: Default::default(),
            enter_world_button: Default::default(),
            spectate_button: Default::default(),
            yes_button: Default::default(),
            no_button: Default::default(),
        }
    }

    fn create(pending: Option<&Application>) -> Self {
        let (name, body, entry) = if let Some(saved) = pending {
            (saved.name.clone(), saved.body, saved.entry)
        } else {
            let mut body = humanoid::Body::random_with(&mut rng(), &humanoid::Species::Human);
            body.height_scale = 153;
            let name = common::npc::get_npc_name(
                common::npc::NpcKind::Humanoid,
                common::npc::BodyType::from_body(comp::Body::Humanoid(body)),
            );
            (name, body, Entry::default())
        };
        Self::form(name, body, Box::new(entry.kit()), entry, None)
    }

    fn form(
        name: String,
        body: humanoid::Body,
        inventory: Box<Inventory>,
        entry: Entry,
        character_id: Option<CharacterId>,
    ) -> Self {
        Self::CreateOrEdit {
            name,
            body,
            inventory,
            entry,
            character_id,
            body_type_buttons: Default::default(),
            origin_buttons: Default::default(),
            keepsake_buttons: Default::default(),
            sliders: Default::default(),
            left_scroll: Default::default(),
            right_scroll: Default::default(),
            name_input: Default::default(),
            back_button: Default::default(),
            create_button: Default::default(),
            rand_character_button: Default::default(),
            turn_button: Default::default(),
            rear: false,
            rand_name_button: Default::default(),
        }
    }
}

#[derive(PartialEq)]
enum InfoContent {
    Deletion(usize),
    LoadingCharacters,
    CreatingCharacter,
    EditingCharacter,
    JoiningCharacter,
    CharacterError(String),
}

struct Controls {
    fonts: Fonts,
    imgs: Imgs,
    // Voxygen version
    version: String,
    server_mismatched_version: Option<String>,
    tooltip_manager: TooltipManager,
    // Zone for rotating the character with the mouse
    mouse_detector: mouse_detector::State,
    mode: Mode,
    // Id of the selected character
    selected: Option<CharacterId>,
    pending: Option<Application>,
    witnessed: Option<Uuid>,
    has_rules: bool,
}

#[derive(Clone)]
enum Message {
    Back,
    Logout,
    ShowRules,
    EnterWorld,
    Spectate,
    Select(CharacterId),
    Delete(usize),
    Edit(usize),
    ConfirmEdit(CharacterId),
    NewCharacter,
    CreateCharacter,
    Name(String),
    BodyType(humanoid::BodyType),
    Origin(Origin),
    Keepsake(Keepsake),
    RandomizeCharacter,
    Turn,

    RandomizeName,
    CancelDeletion,
    ConfirmDeletion,
    ClearCharacterListError,
    HairStyle(u8),
    HairColor(u8),
    Skin(u8),
    Eyes(u8),
    EyeColor(u8),
    Accessory(u8),
    Beard(u8),
    HeightScale(u8),

    // Workaround for widgets that require a message but we don't want them to actually do
    // anything
    DoNothing,
}

impl Controls {
    fn new(
        fonts: Fonts,
        imgs: Imgs,
        selected: Option<CharacterId>,

        server_info: &ServerInfo,

        has_rules: bool,
    ) -> Self {
        let version = format!("Wildbound {}", *common::util::DISPLAY_VERSION);
        let server_mismatched_version = (*common::util::GIT_HASH != server_info.git_hash
            || *common::util::GIT_TIMESTAMP != server_info.git_timestamp)
            .then(|| {
                common::util::make_display_version(server_info.git_hash, server_info.git_timestamp)
            });

        Self {
            fonts,
            imgs,
            version,
            server_mismatched_version,
            tooltip_manager: TooltipManager::new(TOOLTIP_HOVER_DUR, TOOLTIP_FADE_DUR),
            mouse_detector: Default::default(),
            mode: Mode::select(Some(InfoContent::LoadingCharacters)),
            selected,
            pending: None,
            witnessed: None,
            has_rules,
        }
    }

    fn view<'a>(
        &'a mut self,
        _settings: &Settings,
        client: &Client,
        error: &Option<String>,
        i18n: &'a Localization,
    ) -> Element<'a, Message> {
        // TODO: use font scale thing for text size (use on button size for buttons with
        // text)

        // Maintain tooltip manager
        self.tooltip_manager.maintain();

        let imgs = &self.imgs;
        let fonts = &self.fonts;
        let tooltip_manager = &self.tooltip_manager;

        let button_style = style::button::Style::new(imgs.button)
            .hover_image(imgs.button_hover)
            .press_image(imgs.button_press)
            .text_color(TEXT_COLOR)
            .disabled_text_color(DISABLED_TEXT_COLOR);

        let tooltip_style = tooltip::Style {
            container: style::container::Style::color_with_image_border(
                TOOLTIP_BACK_COLOR,
                imgs.tt_corner,
                imgs.tt_edge,
            ),
            text_color: TEXT_COLOR,
            text_size: self.fonts.cyri.scale(17),
            padding: 10,
        };

        let version = Text::new(&self.version)
            .size(self.fonts.cyri.scale(12))
            .width(Length::Fill)
            .horizontal_alignment(HorizontalAlignment::Center);

        let top_text = Row::with_children(vec![
            Space::new(Length::Fill, Length::Shrink).into(),
            version.into(),
            Space::new(Length::Fill, Length::Shrink).into(),
        ])
        .width(Length::Fill);

        let mut warning_container = if let Some(mismatched_version) =
            &self.server_mismatched_version
        {
            let warning = Text::<IcedRenderer>::new(format!(
                "{}\n{}: {} {}: {}",
                i18n.get_msg("char_selection-version_mismatch"),
                i18n.get_msg("main-login-server_version"),
                mismatched_version,
                i18n.get_msg("main-login-client_version"),
                *common::util::DISPLAY_VERSION
            ))
            .size(self.fonts.cyri.scale(18))
            .color(iced::Color::from_rgb(1.0, 0.0, 0.0))
            .width(Length::Fill)
            .horizontal_alignment(HorizontalAlignment::Center);
            Some(
                Container::new(
                    Container::new(Row::with_children(vec![warning.into()]).width(Length::Fill))
                        .style(style::container::Style::color(Rgba::new(0, 0, 0, 217)))
                        .padding(12)
                        .width(Length::Fill)
                        .center_x(),
                )
                .padding(16),
            )
        } else {
            None
        };

        if warning_container.is_none()
            && matches!(&self.mode, Mode::Select {
                info_content: None,
                ..
            })
            && let Some(stamp) = client
                .character_list()
                .characters
                .iter()
                .find(|c| c.character.id == self.selected)
                .and_then(|c| c.keeper)
        {
            let witnessed = self.witnessed == Some(stamp.request);
            let line = if witnessed {
                i18n.get_msg("keeper-witness").into_owned()
            } else {
                format!(
                    "{}    /    {}",
                    i18n.get_msg(&format!("keeper-origin-{}", stamp.entry.origin as u8)),
                    i18n.get_msg(&format!("keeper-gift-{}", stamp.entry.keepsake as u8))
                )
            };
            warning_container = Some(
                Container::new(
                    Container::new(Text::new(line).size(fonts.cyri.scale(19)).color(
                        if witnessed {
                            Color::from_rgb8(224, 189, 255)
                        } else {
                            Color::from_rgb8(253, 218, 148)
                        },
                    ))
                    .padding(10)
                    .width(Length::Fill)
                    .center_x()
                    .style(style::container::Style::color(Rgba::new(20, 40, 53, 224))),
                )
                .padding(8),
            );
        }
        let content = match &mut self.mode {
            Mode::Select {
                info_content,
                characters_scroll,
                character_buttons,
                new_character_button,
                logout_button,
                rule_button,
                enter_world_button,
                spectate_button,
                yes_button,
                no_button,
            } => {
                match self.selected {
                    Some(character_id) => {
                        // If the selected character no longer exists, deselect it.
                        if !client
                            .character_list()
                            .characters
                            .iter()
                            .any(|char| char.character.id == Some(character_id))
                        {
                            self.selected = None;
                        }
                    },
                    None => {
                        // If no character is selected then select the first one
                        // Note: we don't need to persist this because it is the default
                        self.selected = client
                            .character_list()
                            .characters
                            .first()
                            .and_then(|i| i.character.id);
                    },
                }

                // Get the index of the selected character
                let selected = self.selected.and_then(|id| {
                    client
                        .character_list()
                        .characters
                        .iter()
                        .position(|i| i.character.id == Some(id))
                });

                if let Some(error) = error {
                    // TODO: use more user friendly errors with suggestions on potential solutions
                    // instead of directly showing error message here
                    *info_content = Some(InfoContent::CharacterError(format!(
                        "{}: {}",
                        i18n.get_msg("common-error"),
                        error
                    )))
                } else if let Some(InfoContent::CharacterError(_)) = info_content {
                    *info_content = None;
                } else if matches!(
                    info_content,
                    Some(InfoContent::LoadingCharacters)
                        | Some(InfoContent::CreatingCharacter)
                        | Some(InfoContent::EditingCharacter)
                ) && !client.character_list().loading
                {
                    *info_content = None;
                }

                #[cfg(feature = "singleplayer")]
                let server_name =
                    if client.server_info().name == server::settings::SINGLEPLAYER_SERVER_NAME {
                        &i18n.get_msg("common-singleplayer").to_string()
                    } else {
                        &client.server_info().name
                    };
                #[cfg(not(feature = "singleplayer"))]
                let server_name = &client.server_info().name;

                let server = Container::new(
                    Column::with_children(vec![
                        Text::new(server_name).size(fonts.cyri.scale(25)).into(),
                        // TODO: show additional server info here
                        Space::new(Length::Fill, Length::Units(25)).into(),
                    ])
                    .spacing(5)
                    .align_items(Align::Center),
                )
                .style(style::container::Style::color(Rgba::new(0, 0, 0, 217)))
                .padding(12)
                .center_x()
                .center_y()
                .width(Length::Fill);

                let characters = {
                    let characters = &client.character_list().characters;
                    let num = characters.len();
                    // Ensure we have enough button states
                    const CHAR_BUTTONS: usize = 3;
                    character_buttons.resize_with(num * CHAR_BUTTONS, Default::default);

                    // Character Selection List
                    let mut characters = characters
                        .iter()
                        .zip(character_buttons.chunks_exact_mut(CHAR_BUTTONS))
                        .filter_map(|(character, buttons)| {
                            let mut buttons = buttons.iter_mut();
                            // TODO: eliminate option in character id?
                            character.character.id.map(|id| {
                                (
                                    id,
                                    character,
                                    (
                                        buttons.next().unwrap(),
                                        buttons.next().unwrap(),
                                        buttons.next().unwrap(),
                                    ),
                                )
                            })
                        })
                        .enumerate()
                        .map(
                            |(
                                i,
                                (
                                    character_id,
                                    character,
                                    (select_button, edit_button, delete_button),
                                ),
                            )| {
                                let select_col = if Some(i) == selected {
                                    (255, 208, 69)
                                } else {
                                    (255, 255, 255)
                                };
                                Overlay::new(
                                    Container::new(Column::with_children({
                                        let mut elements = Vec::new();
                                        if character.hardcore {
                                            elements.push(
                                                Image::new(imgs.hardcore)
                                                    .width(Length::Units(32))
                                                    .height(Length::Units(32))
                                                    .into(),
                                            );
                                        }
                                        elements.push(
                                            Row::with_children(vec![
                                                // Edit button
                                                Button::new(
                                                    edit_button,
                                                    Space::new(
                                                        Length::Units(16),
                                                        Length::Units(16),
                                                    ),
                                                )
                                                .style(
                                                    style::button::Style::new(imgs.edit_button)
                                                        .hover_image(imgs.edit_button_hover)
                                                        .press_image(imgs.edit_button_press),
                                                )
                                                .on_press(Message::Edit(i))
                                                .into(),
                                                // Delete button
                                                Button::new(
                                                    delete_button,
                                                    Space::new(
                                                        Length::Units(16),
                                                        Length::Units(16),
                                                    ),
                                                )
                                                .style(
                                                    style::button::Style::new(imgs.delete_button)
                                                        .hover_image(imgs.delete_button_hover)
                                                        .press_image(imgs.delete_button_press),
                                                )
                                                .on_press(Message::Delete(i))
                                                .into(),
                                            ])
                                            .spacing(5)
                                            .into(),
                                        );

                                        elements
                                    }))
                                    .padding(4),
                                    // Select Button
                                    AspectRatioContainer::new(
                                        Button::new(
                                            select_button,
                                            Column::with_children(vec![
                                                Text::new(&character.character.alias)
                                                    .size(fonts.cyri.scale(26))
                                                    .into(),
                                                Text::new(character.location.as_ref().map_or_else(
                                                    || {
                                                        i18n.get_msg(
                                                            "char_selection-uncanny_valley",
                                                        )
                                                        .into_owned()
                                                    },
                                                    |c| i18n.get_content(c),
                                                ))
                                                .into(),
                                            ]),
                                        )
                                        .padding(10)
                                        .style(
                                            style::button::Style::new(if Some(i) == selected {
                                                imgs.char_selection_hover
                                            } else {
                                                imgs.char_selection
                                            })
                                            .hover_image(imgs.char_selection_hover)
                                            .press_image(imgs.char_selection_press)
                                            .image_color(Rgba::new(
                                                select_col.0,
                                                select_col.1,
                                                select_col.2,
                                                255,
                                            )),
                                        )
                                        .width(Length::Fill)
                                        .height(Length::Fill)
                                        .on_press(Message::Select(character_id)),
                                    )
                                    .ratio_of_image(imgs.char_selection),
                                )
                                .padding(0)
                                .align_x(Align::End)
                                .align_y(Align::End)
                                .into()
                            },
                        )
                        .collect::<Vec<_>>();

                    // Add create new character button
                    let color = if num >= MAX_CHARACTERS_PER_PLAYER {
                        (97, 97, 25)
                    } else {
                        (97, 255, 18)
                    };
                    characters.push(
                        AspectRatioContainer::new({
                            let button = Button::new(
                                new_character_button,
                                Container::new(Text::new(i18n.get_msg("keeper-register")))
                                    .width(Length::Fill)
                                    .height(Length::Fill)
                                    .center_x()
                                    .center_y(),
                            )
                            .style(
                                style::button::Style::new(imgs.char_selection)
                                    .hover_image(imgs.char_selection_hover)
                                    .press_image(imgs.char_selection_press)
                                    .image_color(Rgba::new(color.0, color.1, color.2, 255))
                                    .text_color(iced::Color::from_rgb8(color.0, color.1, color.2))
                                    .disabled_text_color(iced::Color::from_rgb8(
                                        color.0, color.1, color.2,
                                    )),
                            )
                            .width(Length::Fill)
                            .height(Length::Fill);
                            if num < MAX_CHARACTERS_PER_PLAYER {
                                button.on_press(Message::NewCharacter)
                            } else {
                                button
                            }
                        })
                        .ratio_of_image(imgs.char_selection)
                        .into(),
                    );
                    characters
                };

                // TODO: could replace column with scrollable completely if it had a with
                // children method
                let characters = Column::with_children(vec![
                    Container::new(
                        Scrollable::new(characters_scroll)
                            .push(Column::with_children(characters).spacing(4))
                            .padding(6)
                            .scrollbar_width(5)
                            .scroller_width(5)
                            .width(Length::Fill)
                            .style(style::scrollable::Style {
                                track: None,
                                scroller: style::scrollable::Scroller::Color(UI_MAIN),
                            }),
                    )
                    .style(style::container::Style::color(Rgba::from_translucent(
                        0,
                        BANNER_ALPHA,
                    )))
                    .width(Length::Units(322))
                    .height(Length::Fill)
                    .center_x()
                    .into(),
                    Image::new(imgs.frame_bottom)
                        .height(Length::Units(40))
                        .width(Length::Units(322))
                        .color(Rgba::from_translucent(0, BANNER_ALPHA))
                        .into(),
                ])
                .height(Length::Fill);

                let mut left_column_children = vec![server.into(), characters.into()];

                if self.has_rules {
                    left_column_children.push(
                        Container::new(neat_button(
                            rule_button,
                            i18n.get_msg("char_selection-rules").into_owned(),
                            FILL_FRAC_ONE,
                            button_style,
                            Some(Message::ShowRules),
                        ))
                        .align_y(Align::End)
                        .width(Length::Fill)
                        .center_x()
                        .height(Length::Units(52))
                        .into(),
                    );
                }
                let left_column = Column::with_children(left_column_children)
                    .spacing(10)
                    .width(Length::Units(322)) // TODO: see if we can get iced to work with settings below
                    // .max_width(360)
                    // .width(Length::Fill)
                    .height(Length::Fill);

                let top = Row::with_children(vec![
                    left_column.into(),
                    MouseDetector::new(&mut self.mouse_detector, Length::Fill, Length::Fill).into(),
                ])
                .padding(15)
                .width(Length::Fill)
                .height(Length::Fill);
                let mut bottom_content = vec![
                    Container::new(neat_button(
                        logout_button,
                        i18n.get_msg("char_selection-logout").into_owned(),
                        FILL_FRAC_ONE,
                        button_style,
                        Some(Message::Logout),
                    ))
                    .width(Length::Fill)
                    .height(Length::Units(SMALL_BUTTON_HEIGHT))
                    .into(),
                ];

                if client.is_moderator() && client.client_type().can_spectate() {
                    bottom_content.push(
                        Container::new(neat_button(
                            spectate_button,
                            i18n.get_msg("char_selection-spectate").into_owned(),
                            FILL_FRAC_TWO,
                            button_style,
                            Some(Message::Spectate),
                        ))
                        .width(Length::Fill)
                        .height(Length::Units(52))
                        .center_x()
                        .into(),
                    );
                }

                if client.client_type().can_enter_character() {
                    bottom_content.push(
                        Container::new(neat_button(
                            enter_world_button,
                            i18n.get_msg("char_selection-enter_world").into_owned(),
                            FILL_FRAC_TWO,
                            button_style,
                            selected.map(|_| Message::EnterWorld),
                        ))
                        .width(Length::Fill)
                        .height(Length::Units(52))
                        .center_x()
                        .into(),
                    );
                }

                bottom_content.push(Space::new(Length::Fill, Length::Shrink).into());

                let bottom = Row::with_children(bottom_content).align_items(Align::End);

                let content = Column::with_children(vec![top.into(), bottom.into()])
                    .width(Length::Fill)
                    .padding(5)
                    .height(Length::Fill);

                // Overlay delete prompt
                if let Some(info_content) = info_content {
                    let over_content: Element<_> = match &info_content {
                        InfoContent::Deletion(_) => Column::with_children(vec![
                            Text::new(i18n.get_msg("char_selection-delete_permanently"))
                                .size(fonts.cyri.scale(24))
                                .into(),
                            Row::with_children(vec![
                                neat_button(
                                    no_button,
                                    i18n.get_msg("common-no").into_owned(),
                                    FILL_FRAC_ONE,
                                    button_style,
                                    Some(Message::CancelDeletion),
                                ),
                                neat_button(
                                    yes_button,
                                    i18n.get_msg("common-yes").into_owned(),
                                    FILL_FRAC_ONE,
                                    button_style,
                                    Some(Message::ConfirmDeletion),
                                ),
                            ])
                            .height(Length::Units(28))
                            .spacing(30)
                            .into(),
                        ])
                        .align_items(Align::Center)
                        .spacing(10)
                        .into(),
                        InfoContent::LoadingCharacters => {
                            Text::new(i18n.get_msg("char_selection-loading_characters"))
                                .size(fonts.cyri.scale(24))
                                .into()
                        },
                        InfoContent::CreatingCharacter => {
                            Text::new(i18n.get_msg("char_selection-creating_character"))
                                .size(fonts.cyri.scale(24))
                                .into()
                        },
                        InfoContent::EditingCharacter => {
                            Text::new(i18n.get_msg("char_selection-editing_character"))
                                .size(fonts.cyri.scale(24))
                                .into()
                        },
                        InfoContent::JoiningCharacter => {
                            Text::new(i18n.get_msg("char_selection-joining_character"))
                                .size(fonts.cyri.scale(24))
                                .into()
                        },
                        InfoContent::CharacterError(error) => Column::with_children(vec![
                            Text::new(error).size(fonts.cyri.scale(24)).into(),
                            Row::with_children(vec![neat_button(
                                no_button,
                                i18n.get_msg("common-close").into_owned(),
                                FILL_FRAC_ONE,
                                button_style,
                                Some(Message::ClearCharacterListError),
                            )])
                            .height(Length::Units(28))
                            .into(),
                        ])
                        .align_items(Align::Center)
                        .spacing(10)
                        .into(),
                    };

                    let over = Container::new(over_content)
                        .style(
                            style::container::Style::color_with_double_cornerless_border(
                                (0, 0, 0, 200).into(),
                                (3, 4, 4, 255).into(),
                                (28, 28, 22, 255).into(),
                            ),
                        )
                        .width(Length::Shrink)
                        .height(Length::Shrink)
                        .max_width(400)
                        .max_height(500)
                        .padding(24)
                        .center_x()
                        .center_y();

                    Overlay::new(over, content)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .center_x()
                        .center_y()
                        .into()
                } else {
                    content.into()
                }
            },
            Mode::CreateOrEdit {
                name,
                body,
                inventory: _,
                entry,
                left_scroll,
                right_scroll,
                body_type_buttons,
                origin_buttons,
                keepsake_buttons,
                sliders,

                name_input,
                back_button,
                create_button,
                rand_character_button,
                turn_button,
                rear,
                rand_name_button,

                character_id,
            } => {
                let unselected_style = style::button::Style::new(imgs.icon_border)
                    .hover_image(imgs.icon_border_mo)
                    .press_image(imgs.icon_border_press);

                let selected_style = style::button::Style::new(imgs.icon_border_pressed)
                    .hover_image(imgs.icon_border_mo)
                    .press_image(imgs.icon_border_press);

                let icon_button = |button, selected, msg, img| {
                    Container::new(
                        Button::<_, IcedRenderer>::new(
                            button,
                            Space::new(Length::Units(60), Length::Units(60)),
                        )
                        .style(if selected {
                            selected_style
                        } else {
                            unselected_style
                        })
                        .on_press(msg),
                    )
                    .style(style::container::Style::image(img))
                };
                let body_type = if character_id.is_some() {
                    Row::new()
                } else {
                    let (body_m_ico, body_f_ico) = (imgs.human_m, imgs.human_f);
                    let [body_m_button, body_f_button] = body_type_buttons;
                    let body_type = Row::with_children(vec![
                        icon_button(
                            body_m_button,
                            matches!(body.body_type, humanoid::BodyType::Male),
                            Message::BodyType(humanoid::BodyType::Male),
                            body_m_ico,
                        )
                        .into(),
                        icon_button(
                            body_f_button,
                            matches!(body.body_type, humanoid::BodyType::Female),
                            Message::BodyType(humanoid::BodyType::Female),
                            body_f_ico,
                        )
                        .into(),
                    ])
                    .spacing(1);
                    body_type
                };

                const SLIDER_TEXT_SIZE: u16 = 20;
                const SLIDER_CURSOR_SIZE: (u16, u16) = (9, 21);
                const SLIDER_BAR_HEIGHT: u16 = 9;
                const SLIDER_BAR_PAD: u16 = 5;
                // Height of interactable area
                const SLIDER_HEIGHT: u16 = 30;

                fn char_slider<'a>(
                    text: String,
                    state: &'a mut slider::State,
                    max: u8,
                    selected_val: u8,
                    on_change: impl 'static + Fn(u8) -> Message,
                    (fonts, imgs): (&Fonts, &Imgs),
                ) -> Element<'a, Message> {
                    Column::with_children(vec![
                        Text::new(text)
                            .size(fonts.cyri.scale(SLIDER_TEXT_SIZE))
                            .into(),
                        Slider::new(state, 0..=max, selected_val, on_change)
                            .height(SLIDER_HEIGHT)
                            .style(style::slider::Style::images(
                                imgs.slider_indicator,
                                imgs.slider_range,
                                SLIDER_BAR_PAD,
                                SLIDER_CURSOR_SIZE,
                                SLIDER_BAR_HEIGHT,
                            ))
                            .into(),
                    ])
                    .align_items(Align::Center)
                    .into()
                }
                fn char_slider_greyable<'a>(
                    active: bool,
                    text: String,
                    state: &'a mut slider::State,
                    max: u8,
                    selected_val: u8,
                    on_change: impl 'static + Fn(u8) -> Message,
                    (fonts, imgs): (&Fonts, &Imgs),
                ) -> Element<'a, Message> {
                    if active {
                        char_slider(text, state, max, selected_val, on_change, (fonts, imgs))
                    } else {
                        Column::with_children(vec![
                            Text::new(text)
                                .size(fonts.cyri.scale(SLIDER_TEXT_SIZE))
                                .color(DISABLED_TEXT_COLOR)
                                .into(),
                            // "Disabled" slider
                            // TODO: add iced support for disabled sliders (like buttons)
                            Slider::new(state, 0..=max.into(), selected_val.into(), |_| {
                                Message::DoNothing
                            })
                            .height(SLIDER_HEIGHT)
                            .style(style::slider::Style {
                                cursor: style::slider::Cursor::Color(Rgba::zero()),
                                bar: style::slider::Bar::Image(
                                    imgs.slider_range,
                                    Rgba::from_translucent(255, 51),
                                    SLIDER_BAR_PAD,
                                ),
                                labels: false,
                                ..Default::default()
                            })
                            .into(),
                        ])
                        .align_items(Align::Center)
                        .into()
                    }
                }

                let slider_options = Column::with_children(vec![
                    char_slider(
                        i18n.get_msg("char_selection-hair_style").into_owned(),
                        &mut sliders.hair_style,
                        body.species.num_hair_styles(body.body_type) - 1,
                        body.hair_style,
                        Message::HairStyle,
                        (fonts, imgs),
                    ),
                    char_slider(
                        i18n.get_msg("char_selection-hair_color").into_owned(),
                        &mut sliders.hair_color,
                        body.species.num_hair_colors() - 1,
                        body.hair_color,
                        Message::HairColor,
                        (fonts, imgs),
                    ),
                    char_slider(
                        i18n.get_msg("char_selection-skin").into_owned(),
                        &mut sliders.skin,
                        body.species.num_skin_colors() - 1,
                        body.skin,
                        Message::Skin,
                        (fonts, imgs),
                    ),
                    char_slider(
                        i18n.get_msg("char_selection-eyeshape").into_owned(),
                        &mut sliders.eyes,
                        body.species.num_eyes(body.body_type) - 1,
                        body.eyes,
                        Message::Eyes,
                        (fonts, imgs),
                    ),
                    char_slider(
                        i18n.get_msg("char_selection-eye_color").into_owned(),
                        &mut sliders.eye_color,
                        body.species.num_eye_colors() - 1,
                        body.eye_color,
                        Message::EyeColor,
                        (fonts, imgs),
                    ),
                    char_slider_greyable(
                        body.species.num_accessories(body.body_type) > 1,
                        i18n.get_msg("char_selection-accessories").into_owned(),
                        &mut sliders.accessory,
                        body.species.num_accessories(body.body_type) - 1,
                        body.accessory,
                        Message::Accessory,
                        (fonts, imgs),
                    ),
                    char_slider_greyable(
                        body.species.num_beards(body.body_type) > 1,
                        i18n.get_msg("char_selection-beard").into_owned(),
                        &mut sliders.beard,
                        body.species.num_beards(body.body_type) - 1,
                        body.beard,
                        Message::Beard,
                        (fonts, imgs),
                    ),
                    char_slider_greyable(
                        character_id.is_none(),
                        i18n.get_msg("char_selection-height_scale").into_owned(),
                        &mut sliders.height_scale,
                        255,
                        body.height_scale,
                        Message::HeightScale,
                        (fonts, imgs),
                    ),
                ])
                .max_width(200)
                .padding(5);

                const CHAR_DICE_SIZE: u16 = 50;
                let rand_character = Button::new(
                    rand_character_button,
                    Space::new(Length::Units(CHAR_DICE_SIZE), Length::Units(CHAR_DICE_SIZE)),
                )
                .style(
                    style::button::Style::new(imgs.dice)
                        .hover_image(imgs.dice_hover)
                        .press_image(imgs.dice_press),
                )
                .on_press(Message::RandomizeCharacter)
                .with_tooltip(tooltip_manager, move || {
                    let tooltip_text = i18n.get_msg("common-rand_appearance");
                    tooltip::text(&tooltip_text, tooltip_style)
                });

                let turn = Button::new(
                    turn_button,
                    Text::new(i18n.get_msg(if *rear { "keeper-front" } else { "keeper-rear" }))
                        .size(fonts.cyri.scale(17))
                        .horizontal_alignment(HorizontalAlignment::Center)
                        .width(Length::Fill),
                )
                .width(Length::Units(224))
                .height(Length::Units(36))
                .style(button_style)
                .on_press(Message::Turn);
                let left_column_content = vec![
                    turn.into(),
                    body_type.into(),
                    slider_options.into(),
                    rand_character.into(),
                ];

                let mut right_column_content: Vec<Element<'a, Message>> = Vec::new();
                if character_id.is_none() {
                    let gold = Color::from_rgb8(255, 210, 133);
                    let paper = Color::from_rgb8(206, 232, 230);
                    let note = |s: String, size, color| {
                        Text::new(s)
                            .size(fonts.cyri.scale(size))
                            .color(color)
                            .width(Length::Fill)
                            .horizontal_alignment(HorizontalAlignment::Center)
                    };
                    let msg = |key: &str| i18n.get_msg(key).into_owned();
                    right_column_content.push(note(msg("keeper-register"), 27, gold).into());
                    right_column_content.push(note(msg("keeper-clerk"), 17, paper).into());
                    for (section, buttons) in [
                        ("keeper-origin", origin_buttons),
                        ("keeper-gift", keepsake_buttons),
                    ] {
                        right_column_content
                            .push(Space::new(Length::Shrink, Length::Units(6)).into());
                        right_column_content.push(note(msg(section), 21, gold).into());
                        let culture = section == "keeper-origin";
                        let choice = if culture {
                            entry.origin as u8
                        } else {
                            entry.keepsake as u8
                        };
                        for (i, pair) in buttons.chunks_mut(2).enumerate() {
                            let mut row = Row::new().spacing(5).width(Length::Fill);
                            for (j, button) in pair.iter_mut().enumerate() {
                                let k = i * 2 + j;
                                let selected = choice as usize == k + 1;
                                let label = msg(&format!("{section}-{}", k + 1));
                                let action = if culture {
                                    Message::Origin(Origin::ALL[k])
                                } else {
                                    Message::Keepsake(Keepsake::ALL[k])
                                };
                                let style = style::button::Style::new(if selected {
                                    imgs.button_press
                                } else {
                                    imgs.button
                                })
                                .hover_image(imgs.button_hover)
                                .press_image(imgs.button_press)
                                .image_color(if selected {
                                    Rgba::new(255, 190, 95, 255)
                                } else {
                                    Rgba::new(125, 165, 178, 255)
                                });
                                row = row.push(
                                    Button::new(
                                        button,
                                        Container::new(note(
                                            label,
                                            17,
                                            if selected { gold } else { TEXT_COLOR },
                                        ))
                                        .center_y()
                                        .width(Length::Fill)
                                        .height(Length::Fill),
                                    )
                                    .width(Length::Fill)
                                    .height(Length::Units(37))
                                    .style(style)
                                    .on_press(action),
                                );
                            }
                            right_column_content.push(row.into());
                        }
                        let tag = if culture {
                            "keeper-history"
                        } else {
                            "keeper-lead"
                        };
                        right_column_content
                            .push(note(msg(&format!("{tag}-{choice}")), 17, paper).into());
                    }
                    right_column_content.push(
                        note(msg("keeper-change"), 15, Color::from_rgb8(204, 190, 239)).into(),
                    );
                }

                let column_left = |column_content, scroll| {
                    let column = Container::new(
                        Scrollable::new(scroll)
                            .push(
                                Column::with_children(column_content)
                                    .align_items(Align::Center)
                                    .width(Length::Fill)
                                    .spacing(5)
                                    .padding(5),
                            )
                            .padding(5)
                            .width(Length::Fill)
                            .align_items(Align::Center)
                            .style(style::scrollable::Style {
                                track: None,
                                scroller: style::scrollable::Scroller::Color(UI_MAIN),
                            }),
                    )
                    .width(Length::Units(320)) // TODO: see if we can get iced to work with settings below
                    // .max_width(360)
                    // .width(Length::Fill)
                    .height(Length::Fill);

                    Column::with_children(vec![
                        Container::new(column)
                            .style(style::container::Style::color(Rgba::from_translucent(
                                0,
                                BANNER_ALPHA,
                            )))
                            .width(Length::Units(320))
                            .center_x()
                            .into(),
                        Image::new(imgs.frame_bottom)
                            .height(Length::Units(40))
                            .width(Length::Units(320))
                            .color(Rgba::from_translucent(0, BANNER_ALPHA))
                            .into(),
                    ])
                    .height(Length::Fill)
                };
                let column_right = |column_content, scroll| {
                    let column = Container::new(
                        Scrollable::new(scroll)
                            .push(
                                Column::with_children(column_content)
                                    .align_items(Align::Center)
                                    .width(Length::Fill)
                                    .spacing(5)
                                    .padding(5),
                            )
                            .padding(5)
                            .width(Length::Fill)
                            .align_items(Align::Center)
                            .style(style::scrollable::Style {
                                track: None,
                                scroller: style::scrollable::Scroller::Color(UI_MAIN),
                            }),
                    )
                    .width(Length::Units(392))
                    .height(Length::Fill);
                    if character_id.is_none() {
                        Column::with_children(vec![
                            Container::new(column)
                                .style(style::container::Style::color(Rgba::new(17, 40, 51, 237)))
                                .width(Length::Units(392))
                                .center_x()
                                .into(),
                            Image::new(imgs.frame_bottom)
                                .height(Length::Units(40))
                                .width(Length::Units(392))
                                .color(Rgba::new(17, 40, 51, 237))
                                .into(),
                        ])
                        .height(Length::Fill)
                    } else {
                        Column::with_children(vec![Container::new(column).into()])
                    }
                };

                let mouse_area =
                    MouseDetector::new(&mut self.mouse_detector, Length::Fill, Length::Fill);

                let top = Row::with_children(vec![
                    column_left(left_column_content, left_scroll).into(),
                    Column::with_children(
                        if let Some(warning_container) = warning_container.take() {
                            vec![warning_container.into(), mouse_area.into()]
                        } else {
                            vec![mouse_area.into()]
                        },
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into(),
                    column_right(right_column_content, right_scroll)
                        .width(Length::Units(392))
                        .into(),
                ])
                .padding(10)
                .width(Length::Fill)
                .height(Length::Fill);

                let back = neat_button(
                    back_button,
                    i18n.get_msg("common-back").into_owned(),
                    FILL_FRAC_ONE,
                    button_style,
                    Some(Message::Back),
                );

                const NAME_DICE_SIZE: u16 = 35;
                let rand_name = Button::new(
                    rand_name_button,
                    Space::new(Length::Units(NAME_DICE_SIZE), Length::Units(NAME_DICE_SIZE)),
                )
                .style(
                    style::button::Style::new(imgs.dice)
                        .hover_image(imgs.dice_hover)
                        .press_image(imgs.dice_press),
                )
                .on_press(Message::RandomizeName)
                .with_tooltip(tooltip_manager, move || {
                    let tooltip_text = i18n.get_msg("common-rand_name");
                    tooltip::text(&tooltip_text, tooltip_style)
                });

                let confirm_msg = if let Some(character_id) = character_id {
                    Message::ConfirmEdit(*character_id)
                } else {
                    Message::CreateCharacter
                };

                let name_input = BackgroundContainer::new(
                    Image::new(imgs.name_input)
                        .height(Length::Units(40))
                        .fix_aspect_ratio(),
                    TextInput::new(
                        name_input,
                        &i18n.get_msg("character_window-character_name"),
                        name,
                        Message::Name,
                    )
                    .size(25)
                    .on_submit(confirm_msg.clone()),
                )
                .padding(Padding::new().horizontal(7).top(5));

                let bottom_center = Container::new(
                    Row::with_children(vec![
                        rand_name.into(),
                        name_input.into(),
                        Space::new(Length::Units(NAME_DICE_SIZE), Length::Units(NAME_DICE_SIZE))
                            .into(),
                    ])
                    .align_items(Align::Center)
                    .spacing(5)
                    .padding(16),
                )
                .style(style::container::Style::color(Rgba::new(0, 0, 0, 100)));

                let create = neat_button(
                    create_button,
                    i18n.get_msg(if character_id.is_some() {
                        "common-confirm"
                    } else {
                        "keeper-sign"
                    }),
                    FILL_FRAC_ONE,
                    button_style,
                    register::valid_name(name.trim()).then_some(confirm_msg),
                );

                let create: Element<Message> = if !register::valid_name(name.trim()) {
                    create
                        .with_tooltip(tooltip_manager, move || {
                            let tooltip_text = i18n.get_msg("char_selection-create_info_name");
                            tooltip::text(&tooltip_text, tooltip_style)
                        })
                        .into()
                } else {
                    create
                };

                let bottom = Row::with_children(vec![
                    Container::new(back)
                        .width(Length::Fill)
                        .height(Length::Units(SMALL_BUTTON_HEIGHT))
                        .into(),
                    Container::new(bottom_center)
                        .width(Length::Fill)
                        .center_x()
                        .into(),
                    Container::new(create)
                        .width(Length::Fill)
                        .height(Length::Units(SMALL_BUTTON_HEIGHT))
                        .align_x(Align::End)
                        .into(),
                ])
                .align_items(Align::End);

                Column::with_children(vec![top.into(), bottom.into()])
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding(5)
                    .into()
            },
        };

        let children = if let Some(warning_container) = warning_container {
            vec![top_text.into(), warning_container.into(), content]
        } else {
            vec![top_text.into(), content]
        };

        Container::new(
            Column::with_children(children)
                .spacing(3)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .padding(3)
        .into()
    }

    fn update(
        &mut self,
        message: Message,
        events: &mut Vec<Event>,
        characters: &[CharacterItem<Content>],
    ) {
        match message {
            Message::Back => {
                if matches!(&self.mode, Mode::CreateOrEdit { .. }) {
                    self.mode = Mode::select(None);
                }
            },
            Message::Logout => {
                events.push(Event::Logout);
            },
            Message::ShowRules => {
                events.push(Event::ShowRules);
            },
            Message::ConfirmDeletion => {
                if let Mode::Select { info_content, .. } = &mut self.mode
                    && let Some(InfoContent::Deletion(idx)) = info_content
                {
                    if let Some(id) = characters.get(*idx).and_then(|i| i.character.id) {
                        events.push(Event::DeleteCharacter(id));
                        // Deselect if the selected character was deleted
                        if Some(id) == self.selected {
                            self.selected = None;
                            events.push(Event::SelectCharacter(None));
                        }
                    }
                    *info_content = None;
                }
            },
            Message::CancelDeletion => {
                if let Mode::Select { info_content, .. } = &mut self.mode
                    && let Some(InfoContent::Deletion(_)) = info_content
                {
                    *info_content = None;
                }
            },
            Message::ClearCharacterListError => {
                events.push(Event::ClearCharacterListError);
            },
            Message::DoNothing => {},
            _ if matches!(self.mode, Mode::Select {
                info_content: Some(_),
                ..
            }) =>
            {
                // Don't allow use of the UI on the select screen to deal with
                // things other than the event currently being
                // procesed; all the select screen events after this
                // modify the info content or selection, except for Spectate
                // which currently causes us to exit the
                // character select state.
            },
            Message::EnterWorld => {
                if let (Mode::Select { info_content, .. }, Some(selected)) =
                    (&mut self.mode, self.selected)
                {
                    events.push(Event::Play(selected));
                    *info_content = Some(InfoContent::JoiningCharacter);
                }
            },
            Message::Spectate => {
                if matches!(self.mode, Mode::Select { .. }) {
                    events.push(Event::Spectate);
                    // FIXME: Enter JoiningCharacter when we have a proper error
                    // event for spectating.
                }
            },
            Message::Select(id) => {
                if let Mode::Select { .. } = &mut self.mode {
                    self.selected = Some(id);
                    events.push(Event::SelectCharacter(Some(id)))
                }
            },
            Message::Delete(idx) => {
                if let Mode::Select { info_content, .. } = &mut self.mode {
                    *info_content = Some(InfoContent::Deletion(idx));
                }
            },
            Message::Edit(idx) => {
                if matches!(&self.mode, Mode::Select { .. })
                    && let Some(character) = characters.get(idx)
                    && let comp::Body::Humanoid(body) = character.body
                    && let Some(id) = character.character.id
                {
                    self.mode = Mode::form(
                        character.character.alias.clone(),
                        body,
                        Box::new(character.inventory.clone()),
                        character.keeper.map(|s| s.entry).unwrap_or_default(),
                        Some(id),
                    );
                }
            },
            Message::NewCharacter => {
                if matches!(&self.mode, Mode::Select { .. }) {
                    self.mode = Mode::create(self.pending.as_ref());
                }
            },
            Message::CreateCharacter => {
                if let Mode::CreateOrEdit {
                    name,
                    body,
                    entry,
                    character_id: None,
                    ..
                } = &self.mode
                {
                    let mut form = Application {
                        request: Uuid::new_v4(),
                        name: name.trim().to_owned(),
                        body: *body,
                        entry: *entry,
                    };
                    if !form.valid() {
                        return;
                    }
                    if let Some(saved) = &self.pending
                        && saved.name == form.name
                        && saved.entry == form.entry
                        && saved.body == form.body
                    {
                        form.request = saved.request;
                    }
                    self.witnessed = Some(form.request);
                    self.pending = Some(form.clone());
                    events.push(Event::AddCharacter(form));
                    self.mode = Mode::select(Some(InfoContent::CreatingCharacter));
                }
            },
            Message::ConfirmEdit(character_id) => {
                if let Mode::CreateOrEdit {
                    name,
                    body,
                    character_id: Some(id),
                    ..
                } = &self.mode
                    && *id == character_id
                    && register::valid_name(name.trim())
                {
                    events.push(Event::EditCharacter {
                        alias: name.trim().to_owned(),
                        character_id,
                        body: comp::Body::Humanoid(*body),
                    });
                    self.mode = Mode::select(Some(InfoContent::EditingCharacter));
                }
            },
            Message::Name(value) => {
                if let Mode::CreateOrEdit { name, .. } = &mut self.mode {
                    *name = value.chars().take(MAX_NAME_LENGTH).collect();
                }
            },
            Message::BodyType(value) => {
                if let Mode::CreateOrEdit {
                    body,
                    character_id: None,
                    ..
                } = &mut self.mode
                {
                    body.body_type = value;
                    body.validate();
                }
            },
            Message::Origin(value) => {
                if let Mode::CreateOrEdit {
                    entry,
                    inventory,
                    character_id: None,
                    ..
                } = &mut self.mode
                {
                    entry.origin = value;
                    **inventory = entry.kit();
                }
            },
            Message::Keepsake(value) => {
                if let Mode::CreateOrEdit {
                    entry,
                    inventory,
                    character_id: None,
                    ..
                } = &mut self.mode
                {
                    entry.keepsake = value;
                    **inventory = entry.kit();
                }
            },
            Message::Turn => {
                if let Mode::CreateOrEdit { rear, .. } = &mut self.mode {
                    *rear = !*rear;
                }
            },
            Message::RandomizeCharacter => {
                if let Mode::CreateOrEdit {
                    body, character_id, ..
                } = &mut self.mode
                {
                    let body_type = body.body_type;
                    let species = body.species;
                    let mut rng = rand::rng();
                    body.hair_style = rng.random_range(0..species.num_hair_styles(body_type));
                    body.beard = rng.random_range(0..species.num_beards(body_type));
                    body.accessory = rng.random_range(0..species.num_accessories(body_type));
                    body.hair_color = rng.random_range(0..species.num_hair_colors());
                    body.skin = rng.random_range(0..species.num_skin_colors());
                    body.eye_color = rng.random_range(0..species.num_eye_colors());
                    body.eyes = rng.random_range(0..species.num_eyes(body_type));
                    if character_id.is_none() {
                        body.height_scale = rng.random();
                    }
                }
            },

            Message::RandomizeName => {
                if let Mode::CreateOrEdit { name, body, .. } = &mut self.mode {
                    use common::npc;
                    *name = npc::get_npc_name(
                        npc::NpcKind::Humanoid,
                        npc::BodyType::from_body(comp::Body::Humanoid(*body)),
                    );
                }
            },
            Message::HairStyle(value) => {
                if let Mode::CreateOrEdit { body, .. } = &mut self.mode {
                    body.hair_style = value;
                    body.validate();
                }
            },
            Message::HairColor(value) => {
                if let Mode::CreateOrEdit { body, .. } = &mut self.mode {
                    body.hair_color = value;
                    body.validate();
                }
            },
            Message::Skin(value) => {
                if let Mode::CreateOrEdit { body, .. } = &mut self.mode {
                    body.skin = value;
                    body.validate();
                }
            },
            Message::Eyes(value) => {
                if let Mode::CreateOrEdit { body, .. } = &mut self.mode {
                    body.eyes = value;
                    body.validate();
                }
            },
            Message::EyeColor(value) => {
                if let Mode::CreateOrEdit { body, .. } = &mut self.mode {
                    body.eye_color = value;
                    body.validate();
                }
            },
            Message::Accessory(value) => {
                if let Mode::CreateOrEdit { body, .. } = &mut self.mode {
                    body.accessory = value;
                    body.validate();
                }
            },
            Message::Beard(value) => {
                if let Mode::CreateOrEdit { body, .. } = &mut self.mode {
                    body.beard = value;
                    body.validate();
                }
            },
            Message::HeightScale(value) => {
                if let Mode::CreateOrEdit {
                    body,
                    character_id: None,
                    ..
                } = &mut self.mode
                {
                    body.height_scale = value;
                    body.validate();
                }
            },
        }
    }

    /// Get the character to display
    pub fn display_body_inventory<'a>(
        &'a self,
        characters: &'a [CharacterItem<Content>],
    ) -> Option<(comp::Body, &'a Inventory)> {
        match &self.mode {
            Mode::Select { .. } => self
                .selected
                .and_then(|id| characters.iter().find(|i| i.character.id == Some(id)))
                .map(|i| (i.body, &i.inventory)),
            Mode::CreateOrEdit {
                inventory, body, ..
            } => Some((comp::Body::Humanoid(*body), inventory)),
        }
    }
}

pub struct CharSelectionUi {
    ui: Ui,
    controls: Controls,
    enter_pressed: bool,
    select_character: Option<CharacterId>,
    pub error: Option<String>,
}

impl CharSelectionUi {
    pub fn new(global_state: &mut GlobalState, client: &Client) -> Self {
        // Load up the last selected character for this server
        let server_name = &client.server_info().name;
        let selected_character = global_state.profile.get_selected_character(server_name);

        // Load language
        let i18n = global_state.i18n.read();

        // TODO: don't add default font twice
        let font = ui::ice::load_font(&i18n.fonts().get("cyri").unwrap().asset_key);

        let mut ui = Ui::new(
            &mut global_state.window,
            font,
            global_state.settings.interface.ui_scale,
        )
        .unwrap();

        let fonts = Fonts::load(i18n.fonts(), &mut ui).expect("Impossible to load fonts");

        let controls = Controls::new(
            fonts,
            Imgs::load(&mut ui).expect("Failed to load images"),
            selected_character,
            client.server_info(),
            client.server_description().rules.is_some(),
        );

        Self {
            ui,
            controls,
            enter_pressed: false,
            select_character: None,
            error: None,
        }
    }

    pub fn display_body_inventory<'a>(
        &'a self,
        characters: &'a [CharacterItem<Content>],
    ) -> Option<(comp::Body, &'a Inventory)> {
        self.controls.display_body_inventory(characters)
    }

    pub fn handle_event(&mut self, event: window::Event) -> bool {
        match event {
            window::Event::IcedUi(event) => {
                // Enter Key pressed
                use iced::keyboard;
                if let iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key_code: keyboard::KeyCode::Enter,
                    ..
                }) = event
                {
                    self.enter_pressed = true;
                }

                self.ui.handle_event(event);
                true
            },
            window::Event::MouseButton(_, window::PressState::Pressed) => {
                !self.controls.mouse_detector.mouse_over()
            },
            window::Event::ScaleFactorChanged(s) => {
                self.ui.scale_factor_changed(s);
                false
            },
            _ => false,
        }
    }

    pub fn update_language(&mut self, i18n: LocalizationHandle) {
        let i18n = i18n.read();
        let font = ui::ice::load_font(&i18n.fonts().get("cyri").unwrap().asset_key);

        self.ui.clear_fonts(font);
        self.controls.fonts =
            Fonts::load(i18n.fonts(), &mut self.ui).expect("Impossible to load fonts!");
    }

    pub fn set_scale_mode(&mut self, scale_mode: ui::ScaleMode) {
        self.ui.set_scaling_mode(scale_mode);
    }

    pub fn select_character(&mut self, id: CharacterId) { self.select_character = Some(id); }

    pub fn display_error(&mut self, error: String) { self.error = Some(error); }

    // TODO: do we need whole client here or just character list?
    pub fn maintain(&mut self, global_state: &mut GlobalState, client: &Client) -> Vec<Event> {
        let mut events = Vec::new();
        let i18n = global_state.i18n.read();
        if !client.character_list().loading
            && matches!(self.controls.mode, Mode::Select {
                info_content: Some(InfoContent::LoadingCharacters | InfoContent::CreatingCharacter),
                ..
            })
        {
            self.controls.pending = client.pending_keeper();
            if let Some(saved) = &self.controls.pending
                && let Some(id) = client
                    .character_list()
                    .characters
                    .iter()
                    .find(|c| c.keeper.is_some_and(|s| s.request == saved.request))
                    .and_then(|c| c.character.id)
            {
                self.controls.witnessed = Some(saved.request);
                self.select_character = Some(id);
                client.acknowledge_keeper(saved.request);
                self.controls.pending = None;
            } else if self.error.is_none()
                && client.character_list().characters.is_empty()
                && matches!(self.controls.mode, Mode::Select {
                    info_content: Some(InfoContent::LoadingCharacters),
                    ..
                })
            {
                self.controls.mode = Mode::create(self.controls.pending.as_ref());
                self.enter_pressed = false;
            }
        }
        let (mut messages, _) = self.ui.maintain(
            self.controls
                .view(&global_state.settings, client, &self.error, &i18n),
            global_state.window.renderer_mut(),
            None,
            &mut global_state.clipboard,
        );

        if self.enter_pressed {
            self.enter_pressed = false;
            messages.push(match self.controls.mode {
                Mode::Select { .. } => Message::EnterWorld,
                Mode::CreateOrEdit {
                    character_id: Some(id),
                    ..
                } => Message::ConfirmEdit(id),
                Mode::CreateOrEdit { .. } => Message::CreateCharacter,
            });
        }

        if let Some(id) = self.select_character.take() {
            messages.push(Message::Select(id))
        }

        messages.into_iter().for_each(|message| {
            self.controls
                .update(message, &mut events, &client.character_list().characters)
        });

        events
    }

    pub fn render<'a>(&'a self, drawer: &mut UiDrawer<'_, 'a>) { self.ui.render(drawer); }

    pub fn witness(&self, client: &Client) -> Option<Uuid> {
        if !matches!(self.controls.mode, Mode::Select {
            info_content: None,
            ..
        }) {
            return None;
        }
        client
            .character_list()
            .characters
            .iter()
            .find(|c| c.character.id == self.controls.selected)?
            .keeper
            .map(|s| s.request)
            .filter(|id| Some(*id) == self.controls.witnessed)
    }

    pub fn preview(&self) -> Option<bool> {
        match self.controls.mode {
            Mode::CreateOrEdit { rear, .. } => Some(rear),
            Mode::Select { .. } => None,
        }
    }
}

#[derive(Default)]
struct Sliders {
    hair_style: slider::State,
    hair_color: slider::State,
    skin: slider::State,
    eyes: slider::State,
    eye_color: slider::State,
    accessory: slider::State,
    beard: slider::State,
    height_scale: slider::State,
}
