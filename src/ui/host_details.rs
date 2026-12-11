use crate::app::{App, Message, StorageScope};
use crate::model::{AuthMethod, ConnectionEntry, Protocol};
use crate::theme::{
    badge_style, card_style, danger_button, palette, primary_button, protocol_color,
    secondary_button,
};
use iced::widget::{button, column, container, row, scrollable, text, Space};
use iced::{Alignment, Element, Length};

pub fn view_host_details<'a>(
    app: &'a App,
    conn: &'a ConnectionEntry,
    scope: StorageScope,
) -> Element<'a, Message> {
    let dark = app.config.dark_mode;
    let p = palette(dark);
    let color = protocol_color(conn.protocol);

    let folder_path = conn
        .folder_id
        .and_then(|fid| app.vault_ref(scope).map(|v| v.folder_full_path(fid)))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Raiz / Sem pasta".to_string());

    let scope_badge_color = match scope {
        StorageScope::Drive => p.accent,
        StorageScope::Local => p.text_muted,
    };
    let scope_badge_label = match scope {
        StorageScope::Drive => "☁ Google Drive",
        StorageScope::Local => "💻 Local",
    };

    let fav_label = if conn.favorite {
        "★ Favorito"
    } else {
        "☆ Favoritar"
    };

    let mut actions_row = row![
        button(text("Conectar").size(13))
            .padding([8, 18])
            .style(primary_button(dark))
            .on_press(Message::ConnectById(conn.id)),
        button(text("Abrir SFTP").size(13))
            .padding([8, 16])
            .style(secondary_button(dark))
            .on_press(Message::OpenSftpForHost(conn.id)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if conn.protocol == Protocol::Rdp {
        actions_row = actions_row.push(
            button(text("Abrir Externo").size(13))
                .padding([8, 14])
                .style(secondary_button(dark))
                .on_press(Message::LaunchExternalRdpById(conn.id)),
        );
    }

    actions_row = actions_row
        .push(
            button(text("Editar").size(13))
                .padding([8, 16])
                .style(secondary_button(dark))
                .on_press(Message::OpenEditConnectionModal(conn.id)),
        )
        .push(
            button(text("Mover").size(13))
                .padding([8, 16])
                .style(secondary_button(dark))
                .on_press(Message::StartQuickMoveHost(conn.id)),
        );

    if scope == StorageScope::Local && app.drive_vault.is_some() {
        actions_row = actions_row.push(
            button(text("Mover p/ Google Drive").size(12))
                .padding([8, 14])
                .style(secondary_button(dark))
                .on_press(Message::MoveConnectionToScope(conn.id, StorageScope::Drive)),
        );
    } else if scope == StorageScope::Drive {
        actions_row = actions_row.push(
            button(text("Mover p/ Local").size(12))
                .padding([8, 14])
                .style(secondary_button(dark))
                .on_press(Message::MoveConnectionToScope(conn.id, StorageScope::Local)),
        );
    }

    actions_row = actions_row.push(Space::new().width(Length::Fill)).push(
        button(text("Excluir").size(13))
            .padding([8, 14])
            .style(danger_button(dark))
            .on_press(Message::AskDeleteConnection(conn.id)),
    );

    let header_card = container(
        column![
            row![
                container(text(conn.protocol.short_badge()).size(11))
                    .padding([3, 8])
                    .style(badge_style(color)),
                container(text(scope_badge_label).size(11))
                    .padding([3, 8])
                    .style(badge_style(scope_badge_color)),
                column![
                    text(&conn.name).size(22).color(p.text_primary),
                    text(format!("Pasta: {folder_path}"))
                        .size(12)
                        .color(p.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
                button(text(fav_label).size(12).color(if conn.favorite {
                    p.warning
                } else {
                    p.text_muted
                }))
                .padding([6, 12])
                .style(secondary_button(dark))
                .on_press(Message::ToggleFavorite(conn.id)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            text("Dica: clique 2x rápido no host na barra lateral para conectar imediatamente.")
                .size(11)
                .color(p.text_muted),
            actions_row,
        ]
        .spacing(12),
    )
    .padding(18)
    .width(Length::Fill)
    .style(card_style(dark));

    let password_display = if conn.password.is_empty() {
        "—".to_string()
    } else if app.detail_show_password {
        conn.password.clone()
    } else {
        "••••••••••••".to_string()
    };

    let mut password_row = row![
        text("Senha").size(12).color(p.text_muted).width(140),
        text(password_display)
            .size(13)
            .color(p.text_primary)
            .width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if !conn.password.is_empty() {
        password_row = password_row
            .push(
                button(
                    text(if app.detail_show_password {
                        "Ocultar"
                    } else {
                        "Mostrar"
                    })
                    .size(11),
                )
                .padding([4, 10])
                .style(secondary_button(dark))
                .on_press(Message::ToggleDetailShowPassword),
            )
            .push(
                button(text("Copiar").size(11))
                    .padding([4, 10])
                    .style(secondary_button(dark))
                    .on_press(Message::CopyToClipboard(
                        "Senha".to_string(),
                        conn.password.clone(),
                    )),
            );
    }

    let mut info_col = column![
        text("Informações da Conexão").size(15).color(p.text_primary),
        info_row("Protocolo", conn.protocol.label().to_string(), dark),
        info_row_with_copy(
            "Host / IP",
            conn.host.clone(),
            "Host",
            conn.host.clone(),
            dark,
        ),
        info_row("Porta", conn.port.to_string(), dark),
        if conn.username.trim().is_empty() {
            info_row("Usuário", "—".to_string(), dark)
        } else {
            info_row_with_copy(
                "Usuário",
                conn.username.clone(),
                "Usuário",
                conn.username.clone(),
                dark,
            )
        },
        info_row("Autenticação", conn.auth_method.label().to_string(), dark),
        password_row,
    ]
    .spacing(8);

    if matches!(conn.protocol, Protocol::Ssh | Protocol::Sftp) {
        match conn.auth_method {
            AuthMethod::PrivateKeyFile => {
                let key_display = if conn.private_key_path.trim().is_empty() {
                    "—".to_string()
                } else {
                    conn.private_key_path.clone()
                };
                info_col = info_col.push(info_row("Chave Privada", key_display, dark));
            }
            AuthMethod::PrivateKeyInline => {
                info_col = info_col.push(info_row(
                    "Chave Privada",
                    "Chave PEM/OpenSSH embutida".to_string(),
                    dark,
                ));
            }
            _ => {}
        }
    }

    let info_card = container(info_col)
        .padding(16)
        .width(Length::Fill)
        .style(card_style(dark));

    let proto_col = match conn.protocol {
        Protocol::Rdp => {
            let res = if conn.rdp.fullscreen {
                "Tela cheia".to_string()
            } else {
                format!("{} x {}", conn.rdp.width, conn.rdp.height)
            };
            column![
                text("Opções RDP").size(15).color(p.text_primary),
                info_row(
                    "Domínio",
                    if conn.rdp.domain.trim().is_empty() {
                        "—".to_string()
                    } else {
                        conn.rdp.domain.clone()
                    },
                    dark,
                ),
                info_row("Resolução", res, dark),
                info_row(
                    "Ignorar Certificado",
                    if conn.rdp.ignore_cert { "Sim" } else { "Não" }.to_string(),
                    dark,
                ),
                info_row(
                    "Área de Transferência",
                    if conn.rdp.clipboard {
                        "Bidirecional"
                    } else {
                        "Desativada"
                    }
                    .to_string(),
                    dark,
                ),
                info_row(
                    "Resolução Dinâmica",
                    if conn.rdp.dynamic_resolution {
                        "Sim"
                    } else {
                        "Não"
                    }
                    .to_string(),
                    dark,
                ),
                info_row(
                    "Argumentos Extras",
                    if conn.rdp.extra_args.trim().is_empty() {
                        "—".to_string()
                    } else {
                        conn.rdp.extra_args.clone()
                    },
                    dark,
                ),
            ]
            .spacing(8)
        }
        Protocol::Ssh => column![
            text("Opções SSH").size(15).color(p.text_primary),
            info_row(
                "Área de Transferência",
                if conn.ssh.clipboard {
                    "Bidirecional (OSC 52 / copiar e colar)"
                } else {
                    "Desativada"
                }
                .to_string(),
                dark,
            ),
            info_row(
                "Dimensão Inicial",
                format!("{} x {}", conn.ssh.term_cols, conn.ssh.term_rows),
                dark,
            ),
            info_row("Keepalive", format!("{}s", conn.ssh.keepalive_secs), dark),
            info_row(
                "Comando Inicial",
                if conn.ssh.initial_command.trim().is_empty() {
                    "—".to_string()
                } else {
                    conn.ssh.initial_command.clone()
                },
                dark,
            ),
        ]
        .spacing(8),
        Protocol::Sftp => column![
            text("Opções SFTP").size(15).color(p.text_primary),
            info_row(
                "Diretório Inicial",
                if conn.sftp.initial_path.trim().is_empty() {
                    ".".to_string()
                } else {
                    conn.sftp.initial_path.clone()
                },
                dark,
            ),
        ]
        .spacing(8),
        Protocol::Vnc => column![
            text("Opções VNC").size(15).color(p.text_primary),
            info_row(
                "Somente Visualização",
                if conn.vnc.view_only { "Sim" } else { "Não" }.to_string(),
                dark,
            ),
            info_row(
                "Sessão Compartilhada",
                if conn.vnc.shared { "Sim" } else { "Não" }.to_string(),
                dark,
            ),
            info_row(
                "Área de Transferência",
                if conn.vnc.clipboard {
                    "Bidirecional"
                } else {
                    "Desativada"
                }
                .to_string(),
                dark,
            ),
            info_row(
                "Argumentos Extras",
                if conn.vnc.extra_args.trim().is_empty() {
                    "—".to_string()
                } else {
                    conn.vnc.extra_args.clone()
                },
                dark,
            ),
        ]
        .spacing(8),
    };

    let proto_card = container(proto_col)
        .padding(16)
        .width(Length::Fill)
        .style(card_style(dark));

    let last_conn = conn
        .last_connected_at
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%d/%m/%Y %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "Nunca conectado".to_string());
    let created = conn
        .created_at
        .with_timezone(&chrono::Local)
        .format("%d/%m/%Y %H:%M")
        .to_string();
    let updated = conn
        .updated_at
        .with_timezone(&chrono::Local)
        .format("%d/%m/%Y %H:%M")
        .to_string();

    let notes_card = container(
        column![
            text("Notas e Histórico").size(15).color(p.text_primary),
            info_row(
                "Notas",
                if conn.notes.trim().is_empty() {
                    "Sem notas.".to_string()
                } else {
                    conn.notes.clone()
                },
                dark,
            ),
            info_row("Última Conexão", last_conn, dark),
            info_row("Criado em", created, dark),
            info_row("Atualizado em", updated, dark),
        ]
        .spacing(8),
    )
    .padding(16)
    .width(Length::Fill)
    .style(card_style(dark));

    let body = column![header_card, info_card, proto_card, notes_card]
        .spacing(14)
        .padding(20);

    scrollable(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn info_row<'a>(label: &'static str, value: String, dark: bool) -> Element<'a, Message> {
    let p = palette(dark);
    row![
        text(label).size(12).color(p.text_muted).width(140),
        text(value)
            .size(13)
            .color(p.text_primary)
            .width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn info_row_with_copy<'a>(
    label: &'static str,
    value: String,
    copy_label: &'static str,
    copy_value: String,
    dark: bool,
) -> Element<'a, Message> {
    let p = palette(dark);
    row![
        text(label).size(12).color(p.text_muted).width(140),
        text(value)
            .size(13)
            .color(p.text_primary)
            .width(Length::Fill),
        button(text("Copiar").size(11))
            .padding([4, 10])
            .style(secondary_button(dark))
            .on_press(Message::CopyToClipboard(copy_label.to_string(), copy_value)),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}
