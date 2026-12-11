use crate::app::{Message, RdpPromptState, StorageScope};
use crate::icon::app_logo;
use crate::model::Protocol;
use crate::protocols::rdp::format_rdp_target;
use crate::theme::{
    badge_style, card_style, input_style, palette, primary_button, protocol_color,
    secondary_button,
};
use iced::widget::{
    button, checkbox, column, container, opaque, row, scrollable, text, text_input, Id, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length};

pub const RDP_PROMPT_USER_ID: &str = "rdp_prompt_user";
pub const RDP_PROMPT_DOMAIN_ID: &str = "rdp_prompt_domain";
pub const RDP_PROMPT_PASS_ID: &str = "rdp_prompt_pass";

pub fn view_rdp_prompt<'a>(prompt: &'a RdpPromptState, dark: bool) -> Element<'a, Message> {
    let p = palette(dark);
    let target = format_rdp_target(&prompt.connection.host, prompt.connection.port);
    let host_title = if prompt.connection.name.trim().is_empty() {
        target.clone()
    } else {
        format!("{} ({target})", prompt.connection.name.trim())
    };

    let mut badges = row![
        app_logo(22.0),
        container(text("RDP").size(11))
            .padding([3, 8])
            .style(badge_style(protocol_color(Protocol::Rdp))),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if let Some(scope) = prompt.saved_scope {
        let (label, color) = match scope {
            StorageScope::Drive => ("☁ Google Drive", p.accent),
            StorageScope::Local => ("💻 Local", p.text_muted),
        };
        badges = badges.push(
            container(text(label).size(11))
                .padding([3, 8])
                .style(badge_style(color)),
        );
    }

    let header = column![
        row![
            badges,
            Space::new().width(Length::Fill),
            button(text("×").size(14))
                .padding([2, 8])
                .style(secondary_button(dark))
                .on_press(Message::RdpPromptCancel),
        ]
        .align_y(Alignment::Center),
        text("Credenciais RDP").size(18).color(p.text_primary),
        text(host_title).size(12).color(p.text_muted),
    ]
    .spacing(6);

    let mut body = column![header].spacing(12);

    let notes_trimmed = prompt.connection.notes.trim();
    if !notes_trimmed.is_empty() {
        let notes_preview = container(
            column![
                row![
                    text("Notas do host").size(11).color(p.text_muted),
                    Space::new().width(Length::Fill),
                    button(text("Copiar").size(11))
                        .padding([2, 8])
                        .style(secondary_button(dark))
                        .on_press(Message::CopyToClipboard(
                            "Notas".into(),
                            prompt.connection.notes.clone(),
                        )),
                ]
                .align_y(Alignment::Center),
                scrollable(text(notes_trimmed).size(12).color(p.text_primary))
                    .height(Length::Shrink)
                    .width(Length::Fill),
            ]
            .spacing(6),
        )
        .padding(10)
        .width(Length::Fill)
        .max_height(110)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.bg_elevated)),
            border: Border {
                color: p.border,
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        });

        body = body.push(notes_preview);
    }

    let fields = column![
        column![
            text("Usuário").size(12).color(p.text_muted),
            text_input(
                "Ex: administrator ou DOMINIO\\usuario",
                &prompt.username
            )
            .id(Id::new(RDP_PROMPT_USER_ID))
            .on_input(Message::RdpPromptUsernameChanged)
            .on_submit(Message::RdpPromptSubmit)
            .padding(9)
            .style(input_style(dark)),
        ]
        .spacing(4),
        column![
            text("Domínio (opcional)").size(12).color(p.text_muted),
            text_input(
                "Ex: CORP ou deixe vazio para conta local",
                &prompt.domain
            )
            .id(Id::new(RDP_PROMPT_DOMAIN_ID))
            .on_input(Message::RdpPromptDomainChanged)
            .on_submit(Message::RdpPromptSubmit)
            .padding(9)
            .style(input_style(dark)),
        ]
        .spacing(4),
        column![
            text("Senha").size(12).color(p.text_muted),
            row![
                text_input("Digite a senha", &prompt.password)
                    .id(Id::new(RDP_PROMPT_PASS_ID))
                    .on_input(Message::RdpPromptPasswordChanged)
                    .on_submit(Message::RdpPromptSubmit)
                    .secure(!prompt.show_password)
                    .padding(9)
                    .width(Length::Fill)
                    .style(input_style(dark)),
                button(
                    text(if prompt.show_password {
                        "Ocultar"
                    } else {
                        "Mostrar"
                    })
                    .size(12)
                )
                .padding([9, 12])
                .style(secondary_button(dark))
                .on_press(Message::RdpPromptToggleShowPassword),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(4),
    ]
    .spacing(10);

    body = body.push(fields);

    if prompt.saved_scope.is_some() {
        body = body.push(
            checkbox(prompt.save_credentials)
                .label("Salvar credenciais neste host")
                .on_toggle(Message::RdpPromptSaveCredentialsChanged),
        );
    }

    if let Some(err) = &prompt.error {
        body = body.push(text(err).size(12).color(p.danger));
    }

    let actions = row![
        button(text("Cancelar").size(13))
            .padding([8, 16])
            .style(secondary_button(dark))
            .on_press(Message::RdpPromptCancel),
        Space::new().width(Length::Fill),
        button(text("Sem senha").size(13))
            .padding([8, 14])
            .style(secondary_button(dark))
            .on_press(Message::RdpPromptConnectWithoutPassword),
        button(text("Conectar").size(13))
            .padding([8, 18])
            .style(primary_button(dark))
            .on_press(Message::RdpPromptSubmit),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    body = body.push(Space::new().height(2)).push(actions);

    let card = container(body.max_width(460))
        .padding(22)
        .max_width(500)
        .style(card_style(dark));

    let backdrop = container(
        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .padding(24),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(|_| container::Style {
        background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.62))),
        ..Default::default()
    });

    opaque(backdrop)
}
