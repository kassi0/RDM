use futures::stream;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Once, OnceLock};
use tokio::sync::broadcast;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ShowWindow,
    HideWindow,
    LockVault,
    Quit,
}

static TRAY_SENDER: OnceLock<broadcast::Sender<TrayAction>> = OnceLock::new();
static HANDLERS_INIT: Once = Once::new();
static TRAY_ACTIVE: AtomicBool = AtomicBool::new(false);

thread_local! {
    static TRAY_ICON: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
}

fn tray_sender() -> &'static broadcast::Sender<TrayAction> {
    TRAY_SENDER.get_or_init(|| {
        let (tx, _) = broadcast::channel(32);
        tx
    })
}

fn register_handlers_once() {
    HANDLERS_INIT.call_once(|| {
        let menu_tx = tray_sender().clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let action = match event.id.as_ref() {
                "show" => Some(TrayAction::ShowWindow),
                "hide" => Some(TrayAction::HideWindow),
                "lock" => Some(TrayAction::LockVault),
                "quit" => Some(TrayAction::Quit),
                _ => None,
            };
            if let Some(act) = action {
                let _ = menu_tx.send(act);
            }
        })));

        let click_tx = tray_sender().clone();
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
            | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => {
                let _ = click_tx.send(TrayAction::ShowWindow);
            }
            _ => {}
        }));
    });
}

fn build_tray_icon() -> anyhow::Result<TrayIcon> {
    let menu = Menu::new();
    let show_item = MenuItem::with_id("show", "Abrir Remote Access Manager", true, None);
    let hide_item = MenuItem::with_id("hide", "Minimizar para a Bandeja", true, None);
    let sep1 = PredefinedMenuItem::separator();
    let lock_item = MenuItem::with_id("lock", "Bloquear Cofre", true, None);
    let sep2 = PredefinedMenuItem::separator();
    let quit_item = MenuItem::with_id("quit", "Sair", true, None);

    menu.append(&show_item)?;
    menu.append(&hide_item)?;
    menu.append(&sep1)?;
    menu.append(&lock_item)?;
    menu.append(&sep2)?;
    menu.append(&quit_item)?;

    let mut builder = TrayIconBuilder::new()
        .with_tooltip("Remote Access Manager")
        .with_title("Remote Access Manager")
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false);

    if let Some(rgba) = crate::icon::cached_rgba_64() {
        if let Ok(icon) = tray_icon::Icon::from_rgba(rgba.to_vec(), 64, 64) {
            builder = builder.with_icon(icon);
        }
    }

    Ok(builder.build()?)
}

pub fn set_tray_enabled(enabled: bool) -> bool {
    register_handlers_once();

    TRAY_ICON.with(|slot| {
        let mut guard = slot.borrow_mut();
        if !enabled {
            if let Some(ref tray) = *guard {
                let _ = tray.set_visible(false);
            }
            *guard = None;
            TRAY_ACTIVE.store(false, Ordering::Relaxed);
            return false;
        }

        if let Some(ref tray) = *guard {
            let _ = tray.set_visible(true);
            TRAY_ACTIVE.store(true, Ordering::Relaxed);
            return true;
        }

        match build_tray_icon() {
            Ok(tray) => {
                *guard = Some(tray);
                TRAY_ACTIVE.store(true, Ordering::Relaxed);
                true
            }
            Err(err) => {
                tracing::warn!("Systray indisponível neste ambiente: {err}");
                TRAY_ACTIVE.store(false, Ordering::Relaxed);
                false
            }
        }
    })
}

pub fn is_tray_active() -> bool {
    TRAY_ACTIVE.load(Ordering::Relaxed)
}

pub fn subscription() -> iced::Subscription<TrayAction> {
    iced::Subscription::run(event_stream)
}

fn event_stream() -> impl futures::Stream<Item = TrayAction> {
    let rx = tray_sender().subscribe();
    stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(action) => return Some((action, rx)),
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    })
}
