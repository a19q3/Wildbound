use super::{Imgs, LoginInfo, Message};
use crate::ui::{
    fonts::IcedFonts as Fonts,
    ice::{Element, style},
};
use i18n::Localization;
use iced::{Align, Button, Column, Container, Length, Text, button};

#[derive(Default)]
pub struct Prompt {
    submit: button::State,
}
impl Prompt {
    pub(super) fn view(
        &mut self,
        fonts: &Fonts,
        _: &Imgs,
        _: &LoginInfo,
        _: &Option<String>,
        i18n: &Localization,
        button_style: style::button::Style,
    ) -> Element<'_, Message> {
        let submit = Button::new(
            &mut self.submit,
            Text::new(i18n.get_msg("orun-joyid"))
                .size(fonts.cyri.scale(19))
                .horizontal_alignment(iced::HorizontalAlignment::Center)
                .vertical_alignment(iced::VerticalAlignment::Center),
        )
        .width(Length::Units(265))
        .height(Length::Units(44))
        .style(button_style)
        .on_press(Message::CredentialsSubmit);
        let body = Column::with_children(vec![
            Text::new("WILDBOUND").size(fonts.cyri.scale(26)).into(),
            Text::new(i18n.get_msg("orun-signin-info"))
                .size(fonts.cyri.scale(15))
                .into(),
            submit.into(),
        ])
        .max_width(340)
        .spacing(14)
        .align_items(Align::Center);
        let frame = Container::new(body).padding(24).style(
            style::container::Style::color_with_double_cornerless_border(
                (32, 52, 57, 255).into(),
                (15, 36, 40, 255).into(),
                (184, 95, 67, 255).into(),
            ),
        );
        Container::new(frame)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x()
            .center_y()
            .into()
    }
}
