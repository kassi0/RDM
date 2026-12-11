use crate::app::{ClosePromptState, Message};
use crate::icon::app_logo;
use crate::theme::{card_style, danger_button, palette, primary_button, secondary_button};
use iced::widget::{button, checkbox, column, container, opaque, row, text, Space};
use iced::{Alignment, Background, Border, Color, Element, Length};

pub fn view_close_prompt(
    prompt: &ClosePromptState,
    drive_connected: bool,
    dark: bool,
) -> Element<'_, Message> {
    let p = palette(dark);

    let header = row![
        app_logo(32.0),
        column![
            text("Fechar Remote Access Manager")
                .size(17)
                .color(p.text_primary),
            text("Escolha como deseja proceder ao fechar a janela principal.")
                .size(12)
                .color(p.text_muted),
        ]
        .spacing(2),
        Space::new().width(Length::Fill),
        button(text("×").size(14))
            .padding([2, 8])
            .style(secondary_button(dark))
            .on_press(Message::ClosePromptCancel),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut body = column![
        header,
        text("Você pode minimizar para a bandeja do sistema (Systray) para manter o programa pronto para uso rápido, ou encerrá-lo completamente.")
            .size(13)
            .color(p.text_primary),
    ]
    .spacing(12);

    if prompt.active_sessions > 0 {
        let session_word = if prompt.active_sessions == 1 {
            "sessão ativa"
        } else {
            "sessões ativas"
        };
        let info_box = container(
            text(format!(
                "Você possui {} {session_word}. Minimizando para a bandeja, elas continuarão conectadas em segundo plano.",
                prompt.active_sessions
            ))
            .size(12)
            .color(p.text_primary),
        )
        .padding(10)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.bg_elevated)),
            border: Border {
                color: p.accent,
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        });
        body = body.push(info_box);
    }

    let dont_ask_label = if drive_connected {
        "Não perguntar novamente (salvar nas Configurações e sincronizar no Google Drive)"
    } else {
        "Não perguntar novamente (salvar preferência nas Configurações)"
    };

    body = body.push(
        checkbox(prompt.dont_ask_again)
            .label(dont_ask_label)
            .on_toggle(Message::ClosePromptDontAskChanged),
    );

    let actions = row![
        button(text("Cancelar").size(12))
            .padding([8, 12])
            .style(secondary_button(dark))
            .on_press(Message::ClosePromptCancel),
        Space::new().width(Length::Fill),
        button(text("Encerrar Aplicativo").size(12))
            .padding([8, 14])
            .style(danger_button(dark))
            .on_press(Message::ClosePromptConfirmExit),
        button(text("Minimizar para Systray").size(13))
            .padding([8, 16])
            .style(primary_button(dark))
            .on_press(Message::ClosePromptConfirmTray),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    body = body.push(Space::new().height(4)).push(actions);

    let card = container(body.max_width(500))
        .padding(22)
        .max_width(540)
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
