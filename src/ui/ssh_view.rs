use crate::app::{DetachedTab, Message, SshSessionState, SshStatus};
use crate::theme::{
    badge_style, card_style, danger_button, palette, primary_button, secondary_button,
};
use iced::alignment;
use iced::keyboard::key::Named;
use iced::keyboard::{Event as KeyEvent, Key, Modifiers};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Text};
use iced::widget::{button, column, container, row, text, Space};
use iced::{Alignment, Color, Element, Font, Length, Point, Rectangle, Renderer, Size, Theme};
use uuid::Uuid;

pub fn view_ssh_tab<'a>(
    session: &'a SshSessionState,
    is_detached: bool,
    dark: bool,
) -> Element<'a, Message> {
    let p = palette(dark);

    let (status_label, status_color) = match &session.status {
        SshStatus::Connecting => ("Conectando...", p.warning),
        SshStatus::Connected => ("Conectado", p.success),
        SshStatus::Closed(msg) => (msg.as_str(), p.text_muted),
        SshStatus::Error(err) => (err.as_str(), p.danger),
    };

    let mut toolbar = row![
        column![
            text(&session.title).size(14).color(p.text_primary),
            text(format!(
                "{} • {} ({}x{})",
                session.address, status_label, session.cols, session.rows
            ))
            .size(11)
            .color(status_color),
        ]
        .spacing(2),
        Space::new().width(Length::Fill),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if session.connection.ssh.clipboard {
        toolbar = toolbar.push(
            container(text("Clipboard: Bidirecional").size(10))
                .padding([3, 8])
                .style(badge_style(p.success)),
        );
    }

    let detach_btn = if is_detached {
        button(text("↙ Voltar p/ Aba").size(12))
            .padding([5, 10])
            .style(secondary_button(dark))
            .on_press(Message::ReattachTab(DetachedTab::Ssh(session.id)))
    } else {
        button(text("↗ Janela").size(12))
            .padding([5, 10])
            .style(secondary_button(dark))
            .on_press(Message::DetachTab(DetachedTab::Ssh(session.id)))
    };

    toolbar = toolbar
        .push(
            button(text("A-").size(12))
                .padding([5, 9])
                .style(secondary_button(dark))
                .on_press(Message::SshAdjustFont(session.id, -1.0)),
        )
        .push(
            button(text("A+").size(12))
                .padding([5, 9])
                .style(secondary_button(dark))
                .on_press(Message::SshAdjustFont(session.id, 1.0)),
        )
        .push(
            button(text("Colar").size(12))
                .padding([5, 10])
                .style(secondary_button(dark))
                .on_press(Message::SshPasteRequest(session.id)),
        )
        .push(
            button(text("Copiar").size(12))
                .padding([5, 10])
                .style(secondary_button(dark))
                .on_press(Message::SshCopyScreen(session.id)),
        )
        .push(
            button(text("Reconectar").size(12))
                .padding([5, 10])
                .style(primary_button(dark))
                .on_press(Message::SshReconnect(session.id)),
        )
        .push(detach_btn)
        .push(
            button(text("Fechar").size(12))
                .padding([5, 10])
                .style(danger_button(dark))
                .on_press(Message::CloseSshTab(session.id)),
        );

    let terminal_canvas = Canvas::new(TerminalCanvas {
        session,
        session_id: session.id,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    let term_box = container(terminal_canvas)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(4)
        .style(card_style(dark));

    column![toolbar, term_box]
        .spacing(8)
        .padding(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

struct TerminalCanvas<'a> {
    session: &'a SshSessionState,
    session_id: Uuid,
}

#[derive(Default)]
struct TerminalCanvasState {
    last_cols: u16,
    last_rows: u16,
}

impl<'a> canvas::Program<Message> for TerminalCanvas<'a> {
    type State = TerminalCanvasState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let font_size = self.session.font_size;
        let char_w = (font_size * 0.60).max(6.0);
        let line_h = (font_size * 1.28).max(12.0);
        let target_cols = ((bounds.width - 12.0).max(80.0) / char_w).floor() as u16;
        let target_rows = ((bounds.height - 12.0).max(40.0) / line_h).floor() as u16;
        let target_cols = target_cols.clamp(20, 300);
        let target_rows = target_rows.clamp(5, 120);

        if (state.last_cols != target_cols || state.last_rows != target_rows)
            && (target_cols != self.session.cols || target_rows != self.session.rows)
        {
            state.last_cols = target_cols;
            state.last_rows = target_rows;
            return Some(canvas::Action::publish(Message::SshResize(
                self.session_id,
                target_cols,
                target_rows,
            )));
        }

        if let canvas::Event::Mouse(mouse_evt) = event {
            let cell_from_cursor = |cur: mouse::Cursor| -> Option<(u16, u16)> {
                let pos = cur.position_in(bounds)?;
                let col = ((pos.x - 6.0).max(0.0) / char_w).floor() as u16;
                let row = ((pos.y - 6.0).max(0.0) / line_h).floor() as u16;
                Some((
                    row.min(self.session.rows.saturating_sub(1)),
                    col.min(self.session.cols.saturating_sub(1)),
                ))
            };

            match mouse_evt {
                mouse::Event::ButtonPressed(mouse::Button::Left) => {
                    if let Some((r, c)) = cell_from_cursor(cursor) {
                        return Some(canvas::Action::publish(Message::SshSelectionStart(
                            self.session_id,
                            r,
                            c,
                        )));
                    }
                }
                mouse::Event::CursorMoved { .. } => {
                    if self.session.selecting {
                        if let Some((r, c)) = cell_from_cursor(cursor) {
                            return Some(canvas::Action::publish(Message::SshSelectionUpdate(
                                self.session_id,
                                r,
                                c,
                            )));
                        }
                    }
                }
                mouse::Event::ButtonReleased(mouse::Button::Left) => {
                    if self.session.selecting {
                        return Some(canvas::Action::publish(Message::SshSelectionEnd(
                            self.session_id,
                        )));
                    }
                }
                mouse::Event::ButtonPressed(mouse::Button::Right | mouse::Button::Middle) => {
                    if cursor.is_over(bounds) && self.session.connection.ssh.clipboard {
                        return Some(canvas::Action::publish(Message::SshPasteRequest(
                            self.session_id,
                        )));
                    }
                }
                mouse::Event::WheelScrolled { delta } if cursor.is_over(bounds) => {
                    let lines = match delta {
                        mouse::ScrollDelta::Lines { y, .. } => *y as i32,
                        mouse::ScrollDelta::Pixels { y, .. } => (*y / 20.0) as i32,
                    };
                    if lines != 0 {
                        return Some(canvas::Action::publish(Message::SshScroll(
                            self.session_id,
                            lines,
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
        let geom = self.session.cache.draw(renderer, bounds.size(), |frame| {
            let default_bg = Color::from_rgb8(11, 15, 21);
            let default_fg = Color::from_rgb8(226, 232, 240);
            frame.fill_rectangle(Point::ORIGIN, bounds.size(), default_bg);

            let screen = self.session.parser.screen();
            let (rows_nz, cols_nz) = screen.size();
            let rows = rows_nz.get();
            let cols = cols_nz.get();

            let font_size = self.session.font_size;
            let char_w = (font_size * 0.60).max(6.0);
            let line_h = (font_size * 1.28).max(12.0);
            let origin_x = 6.0;
            let origin_y = 6.0;

            let (cur_row, cur_col) = screen.cursor_position();
            let show_cursor = !screen.hide_cursor() && screen.scrollback() == 0;
            let norm_sel = self
                .session
                .selection
                .filter(|(a, b)| a != b)
                .map(|(a, b)| if a <= b { (a, b) } else { (b, a) });

            let mut run_text = String::with_capacity(cols as usize);

            for r in 0..rows {
                let y = origin_y + (r as f32) * line_h;
                if y > bounds.height {
                    break;
                }

                // Pass 1: batch contiguous background / selection rectangles per row
                let mut bg_run_start: Option<(f32, Color)> = None;
                let mut bg_run_w: f32 = 0.0;
                let mut sel_run_start: Option<f32> = None;
                let mut sel_run_w: f32 = 0.0;

                // Pass 2 state: batch contiguous foreground ASCII runs
                let mut text_run_start_x: f32 = 0.0;
                let mut text_run_fg = default_fg;
                run_text.clear();

                let flush_text = |frame: &mut Frame, txt: &mut String, start_x: f32, fg: Color| {
                    if !txt.is_empty() {
                        if txt.chars().any(|ch| ch != ' ') {
                            frame.fill_text(Text {
                                content: std::mem::take(txt),
                                position: Point::new(start_x, y),
                                color: fg,
                                size: iced::Pixels(font_size),
                                font: Font::MONOSPACE,
                                align_x: iced::widget::text::Alignment::Left,
                                align_y: alignment::Vertical::Top,
                                ..Default::default()
                            });
                        } else {
                            txt.clear();
                        }
                    }
                };

                for c in 0..cols {
                    let x = origin_x + (c as f32) * char_w;
                    if x > bounds.width {
                        break;
                    }
                    let Some(cell) = screen.cell(r, c) else {
                        flush_text(frame, &mut run_text, text_run_start_x, text_run_fg);
                        if let Some((bx, bcolor)) = bg_run_start.take() {
                            frame.fill_rectangle(Point::new(bx, y), Size::new(bg_run_w + 0.5, line_h), bcolor);
                        }
                        if let Some(sx) = sel_run_start.take() {
                            frame.fill_rectangle(
                                Point::new(sx, y),
                                Size::new(sel_run_w + 0.5, line_h),
                                Color::from_rgba8(59, 130, 246, 0.38),
                            );
                        }
                        continue;
                    };
                    if cell.is_wide_continuation() {
                        continue;
                    }

                    let mut fg = map_vt_color(cell.fgcolor(), default_fg, true);
                    let mut bg = map_vt_color(cell.bgcolor(), default_bg, false);
                    if cell.inverse() {
                        std::mem::swap(&mut fg, &mut bg);
                    }

                    let is_cursor = show_cursor && r == cur_row && c == cur_col;
                    if is_cursor {
                        bg = Color::from_rgb8(96, 165, 250);
                        fg = Color::from_rgb8(11, 15, 21);
                    }

                    let cell_w = if cell.is_wide() { char_w * 2.0 } else { char_w };

                    if bg != default_bg {
                        match bg_run_start {
                            Some((_, cur_c)) if cur_c == bg => bg_run_w += cell_w,
                            Some((bx, cur_c)) => {
                                frame.fill_rectangle(Point::new(bx, y), Size::new(bg_run_w + 0.5, line_h), cur_c);
                                bg_run_start = Some((x, bg));
                                bg_run_w = cell_w;
                            }
                            None => {
                                bg_run_start = Some((x, bg));
                                bg_run_w = cell_w;
                            }
                        }
                    } else if let Some((bx, cur_c)) = bg_run_start.take() {
                        frame.fill_rectangle(Point::new(bx, y), Size::new(bg_run_w + 0.5, line_h), cur_c);
                    }

                    let is_selected = norm_sel.is_some_and(|((sr, sc), (er, ec))| {
                        let pos = (r, c);
                        pos >= (sr, sc) && pos <= (er, ec)
                    });
                    if is_selected {
                        if sel_run_start.is_some() {
                            sel_run_w += cell_w;
                        } else {
                            sel_run_start = Some(x);
                            sel_run_w = cell_w;
                        }
                    } else if let Some(sx) = sel_run_start.take() {
                        frame.fill_rectangle(
                            Point::new(sx, y),
                            Size::new(sel_run_w + 0.5, line_h),
                            Color::from_rgba8(59, 130, 246, 0.38),
                        );
                    }

                    let content = cell.contents();
                    if content.is_empty() || content == " " {
                        if !run_text.is_empty() {
                            if text_run_fg == fg {
                                run_text.push(' ');
                            } else {
                                flush_text(frame, &mut run_text, text_run_start_x, text_run_fg);
                            }
                        }
                    } else if !cell.is_wide() && content.is_ascii() {
                        if run_text.is_empty() {
                            text_run_start_x = x;
                            text_run_fg = fg;
                            run_text.push_str(content);
                        } else if text_run_fg == fg {
                            run_text.push_str(content);
                        } else {
                            flush_text(frame, &mut run_text, text_run_start_x, text_run_fg);
                            text_run_start_x = x;
                            text_run_fg = fg;
                            run_text.push_str(content);
                        }
                    } else {
                        flush_text(frame, &mut run_text, text_run_start_x, text_run_fg);
                        frame.fill_text(Text {
                            content: content.to_string(),
                            position: Point::new(x, y),
                            color: fg,
                            size: iced::Pixels(font_size),
                            font: Font::MONOSPACE,
                            align_x: iced::widget::text::Alignment::Left,
                            align_y: alignment::Vertical::Top,
                            ..Default::default()
                        });
                    }
                }

                if let Some((bx, cur_c)) = bg_run_start.take() {
                    frame.fill_rectangle(Point::new(bx, y), Size::new(bg_run_w + 0.5, line_h), cur_c);
                }
                if let Some(sx) = sel_run_start.take() {
                    frame.fill_rectangle(
                        Point::new(sx, y),
                        Size::new(sel_run_w + 0.5, line_h),
                        Color::from_rgba8(59, 130, 246, 0.38),
                    );
                }
                flush_text(frame, &mut run_text, text_run_start_x, text_run_fg);
            }

            if show_cursor {
                let cx = origin_x + (cur_col as f32) * char_w;
                let cy = origin_y + (cur_row as f32) * line_h;
                let rect = Path::rectangle(Point::new(cx, cy), Size::new(char_w, line_h));
                frame.stroke(
                    &rect,
                    canvas::Stroke::default()
                        .with_width(1.0)
                        .with_color(Color::from_rgb8(147, 197, 253)),
                );
            }
        });

        vec![geom]
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(bounds) {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::default()
        }
    }
}

fn map_vt_color(color: vt100::Color, fallback: Color, is_fg: bool) -> Color {
    match color {
        vt100::Color::Default => fallback,
        vt100::Color::Rgb(r, g, b) => Color::from_rgb8(r, g, b),
        vt100::Color::Idx(idx) => ansi_index_to_color(idx, is_fg),
    }
}

fn ansi_index_to_color(idx: u8, _is_fg: bool) -> Color {
    const ANSI16: [(u8, u8, u8); 16] = [
        (17, 24, 39),
        (239, 68, 68),
        (34, 197, 94),
        (234, 179, 8),
        (59, 130, 246),
        (168, 85, 247),
        (6, 182, 212),
        (203, 213, 225),
        (100, 116, 139),
        (248, 113, 113),
        (74, 222, 128),
        (250, 204, 21),
        (96, 165, 250),
        (192, 132, 252),
        (34, 211, 238),
        (248, 250, 252),
    ];

    if idx < 16 {
        let (r, g, b) = ANSI16[idx as usize];
        return Color::from_rgb8(r, g, b);
    }

    if idx < 232 {
        let n = idx - 16;
        let r = n / 36;
        let g = (n % 36) / 6;
        let b = n % 6;
        let conv = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
        return Color::from_rgb8(conv(r), conv(g), conv(b));
    }

    let gray = 8 + (idx - 232) * 10;
    Color::from_rgb8(gray, gray, gray)
}

pub enum KeyTranslation {
    Bytes(Vec<u8>),
    Paste,
    Copy,
    None,
}

pub fn translate_key_event(event: &KeyEvent, app_cursor: bool) -> KeyTranslation {
    let KeyEvent::KeyPressed {
        key,
        modifiers,
        text,
        ..
    } = event
    else {
        return KeyTranslation::None;
    };

    // Ctrl+Shift+V -> Paste, Ctrl+Shift+C -> Copy
    if modifiers.control() && modifiers.shift() {
        if let Key::Character(c) = key.as_ref() {
            let lower = c.to_lowercase();
            if lower == "v" {
                return KeyTranslation::Paste;
            }
            if lower == "c" {
                return KeyTranslation::Copy;
            }
        }
    }

    if modifiers.control() && !modifiers.alt() {
        if let Key::Character(c) = key.as_ref() {
            if let Some(ch) = c.chars().next() {
                let upper = ch.to_ascii_uppercase();
                if upper.is_ascii_alphabetic() {
                    let ctrl_byte = (upper as u8) - b'A' + 1;
                    return KeyTranslation::Bytes(vec![ctrl_byte]);
                }
            }
        }
    }

    match key.as_ref() {
        Key::Named(Named::Enter) => return KeyTranslation::Bytes(b"\r".to_vec()),
        Key::Named(Named::Backspace) => return KeyTranslation::Bytes(vec![0x7f]),
        Key::Named(Named::Tab) => return KeyTranslation::Bytes(b"\t".to_vec()),
        Key::Named(Named::Escape) => return KeyTranslation::Bytes(vec![0x1b]),
        Key::Named(Named::Space) => return KeyTranslation::Bytes(b" ".to_vec()),
        Key::Named(Named::ArrowUp) => {
            return KeyTranslation::Bytes(
                if app_cursor { b"\x1bOA" } else { b"\x1b[A" }.to_vec(),
            );
        }
        Key::Named(Named::ArrowDown) => {
            return KeyTranslation::Bytes(
                if app_cursor { b"\x1bOB" } else { b"\x1b[B" }.to_vec(),
            );
        }
        Key::Named(Named::ArrowRight) => {
            return KeyTranslation::Bytes(
                if app_cursor { b"\x1bOC" } else { b"\x1b[C" }.to_vec(),
            );
        }
        Key::Named(Named::ArrowLeft) => {
            return KeyTranslation::Bytes(
                if app_cursor { b"\x1bOD" } else { b"\x1b[D" }.to_vec(),
            );
        }
        Key::Named(Named::Home) => return KeyTranslation::Bytes(b"\x1b[H".to_vec()),
        Key::Named(Named::End) => return KeyTranslation::Bytes(b"\x1b[F".to_vec()),
        Key::Named(Named::Delete) => return KeyTranslation::Bytes(b"\x1b[3~".to_vec()),
        Key::Named(Named::Insert) => return KeyTranslation::Bytes(b"\x1b[2~".to_vec()),
        Key::Named(Named::PageUp) => return KeyTranslation::Bytes(b"\x1b[5~".to_vec()),
        Key::Named(Named::PageDown) => return KeyTranslation::Bytes(b"\x1b[6~".to_vec()),
        Key::Named(Named::F1) => return KeyTranslation::Bytes(b"\x1bOP".to_vec()),
        Key::Named(Named::F2) => return KeyTranslation::Bytes(b"\x1bOQ".to_vec()),
        Key::Named(Named::F3) => return KeyTranslation::Bytes(b"\x1bOR".to_vec()),
        Key::Named(Named::F4) => return KeyTranslation::Bytes(b"\x1bOS".to_vec()),
        Key::Named(Named::F5) => return KeyTranslation::Bytes(b"\x1b[15~".to_vec()),
        Key::Named(Named::F6) => return KeyTranslation::Bytes(b"\x1b[17~".to_vec()),
        Key::Named(Named::F7) => return KeyTranslation::Bytes(b"\x1b[18~".to_vec()),
        Key::Named(Named::F8) => return KeyTranslation::Bytes(b"\x1b[19~".to_vec()),
        Key::Named(Named::F9) => return KeyTranslation::Bytes(b"\x1b[20~".to_vec()),
        Key::Named(Named::F10) => return KeyTranslation::Bytes(b"\x1b[21~".to_vec()),
        Key::Named(Named::F11) => return KeyTranslation::Bytes(b"\x1b[23~".to_vec()),
        Key::Named(Named::F12) => return KeyTranslation::Bytes(b"\x1b[24~".to_vec()),
        _ => {}
    }

    if !modifiers.control() && !modifiers.logo() {
        if let Some(txt) = text {
            if !txt.is_empty() {
                let mut bytes = Vec::new();
                if *modifiers & Modifiers::ALT != Modifiers::empty() {
                    bytes.push(0x1b);
                }
                bytes.extend_from_slice(txt.as_bytes());
                return KeyTranslation::Bytes(bytes);
            }
        }
    }

    KeyTranslation::None
}
