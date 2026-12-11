use crate::app::{App, ConfirmDeleteTarget, Message, StorageScope};
use crate::icon::app_logo;
use crate::model::{ConnectionEntry, Folder, Protocol, Vault};
use crate::theme::{
    badge_style, card_style, danger_button, ghost_button, input_style, palette, primary_button,
    protocol_color, secondary_button, sidebar_bg,
};
use crate::ui::connection_form::FolderOption;
use iced::widget::{
    button, column, container, pick_list, row, scrollable, text, text_input, Space,
};
use iced::{Alignment, Element, Length};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

struct IndexedVault<'a> {
    folders_by_parent: HashMap<Option<Uuid>, Vec<&'a Folder>>,
    conns_by_folder: HashMap<Option<Uuid>, Vec<&'a ConnectionEntry>>,
}

impl<'a> IndexedVault<'a> {
    fn build(vault: &'a Vault) -> Self {
        let folder_ids: HashSet<Uuid> = vault.folders.iter().map(|f| f.id).collect();
        let mut folders_by_parent: HashMap<Option<Uuid>, Vec<&'a Folder>> = HashMap::new();
        for f in &vault.folders {
            let parent_key = f.parent_id.filter(|pid| folder_ids.contains(pid));
            folders_by_parent.entry(parent_key).or_default().push(f);
        }
        for list in folders_by_parent.values_mut() {
            list.sort_by_key(|a| a.name.to_lowercase());
        }

        let mut conns_by_folder: HashMap<Option<Uuid>, Vec<&'a ConnectionEntry>> = HashMap::new();
        for c in &vault.connections {
            let folder_key = c.folder_id.filter(|fid| folder_ids.contains(fid));
            conns_by_folder.entry(folder_key).or_default().push(c);
        }
        for list in conns_by_folder.values_mut() {
            list.sort_by_key(|a| a.name.to_lowercase());
        }

        Self {
            folders_by_parent,
            conns_by_folder,
        }
    }
}

pub fn view_sidebar(app: &App) -> Element<'_, Message> {
    let dark = app.config.dark_mode;
    let p = palette(dark);

    let header = row![
        app_logo(24.0),
        text("Remote Access Manager").size(15).color(p.text_primary),
        Space::new().width(Length::Fill),
        button(text("+ Conexão").size(12))
            .padding([5, 10])
            .style(primary_button(dark))
            .on_press(Message::OpenNewConnectionModal),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let search = text_input("Buscar host, nome, usuário...", &app.search_query)
        .on_input(Message::SearchChanged)
        .padding(7)
        .size(13)
        .style(input_style(dark));

    let mut filter_row = row![
        button(text("Todos").size(11))
            .padding([4, 8])
            .style(ghost_button(dark, app.protocol_filter.is_none()))
            .on_press(Message::SetProtocolFilter(None))
    ]
    .spacing(4);

    for proto in Protocol::ALL {
        let active = app.protocol_filter == Some(proto);
        filter_row = filter_row.push(
            button(text(proto.short_badge()).size(11))
                .padding([4, 8])
                .style(ghost_button(dark, active))
                .on_press(Message::SetProtocolFilter(Some(proto))),
        );
    }
    let filter_row = filter_row.width(Length::Fill);

    let folder_controls: Element<'_, Message> = if app.creating_folder {
        let label = if let Some(pid) = app.new_folder_parent_id {
            let path = app
                .vault_ref(app.new_folder_scope)
                .map(|v| v.folder_full_path(pid))
                .unwrap_or_default();
            format!("Nova subpasta em {path}")
        } else {
            format!("Nova pasta em {}", app.new_folder_scope.label())
        };
        column![
            text(label)
                .size(11)
                .color(p.text_muted)
                .width(Length::Fill)
                .wrapping(text::Wrapping::WordOrGlyph),
            row![
                text_input("Nome da pasta", &app.new_folder_name)
                    .on_input(Message::NewFolderNameChanged)
                    .on_submit(Message::ConfirmNewFolder)
                    .padding(6)
                    .size(12)
                    .style(input_style(dark)),
                button(text("OK").size(11))
                    .padding([6, 8])
                    .style(primary_button(dark))
                    .on_press(Message::ConfirmNewFolder),
                button(text("×").size(12))
                    .padding([5, 8])
                    .style(secondary_button(dark))
                    .on_press(Message::CancelNewFolder),
            ]
            .spacing(4)
            .width(Length::Fill)
            .align_y(Alignment::Center),
        ]
        .spacing(4)
        .width(Length::Fill)
        .into()
    } else {
        row![
            text(format!("Lista ({})", app.total_connection_count()))
                .size(12)
                .color(p.text_muted),
            Space::new().width(Length::Fill),
            button(text("Organizar").size(11))
                .padding([4, 7])
                .style(ghost_button(dark, app.organize_mode))
                .on_press(Message::ToggleOrganizeMode),
            button(text("Importar").size(11))
                .padding([4, 7])
                .style(secondary_button(dark))
                .on_press(Message::PickRdmImportFile),
            button(text("+ Pasta").size(11))
                .padding([4, 7])
                .style(secondary_button(dark))
                .on_press(Message::StartNewFolder(app.default_scope())),
        ]
        .spacing(4)
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .into()
    };

    let inline_action_card: Option<Element<'_, Message>> =
        if let Some(ren) = &app.quick_rename_host {
            Some(
                container(
                    column![
                        text("Renomear Host").size(12).color(p.text_primary),
                        row![
                            text_input("Novo nome", &ren.name)
                                .on_input(Message::QuickRenameHostChanged)
                                .on_submit(Message::ConfirmQuickRenameHost)
                                .padding(6)
                                .size(12)
                                .style(input_style(dark)),
                            button(text("Salvar").size(11))
                                .padding([6, 10])
                                .style(primary_button(dark))
                                .on_press(Message::ConfirmQuickRenameHost),
                            button(text("×").size(12))
                                .padding([5, 8])
                                .style(secondary_button(dark))
                                .on_press(Message::CancelQuickRenameHost),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(6),
                )
                .padding(8)
                .width(Length::Fill)
                .style(card_style(dark))
                .into(),
            )
        } else if let Some(mv) = &app.quick_move_host {
            let mut scope_row = row![text("Destino:").size(11).color(p.text_muted)]
                .spacing(6)
                .align_y(Alignment::Center);
            for sc in StorageScope::ALL {
                if sc == StorageScope::Drive && app.drive_vault.is_none() {
                    continue;
                }
                scope_row = scope_row.push(
                    button(text(sc.short_badge()).size(11))
                        .padding([4, 8])
                        .style(ghost_button(dark, mv.target_scope == sc))
                        .on_press(Message::QuickMoveHostScopeChanged(sc)),
                );
            }

            let options: Vec<FolderOption> = app
                .vault_ref(mv.target_scope)
                .map(|v| v.folder_options(None))
                .unwrap_or_else(|| vec![(None, "(Raiz / Sem pasta)".to_string())])
                .into_iter()
                .map(|(id, name)| FolderOption { id, name })
                .collect();
            let selected = options
                .iter()
                .find(|opt| opt.id == mv.target_folder_id)
                .cloned()
                .or_else(|| options.first().cloned());

            Some(
                container(
                    column![
                        text(format!("Mover '{}'", mv.conn_name))
                            .size(12)
                            .color(p.text_primary),
                        scope_row,
                        pick_list(options, selected, |opt| {
                            Message::QuickMoveHostTargetChanged(opt.id)
                        })
                        .width(Length::Fill)
                        .padding(6),
                        row![
                            button(text("Mover").size(11))
                                .padding([6, 12])
                                .style(primary_button(dark))
                                .on_press(Message::ConfirmQuickMoveHost),
                            button(text("Cancelar").size(11))
                                .padding([6, 10])
                                .style(secondary_button(dark))
                                .on_press(Message::CancelQuickMoveHost),
                        ]
                        .spacing(6),
                    ]
                    .spacing(6),
                )
                .padding(8)
                .width(Length::Fill)
                .style(card_style(dark))
                .into(),
            )
        } else if let Some(del) = &app.confirm_delete {
            let prompt = match del {
                ConfirmDeleteTarget::Connection { name, .. } => {
                    format!("Excluir host '{name}'?")
                }
                ConfirmDeleteTarget::Folder { name, .. } => {
                    format!("Excluir pasta '{name}'? (hosts serão mantidos)")
                }
            };
            Some(
                container(
                    column![
                        text(prompt).size(12).color(p.danger),
                        row![
                            button(text("Confirmar Exclusão").size(11))
                                .padding([6, 10])
                                .style(danger_button(dark))
                                .on_press(Message::ConfirmPendingDelete),
                            button(text("Cancelar").size(11))
                                .padding([6, 10])
                                .style(secondary_button(dark))
                                .on_press(Message::CancelPendingDelete),
                        ]
                        .spacing(6),
                    ]
                    .spacing(6),
                )
                .padding(8)
                .width(Length::Fill)
                .style(card_style(dark))
                .into(),
            )
        } else {
            None
        };

    let mut tree = column![]
        .spacing(4)
        .width(Length::Fill)
        .padding(iced::Padding {
            top: 0.0,
            right: 12.0,
            bottom: 6.0,
            left: 0.0,
        });

    if !app.search_query.trim().is_empty() || app.protocol_filter.is_some() {
        let mut any_match = false;
        if let Some(dv) = &app.drive_vault {
            let drive_filtered = dv.filtered_connections(&app.search_query, app.protocol_filter);
            if !drive_filtered.is_empty() {
                any_match = true;
                tree = tree.push(
                    text(format!("☁ Google Drive ({})", drive_filtered.len()))
                        .size(11)
                        .color(p.accent),
                );
                for conn in drive_filtered {
                    tree = tree.push(connection_row(
                        conn,
                        dark,
                        0,
                        app.organize_mode,
                        app.selected_connection_id == Some(conn.id),
                    ));
                }
            }
        }

        let local_filtered = app
            .local_vault
            .filtered_connections(&app.search_query, app.protocol_filter);
        if !local_filtered.is_empty() {
            any_match = true;
            tree = tree.push(Space::new().height(4));
            tree = tree.push(
                text(format!("💻 Local ({})", local_filtered.len()))
                    .size(11)
                    .color(p.text_muted),
            );
            for conn in local_filtered {
                tree = tree.push(connection_row(
                    conn,
                    dark,
                    0,
                    app.organize_mode,
                    app.selected_connection_id == Some(conn.id),
                ));
            }
        }

        if !any_match {
            tree = tree.push(
                text("Nenhuma conexão encontrada.")
                    .size(12)
                    .color(p.text_muted),
            );
        }
    } else {
        // 1. Google Drive Vault Section (when connected or has Drive cache/remote)
        if let Some(tokens) = &app.config.google_tokens {
            let arrow = if app.drive_section_expanded {
                "▾"
            } else {
                "▸"
            };
            let drive_count = app
                .drive_vault
                .as_ref()
                .map_or(0, |v| v.connections.len());
            let mut drive_header = row![
                button(
                    row![
                        text(arrow).size(12).color(p.accent),
                        text(format!("☁ Google Drive ({})", tokens.email))
                            .size(12)
                            .color(p.accent)
                            .width(Length::Fill)
                            .wrapping(text::Wrapping::WordOrGlyph),
                        text(format!("{drive_count}")).size(11).color(p.text_muted),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                )
                .width(Length::Fill)
                .padding([5, 6])
                .style(ghost_button(dark, false))
                .on_press(Message::ToggleDriveSection),
            ]
            .spacing(2)
            .width(Length::Fill)
            .align_y(Alignment::Center);

            if app.drive_vault.is_some() {
                drive_header = drive_header.push(
                    button(text("+").size(12))
                        .padding([3, 6])
                        .style(ghost_button(dark, false))
                        .on_press(Message::StartNewFolder(StorageScope::Drive)),
                );
            }
            tree = tree.push(drive_header);

            if app.drive_section_expanded {
                if let Some(dv) = &app.drive_vault {
                    if dv.connections.is_empty() && dv.folders.is_empty() {
                        tree = tree.push(
                            row![
                                Space::new().width(12),
                                text("Nenhuma conexão salva no Drive ainda.")
                                    .size(11)
                                    .color(p.text_muted),
                            ],
                        );
                    } else {
                        let indexed = IndexedVault::build(dv);
                        tree = append_indexed_level(tree, app, &indexed, None, 1, dark);
                        if let Some(root_conns) = indexed.conns_by_folder.get(&None) {
                            for conn in root_conns {
                                tree = tree.push(connection_row(
                                    conn,
                                    dark,
                                    1,
                                    app.organize_mode,
                                    app.selected_connection_id == Some(conn.id),
                                ));
                            }
                        }
                    }
                } else {
                    // Drive encrypted with different password
                    tree = tree.push(
                        container(
                            column![
                                text("Digite a senha mestra do Google Drive:")
                                    .size(11)
                                    .color(p.text_muted),
                                row![
                                    text_input("Senha do Drive", &app.drive_unlock_password)
                                        .on_input(Message::DriveUnlockPasswordChanged)
                                        .on_submit(Message::SubmitDriveUnlockPassword)
                                        .secure(true)
                                        .padding(6)
                                        .size(12)
                                        .style(input_style(dark)),
                                    button(text("Abrir").size(11))
                                        .padding([6, 10])
                                        .style(primary_button(dark))
                                        .on_press(Message::SubmitDriveUnlockPassword),
                                ]
                                .spacing(4)
                                .align_y(Alignment::Center),
                            ]
                            .spacing(6),
                        )
                        .padding(8)
                        .width(Length::Fill)
                        .style(card_style(dark)),
                    );
                }
            }
            tree = tree.push(Space::new().height(6));
        }

        // 2. Dedicated Local Folder / Vault Section (always separate from Google Drive!)
        let local_arrow = if app.local_section_expanded {
            "▾"
        } else {
            "▸"
        };
        let local_count = app.local_vault.connections.len();
        let local_header = row![
            button(
                row![
                    text(local_arrow).size(12).color(p.text_muted),
                    text("💻 Local (Este computador)")
                        .size(12)
                        .color(p.text_primary)
                        .width(Length::Fill)
                        .wrapping(text::Wrapping::WordOrGlyph),
                    text(format!("{local_count}")).size(11).color(p.text_muted),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            )
            .width(Length::Fill)
            .padding([5, 6])
            .style(ghost_button(dark, false))
            .on_press(Message::ToggleLocalSection),
            button(text("+").size(12))
                .padding([3, 6])
                .style(ghost_button(dark, false))
                .on_press(Message::StartNewFolder(StorageScope::Local)),
        ]
        .spacing(2)
        .width(Length::Fill)
        .align_y(Alignment::Center);
        tree = tree.push(local_header);

        if app.local_section_expanded {
            if app.local_vault.connections.is_empty() && app.local_vault.folders.is_empty() {
                tree = tree.push(row![
                    Space::new().width(12),
                    text("Sem conexões locais. Dados salvos apenas neste PC aparecem aqui.")
                        .size(11)
                        .color(p.text_muted),
                ]);
            } else {
                let indexed = IndexedVault::build(&app.local_vault);
                tree = append_indexed_level(tree, app, &indexed, None, 1, dark);
                if let Some(root_conns) = indexed.conns_by_folder.get(&None) {
                    for conn in root_conns {
                        tree = tree.push(connection_row(
                            conn,
                            dark,
                            1,
                            app.organize_mode,
                            app.selected_connection_id == Some(conn.id),
                        ));
                    }
                }
            }
        }
    }

    let mut content = column![header, search, filter_row, folder_controls]
        .spacing(10)
        .padding(12)
        .height(Length::Fill);

    if let Some(card) = inline_action_card {
        content = content.push(card);
    }

    content = content.push(
        scrollable(tree)
            .width(Length::Fill)
            .height(Length::Fill)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(6).scroller_width(6),
            )),
    );

    container(content)
        .width(370)
        .height(Length::Fill)
        .style(sidebar_bg(dark))
        .into()
}

fn append_indexed_level<'a>(
    mut tree: iced::widget::Column<'a, Message>,
    app: &'a App,
    indexed: &IndexedVault<'a>,
    parent_id: Option<Uuid>,
    depth: usize,
    dark: bool,
) -> iced::widget::Column<'a, Message> {
    let p = palette(dark);
    let Some(folders) = indexed.folders_by_parent.get(&parent_id) else {
        return tree;
    };

    for folder in folders {
        let arrow = if folder.expanded { "▾" } else { "▸" };
        let folder_conns = indexed.conns_by_folder.get(&Some(folder.id));
        let count = folder_conns.map_or(0, |v| v.len());

        let indent = (depth.min(4) as f32) * 8.0;
        let mut folder_header = row![
            Space::new().width(indent),
            button(
                row![
                    text(arrow).size(12).color(p.text_muted),
                    text(&folder.name)
                        .size(13)
                        .color(p.text_primary)
                        .width(Length::Fill)
                        .wrapping(text::Wrapping::WordOrGlyph),
                    text(format!("{count}")).size(11).color(p.text_muted),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            )
            .width(Length::Fill)
            .padding([5, 6])
            .style(ghost_button(dark, false))
            .on_press(Message::ToggleFolder(folder.id)),
        ]
        .spacing(2)
        .width(Length::Fill)
        .align_y(Alignment::Center);

        if !app.organize_mode {
            folder_header = folder_header.push(
                button(text("✎").size(11))
                    .padding([4, 6])
                    .style(ghost_button(dark, false))
                    .on_press(Message::OpenFolderForm(folder.id)),
            );
        }

        tree = tree.push(folder_header);

        if app.organize_mode {
            let org_row = row![
                Space::new().width(indent + 12.0),
                button(text("+ Subpasta").size(10))
                    .padding([3, 7])
                    .style(secondary_button(dark))
                    .on_press(Message::StartNewSubfolder(folder.id)),
                button(text("Editar").size(10))
                    .padding([3, 7])
                    .style(secondary_button(dark))
                    .on_press(Message::OpenFolderForm(folder.id)),
                button(text("Excluir").size(10).color(p.danger))
                    .padding([3, 7])
                    .style(secondary_button(dark))
                    .on_press(Message::AskDeleteFolder(folder.id)),
            ]
            .spacing(4)
            .width(Length::Fill)
            .align_y(Alignment::Center);
            tree = tree.push(org_row);
        }

        if folder.expanded {
            tree = append_indexed_level(tree, app, indexed, Some(folder.id), depth + 1, dark);
            if let Some(conns) = folder_conns {
                for conn in conns {
                    tree = tree.push(connection_row(
                        conn,
                        dark,
                        depth + 1,
                        app.organize_mode,
                        app.selected_connection_id == Some(conn.id),
                    ));
                }
            }
        }
    }

    tree
}

fn connection_row<'a>(
    conn: &'a ConnectionEntry,
    dark: bool,
    depth: usize,
    organize_mode: bool,
    selected: bool,
) -> Element<'a, Message> {
    let p = palette(dark);
    let color = protocol_color(conn.protocol);
    let id: Uuid = conn.id;

    let badge = container(text(conn.protocol.short_badge()).size(10))
        .padding([2, 6])
        .style(badge_style(color));

    let star = if conn.favorite { "★" } else { "☆" };

    let info_col = column![
        text(&conn.name)
            .size(12)
            .color(p.text_primary)
            .width(Length::Fill)
            .wrapping(text::Wrapping::WordOrGlyph),
        text(conn.display_address())
            .size(10)
            .color(p.text_muted)
            .width(Length::Fill)
            .wrapping(text::Wrapping::WordOrGlyph),
    ]
    .spacing(1)
    .width(Length::Fill);

    let host_btn = button(
        row![badge, info_col]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .padding([6, 8])
    .style(ghost_button(dark, selected))
    .on_press(Message::HostClicked(id));

    let sftp_btn = button(text("SFTP").size(10).color(protocol_color(Protocol::Sftp)))
        .padding([3, 6])
        .style(ghost_button(dark, false))
        .on_press(Message::OpenSftpForHost(id));

    let fav_btn = button(text(star).size(12).color(if conn.favorite {
        p.warning
    } else {
        p.text_muted
    }))
    .padding([4, 5])
    .style(ghost_button(dark, false))
    .on_press(Message::ToggleFavorite(id));

    let edit_btn = button(text("✎").size(12))
        .padding([4, 6])
        .style(ghost_button(dark, false))
        .on_press(Message::OpenEditConnectionModal(id));

    let indent = (depth.min(4) as f32) * 8.0;
    let mut r = row![];
    if indent > 0.0 {
        r = r.push(Space::new().width(indent));
    }
    r = r.push(host_btn).push(sftp_btn).push(fav_btn);

    if organize_mode {
        let org_row = row![
            Space::new().width(indent + 8.0),
            button(text("Renomear").size(10))
                .padding([3, 7])
                .style(secondary_button(dark))
                .on_press(Message::StartQuickRenameHost(id)),
            button(text("Mover").size(10))
                .padding([3, 7])
                .style(secondary_button(dark))
                .on_press(Message::StartQuickMoveHost(id)),
            button(text("Editar").size(10))
                .padding([3, 7])
                .style(secondary_button(dark))
                .on_press(Message::OpenEditConnectionModal(id)),
            button(text("Excluir").size(10).color(p.danger))
                .padding([3, 7])
                .style(secondary_button(dark))
                .on_press(Message::AskDeleteConnection(id)),
        ]
        .spacing(4)
        .width(Length::Fill)
        .align_y(Alignment::Center);

        column![r.spacing(2).width(Length::Fill).align_y(Alignment::Center), org_row]
            .spacing(3)
            .width(Length::Fill)
            .into()
    } else {
        r.push(edit_btn)
            .spacing(2)
            .width(Length::Fill)
            .align_y(Alignment::Center)
            .into()
    }
}
