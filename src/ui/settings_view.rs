use crate::app::{App, Message, StorageScope};
use crate::icon::app_logo;
use crate::model::{AccentPalette, CloseBehavior, ThemePreset};
use crate::protocols::{rdp::detect_rdp_binary, vnc::detect_vnc_binary};
use crate::theme::{
    accent_swatch_button, accent_swatch_color, badge_style, card_style, danger_button, input_style,
    palette, preset_palette, primary_button, secondary_button, swatch_dot_style,
    theme_preset_card_button,
};
use iced::widget::{
    button, checkbox, column, container, pick_list, row, scrollable, slider, text, text_input,
    Space,
};
use iced::{Alignment, Element, Length};

pub fn view_google_oauth_help(dark: bool) -> Element<'static, Message> {
    let p = palette(dark);

    let step = |num: &'static str, title: &'static str, desc: &'static str| {
        column![
            row![
                text(num).size(12).color(p.accent),
                text(title).size(12).color(p.text_primary),
            ]
            .spacing(6),
            text(desc).size(11).color(p.text_muted),
        ]
        .spacing(2)
    };

    container(
        column![
            text("Como criar seu próprio Client ID e Client Secret do Google OAuth")
                .size(13)
                .color(p.text_primary),
            step(
                "1.",
                "Criar projeto",
                "Acesse o Google Cloud Console e crie (ou selecione) um projeto (ex.: Remote Access Manager)."
            ),
            step(
                "2.",
                "Ativar Google Drive API",
                "Em 'APIs e serviços → Biblioteca', pesquise por 'Google Drive API' e clique em 'Ativar'."
            ),
            step(
                "3.",
                "Configurar Tela de Permissão (Google Auth Platform / OAuth Consent Screen)",
                "Escolha tipo 'Externo' (ou Interno no Workspace). Em 'Acesso aos dados / Escopos', adicione 'https://www.googleapis.com/auth/drive.appdata' (além de openid, email e profile). Em 'Usuários de teste', adicione seu e-mail @gmail.com enquanto o app estiver em modo de teste."
            ),
            step(
                "4.",
                "Criar Credenciais OAuth",
                "Em 'APIs e serviços → Credenciais → + Criar credenciais → ID do cliente OAuth', selecione 'App para computador (Desktop app)' e clique em 'Criar'. Não é necessário cadastrar URI de redirecionamento (o app usa loopback local 127.0.0.1)."
            ),
            step(
                "5.",
                "Copiar e usar",
                "Copie o ID do cliente (...apps.googleusercontent.com) e a Chave secreta do cliente (GOCSPX-...), cole nos campos acima, salve e clique em 'Entrar com Google (Gmail)'."
            ),
            text("Dica: caso receba erro 401 (invalid_client), gere um novo Client Secret no Google Cloud Console e atualize o campo acima.")
                .size(11)
                .color(p.warning),
            row![
                button(text("Abrir Google Cloud Console ↗").size(11))
                    .padding([6, 12])
                    .style(primary_button(dark))
                    .on_press(Message::OpenGoogleCloudConsole),
                button(text("Fechar Ajuda").size(11))
                    .padding([6, 12])
                    .style(secondary_button(dark))
                    .on_press(Message::ToggleOAuthHelp),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(8),
    )
    .padding(12)
    .width(Length::Fill)
    .style(card_style(dark))
    .into()
}

pub fn view_settings(app: &App) -> Element<'_, Message> {
    let dark = app.config.dark_mode;
    let p = palette(dark);

    let google_account_card = {
        let account_info = if let Some(tokens) = &app.config.google_tokens {
            format!(
                "Conectado como: {} ({})",
                tokens.display_name.as_deref().unwrap_or("Usuário Google"),
                tokens.email
            )
        } else {
            "Nenhuma conta Gmail conectada no momento.".to_string()
        };

        let mut auth_btns = row![].spacing(8);
        if app.config.google_tokens.is_some() {
            auth_btns = auth_btns
                .push(
                    button(text(if app.sync_busy { "Sincronizando..." } else { "Sincronizar Agora" }).size(12))
                        .padding([8, 14])
                        .style(primary_button(dark))
                        .on_press(Message::SyncNow),
                )
                .push(
                    button(text("Enviar para Drive (Push)").size(12))
                        .padding([8, 14])
                        .style(secondary_button(dark))
                        .on_press(Message::ForcePushDrive),
                )
                .push(
                    button(text("Baixar do Drive (Pull)").size(12))
                        .padding([8, 14])
                        .style(secondary_button(dark))
                        .on_press(Message::ForcePullDrive),
                )
                .push(
                    button(text("Sair do Gmail").size(12))
                        .padding([8, 14])
                        .style(danger_button(dark))
                        .on_press(Message::GoogleSignOut),
                );
        } else {
            auth_btns = auth_btns.push(
                button(text(if app.auth_busy { "Aguardando navegador..." } else { "Entrar com Google (Gmail)" }).size(13))
                    .padding([9, 16])
                    .style(primary_button(dark))
                    .on_press(Message::GoogleSignIn),
            );
        }

        let mut card_col = column![
            row![
                text("Google Drive & Conta Gmail")
                    .size(16)
                    .color(p.text_primary),
                Space::new().width(Length::Fill),
                button(
                    text(if app.show_oauth_help {
                        "Ocultar Ajuda OAuth"
                    } else {
                        "? Como criar Client ID e Secret"
                    })
                    .size(11),
                )
                .padding([6, 10])
                .style(secondary_button(dark))
                .on_press(Message::ToggleOAuthHelp),
            ]
            .align_y(Alignment::Center),
            text(account_info).size(13).color(p.text_muted),
            text("As conexões salvas em 'Google Drive' são criptografadas localmente (Argon2id + AES-256-GCM) e sincronizadas na pasta privada do app (appDataFolder). O que é salvo em 'Local' permanece separado neste computador.")
                .size(12)
                .color(p.text_muted),
        ]
        .spacing(10);

        if app.show_oauth_help {
            card_col = card_col.push(view_google_oauth_help(dark));
        }

        card_col = card_col
            .push({
                let has_embedded = crate::config::AppConfig::has_embedded_google_oauth();
                let id_label = if has_embedded {
                    "Google OAuth Client ID (opcional — já embutido)"
                } else {
                    "Google OAuth Client ID"
                };
                let id_placeholder = if has_embedded {
                    "Usando Client ID embutido no app"
                } else {
                    "xxxx.apps.googleusercontent.com"
                };
                let secret_label = if has_embedded {
                    "Google OAuth Client Secret (opcional — já embutido)"
                } else {
                    "Google OAuth Client Secret (opcional p/ Desktop)"
                };
                let secret_placeholder = if has_embedded {
                    "Usando Client Secret embutida no app"
                } else {
                    "GOCSPX-..."
                };

                row![
                    column![
                        text(id_label).size(12).color(p.text_muted),
                        text_input(id_placeholder, &app.config.google_client_id)
                            .on_input(Message::SettingsClientIdChanged)
                            .padding(8)
                            .style(input_style(dark)),
                    ]
                    .spacing(4)
                    .width(Length::FillPortion(2)),
                    column![
                        text(secret_label).size(12).color(p.text_muted),
                        text_input(secret_placeholder, &app.config.google_client_secret)
                            .on_input(Message::SettingsClientSecretChanged)
                            .secure(true)
                            .padding(8)
                            .style(input_style(dark)),
                    ]
                    .spacing(4)
                    .width(Length::FillPortion(1)),
                ]
                .spacing(10)
            })
            .push(
                row![
                    checkbox(app.config.auto_sync)
                        .label("Sincronizar automaticamente após salvar alterações")
                        .on_toggle(Message::SettingsAutoSyncChanged),
                    Space::new().width(Length::Fill),
                    button(text("Salvar Credenciais OAuth").size(12))
                        .padding([7, 12])
                        .style(secondary_button(dark))
                        .on_press(Message::SaveAppConfig),
                ]
                .align_y(Alignment::Center),
            )
            .push(auth_btns);

        container(card_col)
            .padding(16)
            .width(Length::Fill)
            .style(card_style(dark))
    };

    let security_card = container(
        column![
            text("Segurança — Alterar Senha Mestra").size(16).color(p.text_primary),
            row![
                text_input("Senha mestra atual", &app.change_pw_current)
                    .on_input(Message::ChangePwCurrentChanged)
                    .secure(true)
                    .padding(8)
                    .style(input_style(dark))
                    .width(Length::Fill),
                text_input("Nova senha mestra (mín. 8 caracteres)", &app.change_pw_new)
                    .on_input(Message::ChangePwNewChanged)
                    .secure(true)
                    .padding(8)
                    .style(input_style(dark))
                    .width(Length::Fill),
                text_input("Confirmar nova senha", &app.change_pw_confirm)
                    .on_input(Message::ChangePwConfirmChanged)
                    .secure(true)
                    .padding(8)
                    .style(input_style(dark))
                    .width(Length::Fill),
                button(text("Alterar Senha").size(12))
                    .padding([8, 14])
                    .style(primary_button(dark))
                    .on_press(Message::SubmitChangeMasterPassword),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(card_style(dark));

    let detected_rdp = detect_rdp_binary(&app.config.custom_rdp_binary)
        .map(|(n, path)| format!("Detectado: {n} ({})", path.display()))
        .unwrap_or_else(|| "Nenhum cliente RDP detectado automaticamente.".to_string());
    let detected_vnc = detect_vnc_binary(&app.config.custom_vnc_binary)
        .map(|(n, path)| format!("Detectado: {n} ({})", path.display()))
        .unwrap_or_else(|| "Nenhum cliente VNC detectado automaticamente.".to_string());

    let active_preset = app.config.resolved_theme_preset();
    let active_accent = app.config.accent_palette;
    let active_opacity = app.config.clamped_background_opacity();
    let base_preset_palette = preset_palette(active_preset);

    let mut theme_rows = column![].spacing(8);
    for chunk in ThemePreset::ALL.chunks(5) {
        let mut r = row![].spacing(8);
        for &preset in chunk {
            let pp = preset_palette(preset);
            let selected = preset == active_preset;
            let btn_content = column![
                row![
                    container(Space::new().width(14).height(10)).style(swatch_dot_style(pp.bg_main)),
                    container(Space::new().width(14).height(10))
                        .style(swatch_dot_style(pp.bg_surface)),
                    container(Space::new().width(14).height(10)).style(swatch_dot_style(pp.accent)),
                ]
                .spacing(4),
                text(preset.label()).size(11).color(pp.text_primary),
            ]
            .spacing(5);

            r = r.push(
                button(btn_content)
                    .padding([8, 10])
                    .width(Length::Fill)
                    .style(theme_preset_card_button(preset, selected))
                    .on_press(Message::SettingsThemePresetChanged(preset)),
            );
        }
        theme_rows = theme_rows.push(r);
    }

    let mut accent_row = iced::widget::Row::new().spacing(6);
    for accent in AccentPalette::ALL {
        let (swatch_color, _) = accent_swatch_color(accent, &base_preset_palette);
        let selected = accent == active_accent;
        accent_row = accent_row.push(
            button(
                row![
                    container(Space::new().width(12).height(12))
                        .style(swatch_dot_style(swatch_color)),
                    text(accent.label()).size(11).color(p.text_primary),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 10])
            .style(accent_swatch_button(swatch_color, selected, p.border))
            .on_press(Message::SettingsAccentPaletteChanged(accent)),
        );
    }
    let accent_row = accent_row.wrap();

    let bg_file_label = if app.config.background_image_path.trim().is_empty() {
        "Nenhuma imagem selecionada — usando cor sólida do tema.".to_string()
    } else {
        std::path::Path::new(&app.config.background_image_path)
            .file_name()
            .and_then(|n| n.to_str())
            .map(|name| format!("Imagem ativa: {name} ({})", app.config.background_image_path))
            .unwrap_or_else(|| app.config.background_image_path.clone())
    };

    let mut bg_buttons = row![
        button(text("Escolher Imagem de Fundo...").size(12))
            .padding([8, 14])
            .style(primary_button(dark))
            .on_press(Message::SettingsPickBackgroundImage),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if !app.config.background_image_path.trim().is_empty() {
        bg_buttons = bg_buttons.push(
            button(text("Remover Fundo").size(12))
                .padding([8, 14])
                .style(danger_button(dark))
                .on_press(Message::SettingsClearBackgroundImage),
        );
    }

    let appearance_card = container(
        column![
            row![
                text("Temas, Paleta de Cores & Plano de Fundo")
                    .size(16)
                    .color(p.text_primary),
                Space::new().width(Length::Fill),
                container(text("☁ Tema sincronizado no Drive").size(11))
                    .padding([3, 8])
                    .style(badge_style(p.accent)),
            ]
            .align_y(Alignment::Center),
            text("Escolha um tema base (escuro ou claro) e personalize a cor de destaque. As preferências de cores sincronizam no Google Drive; a imagem de fundo é configurada localmente por dispositivo.")
                .size(12)
                .color(p.text_muted),
            text("Tema Base").size(13).color(p.text_primary),
            theme_rows,
            text("Paleta de Cor de Destaque").size(13).color(p.text_primary),
            accent_row,
            text("Imagem de Plano de Fundo (Local)").size(13).color(p.text_primary),
            text(bg_file_label).size(12).color(p.text_muted),
            row![
                bg_buttons,
                Space::new().width(Length::Fill),
                column![
                    text(format!("Escurecimento / Contraste do Fundo: {active_opacity}%"))
                        .size(12)
                        .color(p.text_primary),
                    slider(20..=95, active_opacity, Message::SettingsBackgroundOpacityChanged)
                        .width(260),
                    text("Valores menores mostram mais a imagem; maiores facilitam a leitura.")
                        .size(11)
                        .color(p.text_muted),
                ]
                .spacing(4),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(card_style(dark));

    let clients_card = container(
        column![
            text("Clientes Nativos (RDP e VNC)").size(16).color(p.text_primary),
            row![
                column![
                    text("Caminho customizado do cliente RDP (deixe vazio p/ automático)").size(12).color(p.text_muted),
                    text_input("Ex: /usr/bin/sdl-freerdp, /usr/bin/xfreerdp ou mstsc.exe", &app.config.custom_rdp_binary)
                        .on_input(Message::SettingsRdpBinChanged)
                        .padding(8)
                        .style(input_style(dark)),
                    text(detected_rdp).size(11).color(p.text_muted),
                ]
                .spacing(4)
                .width(Length::Fill),
                column![
                    text("Caminho customizado do cliente VNC (deixe vazio p/ automático)").size(12).color(p.text_muted),
                    text_input("Ex: /usr/bin/vncviewer", &app.config.custom_vnc_binary)
                        .on_input(Message::SettingsVncBinChanged)
                        .padding(8)
                        .style(input_style(dark)),
                    text(detected_vnc).size(11).color(p.text_muted),
                ]
                .spacing(4)
                .width(Length::Fill),
            ]
            .spacing(12),
            row![
                Space::new().width(Length::Fill),
                button(text("Salvar Preferências").size(12))
                    .padding([8, 14])
                    .style(primary_button(dark))
                    .on_press(Message::SaveAppConfig),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(card_style(dark));

    let import_scopes: Vec<StorageScope> = if app.drive_vault.is_some() {
        StorageScope::ALL.to_vec()
    } else {
        vec![StorageScope::Local]
    };

    let import_card = container(
        column![
            text("Importar conexões (.rdm / .rdg / .rdp / .csv / .json)")
                .size(16)
                .color(p.text_primary),
            text("Importe pastas/grupos, hosts, usuários e configurações de arquivos .rdm (Devolutions RDM sem Master Key), .rdg (Microsoft RDCMan) ou .rdp (Área de Trabalho Remota do Windows — inclusive múltiplos arquivos de uma vez). Para trazer também as senhas protegidas do RDM, exporte em CSV ou JSON marcando 'Include credentials'.")
                .size(12)
                .color(p.text_muted),
            row![
                text("Destino da importação:").size(12).color(p.text_muted),
                pick_list(
                    import_scopes,
                    Some(app.import_scope),
                    Message::ImportScopeChanged
                )
                .padding(7),
                Space::new().width(Length::Fill),
                button(text("Importar arquivo(s) (.rdm / .rdg / .rdp)...").size(12))
                    .padding([8, 14])
                    .style(primary_button(dark))
                    .on_press(Message::PickRdmImportFile),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(card_style(dark));

    let tray_status_label = if crate::tray::is_tray_active() {
        "Ativa na bandeja"
    } else if app.config.systray_enabled {
        "Indisponível neste ambiente"
    } else {
        "Desativada"
    };
    let tray_status_color = if crate::tray::is_tray_active() {
        p.accent
    } else {
        p.text_muted
    };
    let dont_ask_close = app.config.close_behavior != CloseBehavior::AskEveryTime;

    let systray_card = container(
        column![
            row![
                app_logo(24.0),
                text("Bandeja do Sistema (Systray) & Comportamento ao Fechar")
                    .size(16)
                    .color(p.text_primary),
                Space::new().width(Length::Fill),
                container(text("☁ Sincronizado no Drive").size(11))
                    .padding([3, 8])
                    .style(badge_style(p.accent)),
                container(text(tray_status_label).size(11))
                    .padding([3, 8])
                    .style(badge_style(tray_status_color)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text("Quando o cofre do Google Drive está conectado, essas preferências são salvas de forma criptografada no cofre e sincronizadas entre seus dispositivos.")
                .size(12)
                .color(p.text_muted),
            checkbox(app.config.systray_enabled)
                .label("Ativar ícone na bandeja do sistema (Systray)")
                .on_toggle(Message::SettingsSystrayEnabledChanged),
            row![
                text("Ao clicar no botão fechar (×) da janela:").size(12).color(p.text_muted),
                pick_list(
                    &CloseBehavior::ALL[..],
                    Some(app.config.close_behavior),
                    Message::SettingsCloseBehaviorChanged
                )
                .padding(7)
                .width(300),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            row![
                checkbox(dont_ask_close)
                    .label("Não perguntar novamente ao fechar a janela")
                    .on_toggle(Message::SettingsDontAskCloseChanged),
                Space::new().width(Length::Fill),
                button(text("Minimizar para a Bandeja Agora").size(12))
                    .padding([8, 14])
                    .style(secondary_button(dark))
                    .on_press(Message::MinimizeToTrayNow),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(card_style(dark));

    let mut updates_col = column![
        row![
            text("Atualizações Automáticas — GitHub Releases")
                .size(16)
                .color(p.text_primary),
            Space::new().width(Length::Fill),
            container(text(format!("v{}", env!("CARGO_PKG_VERSION"))).size(11))
                .padding([3, 8])
                .style(badge_style(p.accent)),
        ]
        .align_y(Alignment::Center),
        text(format!(
            "Repositório oficial: https://github.com/{}/releases",
            crate::updater::DEFAULT_GITHUB_REPO
        ))
        .size(12)
        .color(p.text_muted),
        checkbox(app.config.auto_check_updates)
            .label("Verificar atualizações automaticamente ao iniciar")
            .on_toggle(Message::SettingsAutoCheckUpdatesChanged),
        text(&app.update_last_note).size(12).color(p.text_muted),
    ]
    .spacing(10);

    if let Some(upd) = &app.available_update {
        let asset_summary = match &upd.asset {
            Some(asset) => format!(
                "Pacote detectado: {} — {} ({})",
                asset.kind.label(),
                asset.name,
                crate::updater::format_bytes(asset.size)
            ),
            None => "Nenhum pacote compatível anexado a esta release. Use o download manual."
                .to_string(),
        };

        let mut upd_header = row![
            text(format!("Nova versão disponível: v{}", upd.version))
                .size(13)
                .color(p.text_primary),
            Space::new().width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if upd.expected_sha256.is_some() {
            upd_header = upd_header.push(
                container(text("SHA-256 verificado").size(10))
                    .padding([2, 6])
                    .style(badge_style(p.success)),
            );
        }

        let mut inner_col = column![upd_header, text(asset_summary).size(12).color(p.text_muted)]
            .spacing(6);

        if !upd.notes.trim().is_empty() {
            let preview: String = upd.notes.chars().take(420).collect();
            let display_notes = if upd.notes.chars().count() > 420 {
                format!("{preview}...")
            } else {
                preview
            };
            inner_col = inner_col.push(text(display_notes).size(11).color(p.text_muted));
        }

        let mut action_row = row![].spacing(8).align_y(Alignment::Center);
        let install_label = if app.update_applying {
            "Baixando e instalando...".to_string()
        } else if upd.asset.is_some() {
            format!("Baixar e Instalar v{}", upd.version)
        } else {
            "Baixar Manualmente ↗".to_string()
        };
        let mut install_btn = button(text(install_label).size(12))
            .padding([7, 14])
            .style(primary_button(dark));
        if !app.update_applying {
            install_btn = install_btn.on_press(Message::StartUpdateInstall);
        }
        action_row = action_row.push(install_btn).push(
            button(text("Ignorar esta versão").size(12))
                .padding([7, 12])
                .style(secondary_button(dark))
                .on_press(Message::IgnoreAvailableUpdateVersion),
        );
        inner_col = inner_col.push(action_row);

        updates_col = updates_col.push(
            container(inner_col)
                .padding(12)
                .width(Length::Fill)
                .style(card_style(dark)),
        );
    }

    let mut check_btn = button(
        text(if app.update_checking {
            "Verificando..."
        } else {
            "Verificar Atualizações Agora"
        })
        .size(12),
    )
    .padding([8, 14])
    .style(primary_button(dark));
    if !app.update_checking && !app.update_applying {
        check_btn = check_btn.on_press(Message::CheckForUpdatesManual);
    }

    updates_col = updates_col.push(
        row![
            check_btn,
            button(text("Abrir Releases no GitHub ↗").size(12))
                .padding([8, 14])
                .style(secondary_button(dark))
                .on_press(Message::OpenUpdateReleasePage),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    let updates_card = container(updates_col)
        .padding(16)
        .width(Length::Fill)
        .style(card_style(dark));

    let body = column![
        google_account_card,
        updates_card,
        appearance_card,
        systray_card,
        import_card,
        security_card,
        clients_card
    ]
    .spacing(16)
    .padding(20);

    scrollable(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
