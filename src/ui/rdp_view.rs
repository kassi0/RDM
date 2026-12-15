use crate::app::{DetachedTab, Message, RdpSessionState, RdpStatus};
use crate::protocols::rdp_client::RdpMouseButton;
use crate::theme::{
    badge_style, card_style, danger_button, palette, primary_button, secondary_button,
};
use iced::keyboard::key::Code;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Image, Path};
use iced::widget::{button, column, container, row, text, Space};
use iced::{Alignment, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct RdpFrameStrip {
    pub y_offset: u16,
    pub height: u16,
    pub handle: iced::widget::image::Handle,
}

/// Divide um quadro RGBA em faixas horizontais abaixo de 2 MiB para que o `iced_wgpu`
/// envie as texturas de forma síncrona em qualquer janela (principal ou destacada).
pub fn split_rgba_into_strips(width: u16, height: u16, rgba: &[u8]) -> Vec<RdpFrameStrip> {
    const MAX_STRIP_BYTES: usize = 1_500_000;

    let w = usize::from(width);
    let h = usize::from(height);
    if w == 0 || h == 0 || rgba.len() != w * h * 4 {
        return Vec::new();
    }

    let row_bytes = w * 4;
    let max_rows = (MAX_STRIP_BYTES / row_bytes).clamp(1, h);
    let mut strips = Vec::with_capacity(h.div_ceil(max_rows));

    let mut y = 0usize;
    while y < h {
        let strip_h = (h - y).min(max_rows);
        let start = y * row_bytes;
        let end = (y + strip_h) * row_bytes;
        let handle = iced::widget::image::Handle::from_rgba(
            u32::from(width),
            strip_h as u32,
            rgba[start..end].to_vec(),
        );
        strips.push(RdpFrameStrip {
            y_offset: y as u16,
            height: strip_h as u16,
            handle,
        });
        y += strip_h;
    }
    strips
}

pub fn view_rdp_tab<'a>(
    session: &'a RdpSessionState,
    focused: bool,
    is_detached: bool,
    dark: bool,
) -> Element<'a, Message> {
    let p = palette(dark);

    let (status_label, status_color) = match &session.status {
        RdpStatus::Connecting(msg) => (msg.as_str(), p.warning),
        RdpStatus::Connected => ("Conectado", p.success),
        RdpStatus::Disconnected(msg) => (msg.as_str(), p.text_muted),
        RdpStatus::Error(err) => (err.as_str(), p.danger),
    };

    let mut toolbar = row![
        column![
            text(&session.title).size(14).color(p.text_primary),
            text(format!(
                "{} • {} ({}×{})",
                session.address, status_label, session.desktop_width, session.desktop_height
            ))
            .size(11)
            .color(status_color),
        ]
        .spacing(2),
        Space::new().width(Length::Fill),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let (focus_label, focus_color) = if focused {
        ("Teclado ativo", p.success)
    } else {
        ("Clique na tela", p.text_muted)
    };
    toolbar = toolbar.push(
        container(text(focus_label).size(10))
            .padding([3, 8])
            .style(badge_style(focus_color)),
    );

    if session.connection.rdp.clipboard {
        toolbar = toolbar.push(
            container(text("Clipboard: Bidirecional").size(10))
                .padding([3, 8])
                .style(badge_style(p.accent)),
        );
    }

    let detach_btn = if is_detached {
        button(text("↙ Voltar p/ Aba").size(12))
            .padding([5, 10])
            .style(secondary_button(dark))
            .on_press(Message::ReattachTab(DetachedTab::Rdp(session.id)))
    } else {
        button(text("↗ Janela").size(12))
            .padding([5, 10])
            .style(secondary_button(dark))
            .on_press(Message::DetachTab(DetachedTab::Rdp(session.id)))
    };

    toolbar = toolbar
        .push(
            button(text("Ctrl+Alt+Del").size(12))
                .padding([5, 10])
                .style(secondary_button(dark))
                .on_press(Message::RdpSendCtrlAltDel(session.id)),
        )
        .push(
            button(text("Colar Local→RDP").size(12))
                .padding([5, 10])
                .style(secondary_button(dark))
                .on_press(Message::RdpPushClipboardRequest(session.id)),
        )
        .push(
            button(text("Ajustar Tela").size(12))
                .padding([5, 10])
                .style(secondary_button(dark))
                .on_press(Message::RdpFitResolution(session.id)),
        )
        .push(
            button(text("Reconectar").size(12))
                .padding([5, 10])
                .style(primary_button(dark))
                .on_press(Message::RdpReconnect(session.id)),
        )
        .push(
            button(text("Abrir Externo").size(12))
                .padding([5, 10])
                .style(secondary_button(dark))
                .on_press(Message::RdpOpenExternal(session.id)),
        )
        .push(detach_btn)
        .push(
            button(text("Fechar").size(12))
                .padding([5, 10])
                .style(danger_button(dark))
                .on_press(Message::CloseRdpTab(session.id)),
        );

    let viewport: Element<'a, Message> = if !session.frame_strips.is_empty() {
        let canvas = Canvas::new(RdpCanvas {
            session,
            session_id: session.id,
            focused,
            accent: p.accent,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let canvas_box = container(canvas)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(2)
            .style(card_style(dark));

        match &session.status {
            RdpStatus::Disconnected(msg) | RdpStatus::Error(msg) => {
                let is_err = matches!(session.status, RdpStatus::Error(_));
                let banner = container(
                    row![
                        text(msg)
                            .size(12)
                            .color(if is_err { p.danger } else { p.text_primary })
                            .width(Length::Fill),
                        button(text("Reconectar").size(12))
                            .padding([4, 10])
                            .style(primary_button(dark))
                            .on_press(Message::RdpReconnect(session.id)),
                        button(text("Abrir Externo").size(12))
                            .padding([4, 10])
                            .style(secondary_button(dark))
                            .on_press(Message::RdpOpenExternal(session.id)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([8, 12])
                .width(Length::Fill)
                .style(card_style(dark));

                column![banner, canvas_box]
                    .spacing(6)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            }
            _ => canvas_box.into(),
        }
    } else {
        let is_err = matches!(session.status, RdpStatus::Error(_));
        let heading = match &session.status {
            RdpStatus::Connecting(_) => "Conectando à sessão RDP...",
            RdpStatus::Connected => "Aguardando primeiro quadro de vídeo...",
            RdpStatus::Disconnected(_) => "Sessão RDP encerrada",
            RdpStatus::Error(_) => "Erro ao conectar via RDP",
        };
        let status_card = container(
            column![
                text(heading).size(18).color(p.text_primary),
                text(status_label)
                    .size(13)
                    .color(if is_err { p.danger } else { p.text_muted }),
                row![
                    button(text("Reconectar").size(13))
                        .padding([8, 16])
                        .style(primary_button(dark))
                        .on_press(Message::RdpReconnect(session.id)),
                    button(text("Abrir Externo (FreeRDP / mstsc)").size(13))
                        .padding([8, 16])
                        .style(secondary_button(dark))
                        .on_press(Message::RdpOpenExternal(session.id)),
                ]
                .spacing(10),
            ]
            .spacing(12)
            .max_width(560),
        )
        .padding(24)
        .style(card_style(dark));

        container(
            container(status_card)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(card_style(dark))
        .into()
    };

    column![toolbar, viewport]
        .spacing(8)
        .padding(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub fn compute_dest_rect(container_size: Size, desktop_w: u16, desktop_h: u16) -> Rectangle {
    let cw = container_size.width.max(1.0);
    let ch = container_size.height.max(1.0);
    let dw = f32::from(desktop_w.max(1));
    let dh = f32::from(desktop_h.max(1));

    let scale = (cw / dw).min(ch / dh);
    let render_w = (dw * scale).max(1.0);
    let render_h = (dh * scale).max(1.0);
    let x = ((cw - render_w) * 0.5).max(0.0);
    let y = ((ch - render_h) * 0.5).max(0.0);

    Rectangle {
        x,
        y,
        width: render_w,
        height: render_h,
    }
}

pub fn map_cursor_to_desktop(
    pos: Point,
    dest: Rectangle,
    desktop_w: u16,
    desktop_h: u16,
) -> Option<(u16, u16)> {
    if pos.x < dest.x
        || pos.x > dest.x + dest.width
        || pos.y < dest.y
        || pos.y > dest.y + dest.height
    {
        return None;
    }
    let nx = ((pos.x - dest.x) / dest.width.max(1.0)).clamp(0.0, 1.0);
    let ny = ((pos.y - dest.y) / dest.height.max(1.0)).clamp(0.0, 1.0);
    let max_x = f32::from(desktop_w.saturating_sub(1));
    let max_y = f32::from(desktop_h.saturating_sub(1));
    Some((
        (nx * max_x).round().clamp(0.0, max_x) as u16,
        (ny * max_y).round().clamp(0.0, max_y) as u16,
    ))
}

fn map_mouse_button(button: mouse::Button) -> Option<RdpMouseButton> {
    match button {
        mouse::Button::Left => Some(RdpMouseButton::Left),
        mouse::Button::Right => Some(RdpMouseButton::Right),
        mouse::Button::Middle => Some(RdpMouseButton::Middle),
        mouse::Button::Back => Some(RdpMouseButton::X1),
        mouse::Button::Forward => Some(RdpMouseButton::X2),
        mouse::Button::Other(_) => None,
    }
}

pub fn map_physical_code_to_scancode(code: Code) -> Option<(u8, bool)> {
    match code {
        Code::Escape => Some((0x01, false)),
        Code::Digit1 => Some((0x02, false)),
        Code::Digit2 => Some((0x03, false)),
        Code::Digit3 => Some((0x04, false)),
        Code::Digit4 => Some((0x05, false)),
        Code::Digit5 => Some((0x06, false)),
        Code::Digit6 => Some((0x07, false)),
        Code::Digit7 => Some((0x08, false)),
        Code::Digit8 => Some((0x09, false)),
        Code::Digit9 => Some((0x0A, false)),
        Code::Digit0 => Some((0x0B, false)),
        Code::Minus => Some((0x0C, false)),
        Code::Equal => Some((0x0D, false)),
        Code::Backspace => Some((0x0E, false)),
        Code::Tab => Some((0x0F, false)),
        Code::KeyQ => Some((0x10, false)),
        Code::KeyW => Some((0x11, false)),
        Code::KeyE => Some((0x12, false)),
        Code::KeyR => Some((0x13, false)),
        Code::KeyT => Some((0x14, false)),
        Code::KeyY => Some((0x15, false)),
        Code::KeyU => Some((0x16, false)),
        Code::KeyI => Some((0x17, false)),
        Code::KeyO => Some((0x18, false)),
        Code::KeyP => Some((0x19, false)),
        Code::BracketLeft => Some((0x1A, false)),
        Code::BracketRight => Some((0x1B, false)),
        Code::Enter => Some((0x1C, false)),
        Code::ControlLeft => Some((0x1D, false)),
        Code::KeyA => Some((0x1E, false)),
        Code::KeyS => Some((0x1F, false)),
        Code::KeyD => Some((0x20, false)),
        Code::KeyF => Some((0x21, false)),
        Code::KeyG => Some((0x22, false)),
        Code::KeyH => Some((0x23, false)),
        Code::KeyJ => Some((0x24, false)),
        Code::KeyK => Some((0x25, false)),
        Code::KeyL => Some((0x26, false)),
        Code::Semicolon => Some((0x27, false)),
        Code::Quote => Some((0x28, false)),
        Code::Backquote => Some((0x29, false)),
        Code::ShiftLeft => Some((0x2A, false)),
        Code::Backslash => Some((0x2B, false)),
        Code::KeyZ => Some((0x2C, false)),
        Code::KeyX => Some((0x2D, false)),
        Code::KeyC => Some((0x2E, false)),
        Code::KeyV => Some((0x2F, false)),
        Code::KeyB => Some((0x30, false)),
        Code::KeyN => Some((0x31, false)),
        Code::KeyM => Some((0x32, false)),
        Code::Comma => Some((0x33, false)),
        Code::Period => Some((0x34, false)),
        Code::Slash => Some((0x35, false)),
        Code::ShiftRight => Some((0x36, false)),
        Code::NumpadMultiply => Some((0x37, false)),
        Code::AltLeft => Some((0x38, false)),
        Code::Space => Some((0x39, false)),
        Code::CapsLock => Some((0x3A, false)),
        Code::F1 => Some((0x3B, false)),
        Code::F2 => Some((0x3C, false)),
        Code::F3 => Some((0x3D, false)),
        Code::F4 => Some((0x3E, false)),
        Code::F5 => Some((0x3F, false)),
        Code::F6 => Some((0x40, false)),
        Code::F7 => Some((0x41, false)),
        Code::F8 => Some((0x42, false)),
        Code::F9 => Some((0x43, false)),
        Code::F10 => Some((0x44, false)),
        Code::NumLock => Some((0x45, false)),
        Code::ScrollLock => Some((0x46, false)),
        Code::Numpad7 => Some((0x47, false)),
        Code::Numpad8 => Some((0x48, false)),
        Code::Numpad9 => Some((0x49, false)),
        Code::NumpadSubtract => Some((0x4A, false)),
        Code::Numpad4 => Some((0x4B, false)),
        Code::Numpad5 => Some((0x4C, false)),
        Code::Numpad6 => Some((0x4D, false)),
        Code::NumpadAdd => Some((0x4E, false)),
        Code::Numpad1 => Some((0x4F, false)),
        Code::Numpad2 => Some((0x50, false)),
        Code::Numpad3 => Some((0x51, false)),
        Code::Numpad0 => Some((0x52, false)),
        Code::NumpadDecimal => Some((0x53, false)),
        Code::IntlBackslash => Some((0x56, false)),
        Code::F11 => Some((0x57, false)),
        Code::F12 => Some((0x58, false)),
        Code::IntlRo => Some((0x73, false)),
        // Extended (0xE0) keys
        Code::NumpadEnter => Some((0x1C, true)),
        Code::ControlRight => Some((0x1D, true)),
        Code::NumpadDivide => Some((0x35, true)),
        Code::PrintScreen => Some((0x37, true)),
        Code::AltRight => Some((0x38, true)),
        Code::Home => Some((0x47, true)),
        Code::ArrowUp => Some((0x48, true)),
        Code::PageUp => Some((0x49, true)),
        Code::ArrowLeft => Some((0x4B, true)),
        Code::ArrowRight => Some((0x4D, true)),
        Code::End => Some((0x4F, true)),
        Code::ArrowDown => Some((0x50, true)),
        Code::PageDown => Some((0x51, true)),
        Code::Insert => Some((0x52, true)),
        Code::Delete => Some((0x53, true)),
        Code::SuperLeft => Some((0x5B, true)),
        Code::SuperRight => Some((0x5C, true)),
        Code::ContextMenu => Some((0x5D, true)),
        _ => None,
    }
}

struct RdpCanvas<'a> {
    session: &'a RdpSessionState,
    session_id: Uuid,
    focused: bool,
    accent: Color,
}

#[derive(Default)]
struct RdpCanvasState {
    last_viewport: (u16, u16),
    last_mouse: Option<(u16, u16)>,
}

impl<'a> canvas::Program<Message> for RdpCanvas<'a> {
    type State = RdpCanvasState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let vw = bounds.width.floor().max(0.0) as u16;
        let vh = bounds.height.floor().max(0.0) as u16;
        if vw >= 320 && vh >= 240 && state.last_viewport != (vw, vh) {
            state.last_viewport = (vw, vh);
            return Some(canvas::Action::publish(Message::RdpViewportMeasured(
                self.session_id,
                vw,
                vh,
            )));
        }

        let dest = compute_dest_rect(
            bounds.size(),
            self.session.desktop_width,
            self.session.desktop_height,
        );

        if let canvas::Event::Mouse(mouse_evt) = event {
            match mouse_evt {
                mouse::Event::CursorMoved { .. } => {
                    if let Some(pos) = cursor.position_in(bounds) {
                        if let Some((rx, ry)) = map_cursor_to_desktop(
                            pos,
                            dest,
                            self.session.desktop_width,
                            self.session.desktop_height,
                        ) {
                            if state.last_mouse != Some((rx, ry)) {
                                state.last_mouse = Some((rx, ry));
                                return Some(canvas::Action::publish(Message::RdpMouseMove(
                                    self.session_id,
                                    rx,
                                    ry,
                                )));
                            }
                        }
                    }
                }
                mouse::Event::ButtonPressed(btn) => {
                    if cursor.is_over(bounds) {
                        if let Some(mapped) = map_mouse_button(*btn) {
                            return Some(canvas::Action::publish(Message::RdpMouseButton(
                                self.session_id,
                                mapped,
                                true,
                            )));
                        }
                    }
                }
                mouse::Event::ButtonReleased(btn) => {
                    if let Some(mapped) = map_mouse_button(*btn) {
                        return Some(canvas::Action::publish(Message::RdpMouseButton(
                            self.session_id,
                            mapped,
                            false,
                        )));
                    }
                }
                mouse::Event::WheelScrolled { delta } if cursor.is_over(bounds) => {
                    let (vertical, steps) = match delta {
                        mouse::ScrollDelta::Lines { x, y } => {
                            if y.abs() >= x.abs() {
                                (true, (*y * 120.0).round() as i16)
                            } else {
                                (false, (*x * 120.0).round() as i16)
                            }
                        }
                        mouse::ScrollDelta::Pixels { x, y } => {
                            if y.abs() >= x.abs() {
                                (true, (*y * 4.0).round() as i16)
                            } else {
                                (false, (*x * 4.0).round() as i16)
                            }
                        }
                    };
                    if steps != 0 {
                        return Some(canvas::Action::publish(Message::RdpMouseWheel(
                            self.session_id,
                            vertical,
                            steps,
                        )));
                    }
                }
                _ => {}
            }
        }

        None
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill_rectangle(
            Point::ORIGIN,
            bounds.size(),
            Color::from_rgb8(11, 15, 20),
        );

        let dest = compute_dest_rect(
            bounds.size(),
            self.session.desktop_width,
            self.session.desktop_height,
        );

        let total_h = f32::from(self.session.desktop_height.max(1));
        for strip in &self.session.frame_strips {
            let y0 = dest.y + dest.height * (f32::from(strip.y_offset) / total_h);
            let y1 = dest.y
                + dest.height * (f32::from(strip.y_offset.saturating_add(strip.height)) / total_h);
            let strip_rect = Rectangle {
                x: dest.x,
                y: y0,
                width: dest.width,
                height: (y1 - y0).max(1.0),
            };
            frame.draw_image(strip_rect, Image::new(strip.handle.clone()).snap(true));
        }

        if self.focused {
            let outline = Path::rectangle(
                Point::new(dest.x + 0.5, dest.y + 0.5),
                Size::new((dest.width - 1.0).max(1.0), (dest.height - 1.0).max(1.0)),
            );
            frame.stroke(
                &outline,
                canvas::Stroke::default()
                    .with_color(Color {
                        a: 0.45,
                        ..self.accent
                    })
                    .with_width(1.0),
            );
        }

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dest_rect_and_cursor_mapping_preserve_aspect_and_bounds() {
        let dest = compute_dest_rect(Size::new(1000.0, 800.0), 1280, 720);
        // 16:9 inside 1000x800 => width=1000, height=562.5, y=(800-562.5)/2=118.75
        assert!((dest.width - 1000.0).abs() < 0.1);
        assert!((dest.height - 562.5).abs() < 0.1);
        assert!((dest.y - 118.75).abs() < 0.1);

        assert_eq!(
            map_cursor_to_desktop(Point::new(500.0, 50.0), dest, 1280, 720),
            None
        );
        let center = map_cursor_to_desktop(Point::new(500.0, 400.0), dest, 1280, 720).unwrap();
        assert!((center.0 as i32 - 640).abs() <= 1);
        assert!((center.1 as i32 - 360).abs() <= 1);
    }

    #[test]
    fn scancode_mapping_covers_standard_and_extended_keys() {
        assert_eq!(map_physical_code_to_scancode(Code::Enter), Some((0x1C, false)));
        assert_eq!(map_physical_code_to_scancode(Code::Delete), Some((0x53, true)));
        assert_eq!(map_physical_code_to_scancode(Code::ArrowUp), Some((0x48, true)));
        assert_eq!(map_physical_code_to_scancode(Code::F12), Some((0x58, false)));
        assert_eq!(
            map_physical_code_to_scancode(Code::IntlBackslash),
            Some((0x56, false))
        );
    }

    #[test]
    fn split_rgba_into_strips_respects_sync_size_and_covers_full_height() {
        for (w, h) in [(1280u16, 720u16), (1920u16, 1080u16), (2560u16, 1440u16)] {
            let rgba = vec![0xAAu8; usize::from(w) * usize::from(h) * 4];
            let strips = split_rgba_into_strips(w, h, &rgba);
            assert!(!strips.is_empty());
            let mut covered_y = 0u16;
            for s in &strips {
                assert_eq!(s.y_offset, covered_y);
                assert!(s.height > 0);
                let byte_len = usize::from(w) * usize::from(s.height) * 4;
                assert!(byte_len < 2 * 1024 * 1024);
                covered_y += s.height;
            }
            assert_eq!(covered_y, h);
        }
    }
}
