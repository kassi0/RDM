use crate::app::{App, FolderFormState, Message};
use crate::theme::{
    card_style, danger_button, input_style, palette, primary_button, secondary_button,
};
use crate::ui::connection_form::FolderOption;
use iced::widget::{button, column, container, pick_list, row, scrollable, text, text_input, Space};
use iced::{Alignment, Element, Length};

pub fn view_folder_form<'a>(app: &'a App, form: &'a FolderFormState) -> Element<'a, Message> {
    let dark = app.config.dark_mode;
    let p = palette(dark);

    let folder_options: Vec<FolderOption> = app
        .vault_ref(form.scope)
        .map(|v| v.folder_options(Some(form.id)))
        .unwrap_or_else(|| vec![(None, "(Raiz / Sem pasta)".to_string())])
        .into_iter()
        .map(|(id, name)| FolderOption { id, name })
        .collect();

    let selected_parent = folder_options
        .iter()
        .find(|opt| opt.id == form.parent_id)
        .cloned()
        .or_else(|| folder_options.first().cloned());

    let (direct_conns, direct_subfolders) = app
        .vault_ref(form.scope)
        .map(|v| {
            let conns = v
                .connections
                .iter()
                .filter(|c| c.folder_id == Some(form.id))
                .count();
            let subs = v
                .folders
                .iter()
                .filter(|f| f.parent_id == Some(form.id))
                .count();
            (conns, subs)
        })
        .unwrap_or((0, 0));

    let header = row![
        text(format!("Editar Pasta ({})", form.scope.short_badge()))
            .size(18)
            .color(p.text_primary),
        Space::new().width(Length::Fill),
        button(text("Fechar").size(12))
            .padding([6, 12])
            .style(secondary_button(dark))
            .on_press(Message::CancelFolderForm),
    ]
    .align_y(Alignment::Center);

    let rename_section = column![
        text("Nome da Pasta").size(12).color(p.text_muted),
        text_input("Nome da pasta", &form.name)
            .on_input(Message::FolderFormNameChanged)
            .on_submit(Message::SaveFolderForm)
            .padding(8)
            .style(input_style(dark)),
    ]
    .spacing(6);

    let move_section = column![
        text("Pasta Pai (Mover pasta na árvore)")
            .size(12)
            .color(p.text_muted),
        pick_list(folder_options, selected_parent, |opt| {
            Message::FolderFormParentChanged(opt.id)
        })
        .width(Length::Fill)
        .padding(8),
    ]
    .spacing(6);

    let subfolder_section = container(
        column![
            text("Criar Subpasta dentro desta pasta")
                .size(13)
                .color(p.text_primary),
            row![
                text_input("Nome da nova subpasta", &form.new_subfolder_name)
                    .on_input(Message::FolderFormSubfolderNameChanged)
                    .on_submit(Message::FolderFormCreateSubfolder)
                    .padding(8)
                    .style(input_style(dark))
                    .width(Length::Fill),
                button(text("+ Criar Subpasta").size(12))
                    .padding([8, 14])
                    .style(secondary_button(dark))
                    .on_press(Message::FolderFormCreateSubfolder),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(8),
    )
    .padding(14)
    .width(Length::Fill)
    .style(card_style(dark));

    let delete_controls: Element<'_, Message> = if form.confirm_delete_all {
        row![
            text("Confirmar exclusão definitiva de toda a pasta, subpastas e hosts?")
                .size(12)
                .color(p.danger),
            Space::new().width(Length::Fill),
            button(text("Sim, apagar tudo").size(12))
                .padding([7, 14])
                .style(danger_button(dark))
                .on_press(Message::DeleteFolderWithContents(form.id)),
            button(text("Cancelar").size(12))
                .padding([7, 12])
                .style(secondary_button(dark))
                .on_press(Message::FolderFormCancelDeleteAll),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    } else {
        row![
            button(text("Excluir só esta pasta (manter hosts)").size(12))
                .padding([8, 12])
                .style(secondary_button(dark))
                .on_press(Message::DeleteFolderKeepChildren(form.id)),
            button(text("Excluir pasta e todo o conteúdo").size(12))
                .padding([8, 12])
                .style(danger_button(dark))
                .on_press(Message::FolderFormAskDeleteAll),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
    };

    let danger_zone = container(
        column![
            text("Exclusão da Pasta").size(13).color(p.danger),
            text(format!(
                "Conteúdo direto: {direct_subfolders} subpasta(s) e {direct_conns} host(s)."
            ))
            .size(12)
            .color(p.text_muted),
            delete_controls,
        ]
        .spacing(8),
    )
    .padding(14)
    .width(Length::Fill)
    .style(card_style(dark));

    let footer = row![
        Space::new().width(Length::Fill),
        button(text("Cancelar").size(13))
            .padding([8, 16])
            .style(secondary_button(dark))
            .on_press(Message::CancelFolderForm),
        button(text("Salvar Alterações").size(13))
            .padding([8, 18])
            .style(primary_button(dark))
            .on_press(Message::SaveFolderForm),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let body = column![
        header,
        rename_section,
        move_section,
        subfolder_section,
        danger_zone,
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
