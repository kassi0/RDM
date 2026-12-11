use crate::app::{App, ConnectionFormState, Message, StorageScope};
use crate::model::{AuthMethod, Protocol};
use crate::theme::{
    card_style, danger_button, input_style, palette, primary_button, secondary_button,
};
use iced::widget::{
    button, checkbox, column, container, pick_list, row, scrollable, text, text_input, Space,
};
use iced::{Alignment, Element, Length};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderOption {
    pub id: Option<Uuid>,
    pub name: String,
}

impl std::fmt::Display for FolderOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

pub fn view_connection_form<'a>(
    app: &'a App,
    form: &'a ConnectionFormState,
) -> Element<'a, Message> {
    let dark = app.config.dark_mode;
    let p = palette(dark);

    let title = if form.is_new {
        "Nova Conexão"
    } else {
        "Editar Conexão"
    };

    let folder_options: Vec<FolderOption> = app
        .vault_ref(form.scope)
        .map(|v| v.folder_options(None))
        .unwrap_or_else(|| vec![(None, "(Raiz / Sem pasta)".to_string())])
        .into_iter()
        .map(|(id, name)| FolderOption { id, name })
        .collect();
    let selected_folder = folder_options
        .iter()
        .find(|opt| opt.id == form.folder_id)
        .cloned()
        .or_else(|| folder_options.first().cloned());

    let scope_options: Vec<StorageScope> = if app.drive_vault.is_some() {
        StorageScope::ALL.to_vec()
    } else {
        vec![StorageScope::Local]
    };

    let header = row![
        text(title).size(18).color(p.text_primary),
        Space::new().width(Length::Fill),
        button(text("Fechar").size(12))
            .padding([6, 12])
            .style(secondary_button(dark))
            .on_press(Message::CancelConnectionForm),
    ]
    .align_y(Alignment::Center);

    let mut basic_fields = column![];

    if app.drive_vault.is_some() {
        basic_fields = basic_fields.push(
            column![
                text("Onde salvar (Armazenamento)")
                    .size(12)
                    .color(p.text_muted),
                pick_list(scope_options, Some(form.scope), Message::FormScopeChanged)
                    .width(Length::Fill)
                    .padding(8),
            ]
            .spacing(4),
        );
    }

    basic_fields = basic_fields
        .push(
            row![
                labeled_input(
                    "Nome",
                    text_input("Ex: Servidor Produção", &form.name)
                        .on_input(Message::FormNameChanged)
                        .padding(8)
                        .style(input_style(dark)),
                    dark
                )
                .width(Length::FillPortion(2)),
                column![
                    text("Protocolo").size(12).color(p.text_muted),
                    pick_list(
                        &Protocol::ALL[..],
                        Some(form.protocol),
                        Message::FormProtocolChanged
                    )
                    .width(Length::Fill)
                    .padding(8),
                ]
                .spacing(4)
                .width(Length::FillPortion(1)),
                column![
                    text("Pasta").size(12).color(p.text_muted),
                    pick_list(folder_options, selected_folder, |opt| {
                        Message::FormFolderChanged(opt.id)
                    })
                    .width(Length::Fill)
                    .padding(8),
                ]
                .spacing(4)
                .width(Length::FillPortion(1)),
            ]
            .spacing(10),
        )
        .push(
            row![
                labeled_input(
                    "Host / IP",
                    text_input("192.168.1.10 ou server.dominio.com", &form.host)
                        .on_input(Message::FormHostChanged)
                        .padding(8)
                        .style(input_style(dark)),
                    dark
                )
                .width(Length::FillPortion(3)),
                labeled_input(
                    "Porta",
                    text_input("22", &form.port)
                        .on_input(Message::FormPortChanged)
                        .padding(8)
                        .style(input_style(dark)),
                    dark
                )
                .width(Length::FillPortion(1)),
                labeled_input(
                    "Usuário",
                    text_input("root / administrator", &form.username)
                        .on_input(Message::FormUsernameChanged)
                        .padding(8)
                        .style(input_style(dark)),
                    dark
                )
                .width(Length::FillPortion(2)),
            ]
            .spacing(10),
        )
        .spacing(10);

    let auth_section = {
        let mut col = column![text("Autenticação").size(14).color(p.text_primary)].spacing(8);

        if matches!(form.protocol, Protocol::Ssh | Protocol::Sftp) {
            col = col.push(
                pick_list(
                    &AuthMethod::ALL[..],
                    Some(form.auth_method),
                    Message::FormAuthMethodChanged,
                )
                .width(Length::Fill)
                .padding(8),
            );
        }

        if matches!(form.protocol, Protocol::Rdp | Protocol::Vnc)
            || form.auth_method == AuthMethod::Password
        {
            col = col.push(
                row![
                    text_input("Senha", &form.password)
                        .on_input(Message::FormPasswordChanged)
                        .secure(!form.show_password)
                        .padding(8)
                        .style(input_style(dark))
                        .width(Length::Fill),
                    button(text(if form.show_password { "Ocultar" } else { "Mostrar" }).size(12))
                        .padding([8, 12])
                        .style(secondary_button(dark))
                        .on_press(Message::FormToggleShowPassword),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }

        if matches!(form.protocol, Protocol::Ssh | Protocol::Sftp)
            && form.auth_method == AuthMethod::PrivateKeyFile
        {
            col = col.push(
                row![
                    text_input("Caminho da chave privada (~/.ssh/id_ed25519)", &form.private_key_path)
                        .on_input(Message::FormKeyPathChanged)
                        .padding(8)
                        .style(input_style(dark))
                        .width(Length::Fill),
                    button(text("Selecionar...").size(12))
                        .padding([8, 12])
                        .style(secondary_button(dark))
                        .on_press(Message::FormPickKeyFile),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
            col = col.push(
                text_input("Passphrase da chave (opcional)", &form.key_passphrase)
                    .on_input(Message::FormKeyPassphraseChanged)
                    .secure(true)
                    .padding(8)
                    .style(input_style(dark)),
            );
        }

        if matches!(form.protocol, Protocol::Ssh | Protocol::Sftp)
            && form.auth_method == AuthMethod::PrivateKeyInline
        {
            col = col.push(
                text_input("Cole a chave privada PEM/OpenSSH (-----BEGIN ...)", &form.private_key_pem)
                    .on_input(Message::FormKeyPemChanged)
                    .padding(8)
                    .style(input_style(dark)),
            );
            col = col.push(
                text_input("Passphrase da chave (opcional)", &form.key_passphrase)
                    .on_input(Message::FormKeyPassphraseChanged)
                    .secure(true)
                    .padding(8)
                    .style(input_style(dark)),
            );
        }

        col
    };

    let proto_options: Element<'_, Message> = match form.protocol {
        Protocol::Rdp => column![
            text("Opções RDP").size(14).color(p.text_primary),
            row![
                labeled_input(
                    "Domínio (opcional)",
                    text_input("CORP", &form.rdp_domain)
                        .on_input(Message::FormRdpDomainChanged)
                        .padding(8)
                        .style(input_style(dark)),
                    dark
                )
                .width(Length::FillPortion(2)),
                labeled_input(
                    "Largura",
                    text_input("1920", &form.rdp_width)
                        .on_input(Message::FormRdpWidthChanged)
                        .padding(8)
                        .style(input_style(dark)),
                    dark
                )
                .width(Length::FillPortion(1)),
                labeled_input(
                    "Altura",
                    text_input("1080", &form.rdp_height)
                        .on_input(Message::FormRdpHeightChanged)
                        .padding(8)
                        .style(input_style(dark)),
                    dark
                )
                .width(Length::FillPortion(1)),
            ]
            .spacing(10),
            row![
                checkbox(form.rdp_fullscreen)
                    .label("Tela cheia")
                    .on_toggle(Message::FormRdpFullscreenChanged),
                checkbox(form.rdp_ignore_cert)
                    .label("Ignorar erro de certificado")
                    .on_toggle(Message::FormRdpIgnoreCertChanged),
                checkbox(form.rdp_clipboard)
                    .label("Área de transferência bidirecional")
                    .on_toggle(Message::FormRdpClipboardChanged),
                checkbox(form.rdp_dynamic_resolution)
                    .label("Resolução dinâmica")
                    .on_toggle(Message::FormRdpDynamicResChanged),
            ]
            .spacing(14),
            labeled_input(
                "Argumentos extras (FreeRDP)",
                text_input("Ex: /drive:share,/tmp", &form.rdp_extra_args)
                    .on_input(Message::FormRdpExtraChanged)
                    .padding(8)
                    .style(input_style(dark)),
                dark
            ),
        ]
        .spacing(8)
        .into(),

        Protocol::Ssh => column![
            text("Opções SSH").size(14).color(p.text_primary),
            checkbox(form.ssh_clipboard)
                .label("Área de transferência bidirecional (OSC 52 / copiar e colar)")
                .on_toggle(Message::FormSshClipboardChanged),
            labeled_input(
                "Comando inicial ao abrir o shell (opcional)",
                text_input("Ex: tmux attach || tmux new", &form.ssh_initial_command)
                    .on_input(Message::FormSshInitCmdChanged)
                    .padding(8)
                    .style(input_style(dark)),
                dark
            ),
        ]
        .spacing(8)
        .into(),

        Protocol::Sftp => column![
            text("Opções SFTP").size(14).color(p.text_primary),
            labeled_input(
                "Diretório remoto inicial",
                text_input(".", &form.sftp_initial_path)
                    .on_input(Message::FormSftpInitialPathChanged)
                    .padding(8)
                    .style(input_style(dark)),
                dark
            ),
        ]
        .spacing(8)
        .into(),

        Protocol::Vnc => column![
            text("Opções VNC").size(14).color(p.text_primary),
            row![
                checkbox(form.vnc_view_only)
                    .label("Somente visualização (View Only)")
                    .on_toggle(Message::FormVncViewOnlyChanged),
                checkbox(form.vnc_shared)
                    .label("Sessão compartilhada (Shared)")
                    .on_toggle(Message::FormVncSharedChanged),
                checkbox(form.vnc_clipboard)
                    .label("Área de transferência bidirecional")
                    .on_toggle(Message::FormVncClipboardChanged),
            ]
            .spacing(16),
            labeled_input(
                "Argumentos extras VNC",
                text_input("", &form.vnc_extra_args)
                    .on_input(Message::FormVncExtraChanged)
                    .padding(8)
                    .style(input_style(dark)),
                dark
            ),
        ]
        .spacing(8)
        .into(),
    };

    let notes = labeled_input(
        "Notas",
        text_input("Observações sobre este servidor...", &form.notes)
            .on_input(Message::FormNotesChanged)
            .padding(8)
            .style(input_style(dark)),
        dark,
    );

    let mut footer = row![].spacing(10).align_y(Alignment::Center);
    if !form.is_new {
        footer = footer.push(
            button(text("Excluir").size(13))
                .padding([8, 14])
                .style(danger_button(dark))
                .on_press(Message::DeleteConnection(form.id)),
        );
    }
    footer = footer
        .push(Space::new().width(Length::Fill))
        .push(
            button(text("Cancelar").size(13))
                .padding([8, 16])
                .style(secondary_button(dark))
                .on_press(Message::CancelConnectionForm),
        )
        .push(
            button(text("Salvar Conexão").size(13))
                .padding([8, 18])
                .style(primary_button(dark))
                .on_press(Message::SaveConnectionForm),
        );

    let body = column![
        header,
        basic_fields,
        auth_section,
        proto_options,
        notes,
        Space::new().height(4),
        footer,
    ]
    .spacing(14)
    .padding(20);

    container(scrollable(body))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(16)
        .style(card_style(dark))
        .into()
}

fn labeled_input<'a>(
    label: &'static str,
    input: text_input::TextInput<'a, Message>,
    dark: bool,
) -> iced::widget::Column<'a, Message> {
    let p = palette(dark);
    column![text(label).size(12).color(p.text_muted), input].spacing(4)
}
