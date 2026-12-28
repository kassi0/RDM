#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod cloud;
mod config;
mod crypto;
mod icon;
mod import;
mod model;
mod protocols;
mod single_instance;
mod theme;
mod tray;
mod ui;
mod updater;

use app::App;

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    updater::cleanup_stale_files();

    match single_instance::acquire() {
        Ok(Some(guard)) => single_instance::hold_global(guard),
        Ok(None) => {
            tracing::warn!("Já existe uma instância do Remote Access Manager em execução.");
            single_instance::notify_already_running();
            return Ok(());
        }
        Err(err) => {
            tracing::warn!("Falha ao inicializar trava de instância única: {err}");
        }
    }

    let result = iced::daemon(App::boot, App::update, App::view_window)
        .title(App::window_title)
        .theme(App::window_theme)
        .subscription(App::subscription)
        .run();

    single_instance::release_global();
    result
}
