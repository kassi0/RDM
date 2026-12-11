#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod cloud;
mod config;
mod crypto;
mod import;
mod model;
mod protocols;
mod theme;
mod ui;

use app::App;

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    iced::application(App::boot, App::update, App::view)
        .title(App::title)
        .theme(App::theme)
        .subscription(App::subscription)
        .window_size((1320.0, 820.0))
        .run()
}
