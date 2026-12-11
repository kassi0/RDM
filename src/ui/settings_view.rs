use crate::app::{App, Message, StorageScope};
use crate::protocols::{rdp::detect_rdp_binary, vnc::detect_vnc_binary};
use crate::theme::{
    card_style, danger_button, input_style, palette, primary_button, secondary_button,
};
use iced::widget::{
    button, checkbox, column, container, pick_list, row, scrollable, text, text_input, Space,
};
use iced::{Alignment, Element, Length};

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

        container(
            column![
                text("Google Drive & Conta Gmail").size(16).color(p.text_primary),
                text(account_info).size(13).color(p.text_muted),
                text("As conexões salvas em 'Google Drive' são criptografadas localmente (Argon2id + AES-256-GCM) e sincronizadas na pasta privada do app (appDataFolder). O que é salvo em 'Local' permanece separado neste computador.")
                    .size(12)
                    .color(p.text_muted),
                row![
                    column![
                        text("Google OAuth Client ID").size(12).color(p.text_muted),
                        text_input("xxxx.apps.googleusercontent.com", &app.config.google_client_id)
                            .on_input(Message::SettingsClientIdChanged)
                            .padding(8)
                            .style(input_style(dark)),
                    ]
                    .spacing(4)
                    .width(Length::FillPortion(2)),
                    column![
                        text("Google OAuth Client Secret (opcional p/ Desktop)").size(12).color(p.text_muted),
                        text_input("GOCSPX-...", &app.config.google_client_secret)
                            .on_input(Message::SettingsClientSecretChanged)
                            .secure(true)
                            .padding(8)
                            .style(input_style(dark)),
                    ]
                    .spacing(4)
                    .width(Length::FillPortion(1)),
                ]
                .spacing(10),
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
                auth_btns,
            ]
            .spacing(10),
        )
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

    let clients_card = container(
        column![
            text("Clientes Nativos (RDP e VNC) & Aparência").size(16).color(p.text_primary),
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
                checkbox(app.config.dark_mode)
                    .label("Tema Escuro (Dark Mode)")
                    .on_toggle(Message::SettingsDarkModeChanged),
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
            text("Importar do Devolutions RDM (.rdm / .csv / .json)")
                .size(16)
                .color(p.text_primary),
            text("Importe pastas, hosts, usuários e configurações de arquivos .rdm (XML sem senha Master Key). Para trazer também as senhas, exporte do Devolutions RDM em CSV ou JSON marcando 'Include credentials'.")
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
                button(text("Importar arquivo RDM...").size(12))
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

    let body = column![google_account_card, import_card, security_card, clients_card]
        .spacing(16)
        .padding(20);

    scrollable(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
