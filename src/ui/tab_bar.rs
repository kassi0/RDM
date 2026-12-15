use crate::app::{App, DetachedTab, Message, TabKind};
use crate::icon::app_logo;
use crate::theme::{ghost_button, palette, primary_button, secondary_button, sidebar_bg};
use iced::widget::{button, container, row, scrollable, text, Space};
use iced::{Alignment, Element, Length};

pub fn view_tab_bar(app: &App) -> Element<'_, Message> {
    let dark = app.config.dark_mode;
    let p = palette(dark);

    let mut tabs = row![].spacing(6).align_y(Alignment::Center);

    tabs = tabs.push(
        button(text("Dashboard").size(13))
            .padding([6, 12])
            .style(ghost_button(dark, app.active_tab == TabKind::Dashboard))
            .on_press(Message::SelectTab(TabKind::Dashboard)),
    );

    if let Some((_, sel_conn)) = app
        .selected_connection_id
        .and_then(|id| app.find_connection(id))
    {
        tabs = tabs.push(
            button(text(format!("Host: {}", sel_conn.name)).size(13))
                .padding([6, 12])
                .style(ghost_button(dark, app.active_tab == TabKind::HostDetails))
                .on_press(Message::SelectTab(TabKind::HostDetails)),
        );
    }

    for session in &app.rdp_sessions {
        let detached_ref = DetachedTab::Rdp(session.id);
        let is_detached = app.is_tab_detached(detached_ref);
        let is_active = !is_detached && app.active_tab == TabKind::Rdp(session.id);
        let label = if is_detached {
            format!("↗ RDP: {}", session.title)
        } else {
            format!("RDP: {}", session.title)
        };
        let tab_btn = button(text(label).size(13))
            .padding([6, 10])
            .style(ghost_button(dark, is_active))
            .on_press(if is_detached {
                Message::FocusDetachedTab(detached_ref)
            } else {
                Message::SelectTab(TabKind::Rdp(session.id))
            });
        let pop_btn = button(text(if is_detached { "↙" } else { "↗" }).size(13))
            .padding([4, 6])
            .style(ghost_button(dark, false))
            .on_press(if is_detached {
                Message::ReattachTab(detached_ref)
            } else {
                Message::DetachTab(detached_ref)
            });
        let close_btn = button(text("×").size(14))
            .padding([4, 7])
            .style(ghost_button(dark, false))
            .on_press(Message::CloseRdpTab(session.id));
        tabs = tabs.push(
            row![tab_btn, pop_btn, close_btn]
                .spacing(2)
                .align_y(Alignment::Center),
        );
    }

    for session in &app.ssh_sessions {
        let detached_ref = DetachedTab::Ssh(session.id);
        let is_detached = app.is_tab_detached(detached_ref);
        let is_active = !is_detached && app.active_tab == TabKind::Ssh(session.id);
        let label = if is_detached {
            format!("↗ SSH: {}", session.title)
        } else {
            format!("SSH: {}", session.title)
        };
        let tab_btn = button(text(label).size(13))
            .padding([6, 10])
            .style(ghost_button(dark, is_active))
            .on_press(if is_detached {
                Message::FocusDetachedTab(detached_ref)
            } else {
                Message::SelectTab(TabKind::Ssh(session.id))
            });
        let pop_btn = button(text(if is_detached { "↙" } else { "↗" }).size(13))
            .padding([4, 6])
            .style(ghost_button(dark, false))
            .on_press(if is_detached {
                Message::ReattachTab(detached_ref)
            } else {
                Message::DetachTab(detached_ref)
            });
        let close_btn = button(text("×").size(14))
            .padding([4, 7])
            .style(ghost_button(dark, false))
            .on_press(Message::CloseSshTab(session.id));
        tabs = tabs.push(
            row![tab_btn, pop_btn, close_btn]
                .spacing(2)
                .align_y(Alignment::Center),
        );
    }

    for session in &app.sftp_sessions {
        let detached_ref = DetachedTab::Sftp(session.id);
        let is_detached = app.is_tab_detached(detached_ref);
        let is_active = !is_detached && app.active_tab == TabKind::Sftp(session.id);
        let label = if is_detached {
            format!("↗ SFTP: {}", session.title)
        } else {
            format!("SFTP: {}", session.title)
        };
        let tab_btn = button(text(label).size(13))
            .padding([6, 10])
            .style(ghost_button(dark, is_active))
            .on_press(if is_detached {
                Message::FocusDetachedTab(detached_ref)
            } else {
                Message::SelectTab(TabKind::Sftp(session.id))
            });
        let pop_btn = button(text(if is_detached { "↙" } else { "↗" }).size(13))
            .padding([4, 6])
            .style(ghost_button(dark, false))
            .on_press(if is_detached {
                Message::ReattachTab(detached_ref)
            } else {
                Message::DetachTab(detached_ref)
            });
        let close_btn = button(text("×").size(14))
            .padding([4, 7])
            .style(ghost_button(dark, false))
            .on_press(Message::CloseSftpTab(session.id));
        tabs = tabs.push(
            row![tab_btn, pop_btn, close_btn]
                .spacing(2)
                .align_y(Alignment::Center),
        );
    }

    tabs = tabs.push(
        button(text("Configurações").size(13))
            .padding([6, 12])
            .style(ghost_button(dark, app.active_tab == TabKind::Settings))
            .on_press(Message::SelectTab(TabKind::Settings)),
    );

    let account_label = if let Some(tokens) = &app.config.google_tokens {
        format!("Gmail: {}", tokens.email)
    } else {
        "Drive desconectado".to_string()
    };

    let sync_label = if app.sync_busy {
        "Sincronizando..."
    } else {
        "Sincronizar Drive"
    };

    let mut sync_btn = button(text(sync_label).size(12))
        .padding([6, 12])
        .style(primary_button(dark));
    if !app.sync_busy && app.config.google_tokens.is_some() {
        sync_btn = sync_btn.on_press(Message::SyncNow);
    }

    let lock_btn = button(text("Bloquear").size(12))
        .padding([6, 12])
        .style(secondary_button(dark))
        .on_press(Message::LockVault);

    let mut right_controls = row![
        text(account_label).size(12).color(p.text_muted),
        sync_btn,
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if app.config.systray_enabled {
        right_controls = right_controls.push(
            button(text("Bandeja").size(12))
                .padding([6, 10])
                .style(secondary_button(dark))
                .on_press(Message::MinimizeToTrayNow),
        );
    }

    right_controls = right_controls.push(lock_btn);

    let bar = row![
        app_logo(20.0),
        scrollable(tabs)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(4).scroller_width(4)
            ))
            .width(Length::Fill),
        Space::new().width(10),
        right_controls
    ]
    .spacing(8)
    .padding([8, 12])
    .align_y(Alignment::Center);

    container(bar)
        .width(Length::Fill)
        .style(sidebar_bg(dark))
        .into()
}
