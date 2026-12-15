use crate::app::{DetachedTab, Message, SftpSessionState};
use crate::protocols::sftp::format_bytes;
use crate::theme::{
    card_style, danger_button, ghost_button, input_style, palette, primary_button,
    secondary_button,
};
use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Element, Length};

pub fn view_sftp_tab<'a>(
    session: &'a SftpSessionState,
    is_detached: bool,
    dark: bool,
) -> Element<'a, Message> {
    let p = palette(dark);
    let sid = session.id;

    let detach_btn = if is_detached {
        button(text("↙ Voltar p/ Aba").size(12))
            .padding([5, 10])
            .style(secondary_button(dark))
            .on_press(Message::ReattachTab(DetachedTab::Sftp(sid)))
    } else {
        button(text("↗ Janela").size(12))
            .padding([5, 10])
            .style(secondary_button(dark))
            .on_press(Message::DetachTab(DetachedTab::Sftp(sid)))
    };

    let header = row![
        column![
            text(format!("SFTP — {}", session.title))
                .size(15)
                .color(p.text_primary),
            text(&session.address).size(11).color(p.text_muted),
        ]
        .spacing(2),
        Space::new().width(Length::Fill),
        text(&session.status_text).size(12).color(p.text_muted),
        detach_btn,
        button(text("Fechar").size(12))
            .padding([5, 10])
            .style(danger_button(dark))
            .on_press(Message::CloseSftpTab(sid)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let nav_bar = row![
        button(text("↑ Acima").size(12))
            .padding([7, 10])
            .style(secondary_button(dark))
            .on_press(Message::SftpNavigateUp(sid)),
        text_input("/caminho/remoto", &session.path_input)
            .on_input(move |val| Message::SftpPathInputChanged(sid, val))
            .on_submit(Message::SftpGoToPath(sid))
            .padding(7)
            .size(13)
            .style(input_style(dark))
            .width(Length::Fill),
        button(text("Ir").size(12))
            .padding([7, 12])
            .style(secondary_button(dark))
            .on_press(Message::SftpGoToPath(sid)),
        button(text("Atualizar").size(12))
            .padding([7, 12])
            .style(secondary_button(dark))
            .on_press(Message::SftpRefresh(sid)),
        button(text("Enviar Arquivo").size(12))
            .padding([7, 12])
            .style(primary_button(dark))
            .on_press(Message::SftpPickUpload(sid)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mkdir_bar = row![
        text_input("Nome da nova pasta remota...", &session.new_dir_name)
            .on_input(move |val| Message::SftpNewDirChanged(sid, val))
            .on_submit(Message::SftpCreateDir(sid))
            .padding(7)
            .size(12)
            .style(input_style(dark))
            .width(260),
        button(text("+ Criar Pasta").size(12))
            .padding([7, 12])
            .style(secondary_button(dark))
            .on_press(Message::SftpCreateDir(sid)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let table_header = container(
        row![
            text("Nome").size(12).color(p.text_muted).width(Length::FillPortion(5)),
            text("Tipo").size(12).color(p.text_muted).width(Length::FillPortion(1)),
            text("Tamanho").size(12).color(p.text_muted).width(Length::FillPortion(2)),
            text("Perm").size(12).color(p.text_muted).width(Length::FillPortion(1)),
            text("Ações").size(12).color(p.text_muted).width(Length::FillPortion(3)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([8, 12])
    .style(card_style(dark));

    let mut rows_col = column![].spacing(4);
    if session.busy {
        rows_col = rows_col.push(
            text("Carregando listagem SFTP...")
                .size(13)
                .color(p.text_muted),
        );
    } else if session.entries.is_empty() {
        rows_col = rows_col.push(text("Pasta vazia.").size(13).color(p.text_muted));
    } else {
        for entry in &session.entries {
            let full_path = entry.full_path.clone();
            let name_widget: Element<'_, Message> = if entry.is_dir {
                button(text(format!("📁 {}", entry.name)).size(13).color(p.accent))
                    .padding([4, 6])
                    .style(ghost_button(dark, false))
                    .on_press(Message::SftpOpenDir(sid, full_path.clone()))
                    .into()
            } else {
                text(format!("📄 {}", entry.name))
                    .size(13)
                    .color(p.text_primary)
                    .into()
            };

            let actions: Element<'_, Message> = if entry.is_dir {
                row![
                    button(text("Abrir").size(11))
                        .padding([4, 10])
                        .style(secondary_button(dark))
                        .on_press(Message::SftpOpenDir(sid, full_path.clone())),
                    button(text("Excluir").size(11))
                        .padding([4, 10])
                        .style(danger_button(dark))
                        .on_press(Message::SftpDeleteEntry(sid, full_path, true)),
                ]
                .spacing(6)
                .into()
            } else {
                row![
                    button(text("Baixar").size(11))
                        .padding([4, 10])
                        .style(primary_button(dark))
                        .on_press(Message::SftpPickDownload(
                            sid,
                            full_path.clone(),
                            entry.name.clone(),
                        )),
                    button(text("Excluir").size(11))
                        .padding([4, 10])
                        .style(danger_button(dark))
                        .on_press(Message::SftpDeleteEntry(sid, full_path, false)),
                ]
                .spacing(6)
                .into()
            };

            let item_row = container(
                row![
                    container(name_widget).width(Length::FillPortion(5)),
                    text(if entry.is_dir { "Pasta" } else { "Arquivo" })
                        .size(12)
                        .color(p.text_muted)
                        .width(Length::FillPortion(1)),
                    text(if entry.is_dir {
                        "-".to_string()
                    } else {
                        format_bytes(entry.size)
                    })
                    .size(12)
                    .color(p.text_muted)
                    .width(Length::FillPortion(2)),
                    text(&entry.permissions)
                        .size(12)
                        .color(p.text_muted)
                        .width(Length::FillPortion(1)),
                    container(actions).width(Length::FillPortion(3)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(card_style(dark));

            rows_col = rows_col.push(item_row);
        }
    }

    column![
        header,
        nav_bar,
        mkdir_bar,
        table_header,
        scrollable(rows_col).height(Length::Fill),
    ]
    .spacing(10)
    .padding(14)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
