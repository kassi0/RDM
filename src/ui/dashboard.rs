use crate::app::{App, Message, StorageScope};
use crate::icon::app_logo;
use crate::model::{ConnectionEntry, Protocol};
use crate::theme::{
    badge_style, card_style, input_style, palette, primary_button, protocol_color,
    secondary_button,
};
use iced::widget::{button, column, container, pick_list, row, scrollable, text, text_input, Space};
use iced::{Alignment, Element, Length};

pub fn view_dashboard(app: &App) -> Element<'_, Message> {
    let dark = app.config.dark_mode;
    let p = palette(dark);

    let quick_connect_card = container(
        column![
            row![
                app_logo(26.0),
                column![
                    text("Conexão Rápida").size(16).color(p.text_primary),
                    text("Conecte instantaneamente sem salvar no cofre, ou clique em '+ Conexão' na barra lateral.")
                        .size(12)
                        .color(p.text_muted),
                ]
                .spacing(2),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            row![
                pick_list(
                    &Protocol::ALL[..],
                    Some(app.quick_protocol),
                    Message::QuickProtocolChanged
                )
                .width(160)
                .padding(8),
                text_input("Host ou IP", &app.quick_host)
                    .on_input(Message::QuickHostChanged)
                    .on_submit(Message::QuickConnectSubmit)
                    .padding(8)
                    .width(Length::FillPortion(3))
                    .style(input_style(dark)),
                text_input("Porta", &app.quick_port)
                    .on_input(Message::QuickPortChanged)
                    .on_submit(Message::QuickConnectSubmit)
                    .padding(8)
                    .width(Length::FillPortion(1))
                    .style(input_style(dark)),
                text_input("Usuário", &app.quick_username)
                    .on_input(Message::QuickUsernameChanged)
                    .on_submit(Message::QuickConnectSubmit)
                    .padding(8)
                    .width(Length::FillPortion(2))
                    .style(input_style(dark)),
                text_input("Senha (opcional)", &app.quick_password)
                    .on_input(Message::QuickPasswordChanged)
                    .on_submit(Message::QuickConnectSubmit)
                    .secure(true)
                    .padding(8)
                    .width(Length::FillPortion(2))
                    .style(input_style(dark)),
                button(text("Conectar").size(13))
                    .padding([9, 16])
                    .style(primary_button(dark))
                    .on_press(Message::QuickConnectSubmit),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(card_style(dark));

    let drive_card = {
        let status_text = if let Some(tokens) = &app.config.google_tokens {
            let last_sync = app
                .config
                .last_sync_at
                .map(|dt| dt.with_timezone(&chrono::Local).format("%d/%m/%Y %H:%M").to_string())
                .unwrap_or_else(|| "Ainda não sincronizado nesta sessão".to_string());
            let drive_rev = app.drive_vault.as_ref().map_or(0, |v| v.revision);
            let drive_cnt = app.drive_vault.as_ref().map_or(0, |v| v.connections.len());
            let local_cnt = app.local_vault.connections.len();
            format!(
                "Conta: {} • Google Drive: {} conexões (rev. {}) • Pasta Local: {} conexões • Último sync: {}",
                tokens.email, drive_cnt, drive_rev, local_cnt, last_sync
            )
        } else {
            format!(
                "Nenhuma conta Gmail conectada ({} conexões locais). Conecte seu Gmail em Configurações para usar e sincronizar o Google Drive.",
                app.local_vault.connections.len()
            )
        };

        let action_btn = if app.config.google_tokens.is_some() {
            button(text(if app.sync_busy { "Sincronizando..." } else { "Sincronizar Agora" }).size(12))
                .padding([7, 14])
                .style(primary_button(dark))
                .on_press(Message::SyncNow)
        } else {
            button(text("Configurar Gmail / Drive").size(12))
                .padding([7, 14])
                .style(secondary_button(dark))
                .on_press(Message::SelectTab(crate::app::TabKind::Settings))
        };

        container(
            row![
                column![
                    text("Sincronização Criptografada Google Drive").size(15).color(p.text_primary),
                    text(status_text).size(12).color(p.text_muted),
                ]
                .spacing(4)
                .width(Length::Fill),
                action_btn,
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding(16)
        .width(Length::Fill)
        .style(card_style(dark))
    };

    let all = app.all_connections();
    let favorites: Vec<(StorageScope, &ConnectionEntry)> =
        all.iter().copied().filter(|(_, c)| c.favorite).collect();

    let mut recents: Vec<(StorageScope, &ConnectionEntry)> = all
        .into_iter()
        .filter(|(_, c)| c.last_connected_at.is_some())
        .collect();
    recents.sort_by_key(|(_, a)| std::cmp::Reverse(a.last_connected_at));
    recents.truncate(8);

    let fav_section = connection_card_grid(
        "Favoritos",
        &favorites,
        "Marque conexões com ★ na barra lateral para acesso rápido.",
        dark,
    );

    let recent_section = connection_card_grid(
        "Conexões Recentes",
        &recents,
        "Suas conexões utilizadas recentemente aparecerão aqui.",
        dark,
    );

    let body = column![
        quick_connect_card,
        drive_card,
        fav_section,
        recent_section,
    ]
    .spacing(16)
    .padding(20);

    scrollable(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn connection_card_grid<'a>(
    title: &'static str,
    items: &[(StorageScope, &'a ConnectionEntry)],
    empty_msg: &'static str,
    dark: bool,
) -> Element<'a, Message> {
    let p = palette(dark);
    let mut col = column![text(title).size(15).color(p.text_primary)].spacing(10);

    if items.is_empty() {
        col = col.push(
            container(text(empty_msg).size(12).color(p.text_muted))
                .padding(14)
                .width(Length::Fill)
                .style(card_style(dark)),
        );
        return col.into();
    }

    for chunk in items.chunks(3) {
        let mut r = row![].spacing(12);
        for &(scope, conn) in chunk {
            let color = protocol_color(conn.protocol);
            let scope_color = match scope {
                StorageScope::Drive => p.accent,
                StorageScope::Local => p.text_muted,
            };
            let card = container(
                column![
                    row![
                        container(text(conn.protocol.short_badge()).size(10))
                            .padding([2, 7])
                            .style(badge_style(color)),
                        container(text(scope.short_badge()).size(10))
                            .padding([2, 6])
                            .style(badge_style(scope_color)),
                        Space::new().width(Length::Fill),
                        button(text("Info").size(11))
                            .padding([3, 8])
                            .style(secondary_button(dark))
                            .on_press(Message::HostClicked(conn.id)),
                        button(text("✎").size(12))
                            .padding([3, 7])
                            .style(secondary_button(dark))
                            .on_press(Message::OpenEditConnectionModal(conn.id)),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                    text(&conn.name).size(14).color(p.text_primary),
                    text(conn.display_address()).size(12).color(p.text_muted),
                    Space::new().height(4),
                    row![
                        button(text("Conectar").size(12))
                            .padding([6, 12])
                            .width(Length::FillPortion(2))
                            .style(primary_button(dark))
                            .on_press(Message::ConnectById(conn.id)),
                        button(text("SFTP").size(12))
                            .padding([6, 10])
                            .width(Length::FillPortion(1))
                            .style(secondary_button(dark))
                            .on_press(Message::OpenSftpForHost(conn.id)),
                    ]
                    .spacing(6),
                ]
                .spacing(6),
            )
            .padding(14)
            .width(Length::FillPortion(1))
            .style(card_style(dark));

            r = r.push(card);
        }
        for _ in chunk.len()..3 {
            r = r.push(Space::new().width(Length::FillPortion(1)));
        }
        col = col.push(r);
    }

    col.into()
}
