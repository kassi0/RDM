use iced::widget::svg;
use std::sync::OnceLock;

pub const APP_ICON_SVG: &[u8] = include_bytes!("../packaging/assets/remote-access-manager.svg");
#[cfg(target_os = "linux")]
pub const APP_ID: &str = "remote-access-manager";

static ICON_64_RGBA: OnceLock<Option<Vec<u8>>> = OnceLock::new();

pub fn svg_handle() -> svg::Handle {
    svg::Handle::from_memory(APP_ICON_SVG)
}

pub fn app_logo(size: f32) -> svg::Svg<'static> {
    svg(svg_handle()).width(size).height(size)
}

pub fn rasterize_rgba(size: u32) -> Option<Vec<u8>> {
    if size == 0 {
        return None;
    }
    let tree =
        resvg::usvg::Tree::from_data(APP_ICON_SVG, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size)?;
    let tree_size = tree.size();
    if tree_size.width() <= 0.0 || tree_size.height() <= 0.0 {
        return None;
    }
    let sx = size as f32 / tree_size.width();
    let sy = size as f32 / tree_size.height();
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(sx, sy),
        &mut pixmap.as_mut(),
    );

    let mut rgba = Vec::with_capacity((size as usize) * (size as usize) * 4);
    for px in pixmap.pixels() {
        let u = px.demultiply();
        rgba.extend_from_slice(&[u.red(), u.green(), u.blue(), u.alpha()]);
    }
    Some(rgba)
}

pub fn cached_rgba_64() -> Option<&'static [u8]> {
    ICON_64_RGBA
        .get_or_init(|| rasterize_rgba(64))
        .as_deref()
}

pub fn window_icon() -> Option<iced::window::Icon> {
    let rgba = cached_rgba_64()?.to_vec();
    iced::window::icon::from_rgba(rgba, 64, 64).ok()
}

pub fn main_window_settings() -> iced::window::Settings {
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut settings = iced::window::Settings {
        size: iced::Size::new(1320.0, 820.0),
        position: iced::window::Position::Centered,
        min_size: Some(iced::Size::new(900.0, 580.0)),
        exit_on_close_request: false,
        icon: window_icon(),
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    {
        settings.platform_specific.application_id = APP_ID.to_string();
    }
    settings
}

pub fn detached_window_settings(width: f32, height: f32) -> iced::window::Settings {
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut settings = iced::window::Settings {
        size: iced::Size::new(width.max(760.0), height.max(500.0)),
        position: iced::window::Position::Default,
        min_size: Some(iced::Size::new(640.0, 420.0)),
        exit_on_close_request: false,
        icon: window_icon(),
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    {
        settings.platform_specific.application_id = APP_ID.to_string();
    }
    settings
}

#[cfg(test)]
pub fn write_packaging_assets(assets_dir: &std::path::Path) -> anyhow::Result<()> {
    use image::codecs::ico::{IcoEncoder, IcoFrame};
    use image::codecs::png::PngEncoder;
    use image::{ExtendedColorType, ImageEncoder};
    use std::fs;

    fs::create_dir_all(assets_dir)?;

    for size in [48u32, 128, 256] {
        let rgba = rasterize_rgba(size)
            .ok_or_else(|| anyhow::anyhow!("Falha ao rasterizar SVG em {size}px"))?;
        let path = assets_dir.join(format!("remote-access-manager-{size}.png"));
        let mut out = fs::File::create(path)?;
        PngEncoder::new(&mut out).write_image(&rgba, size, size, ExtendedColorType::Rgba8)?;
    }

    let mut frames = Vec::new();
    for size in [16u32, 32, 48, 64, 128, 256] {
        let rgba = rasterize_rgba(size)
            .ok_or_else(|| anyhow::anyhow!("Falha ao rasterizar SVG para ICO em {size}px"))?;
        frames.push(IcoFrame::as_png(
            &rgba,
            size,
            size,
            ExtendedColorType::Rgba8,
        )?);
    }
    let ico_path = assets_dir.join("remote-access-manager.ico");
    let mut ico_file = fs::File::create(ico_path)?;
    IcoEncoder::new(&mut ico_file).encode_images(&frames)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rasterizes_svg_icon_cleanly() {
        let rgba = rasterize_rgba(64).expect("64x64 RGBA");
        assert_eq!(rgba.len(), 64 * 64 * 4);
        let center = (32 * 64 + 32) * 4;
        assert!(rgba[center + 3] > 0);
        assert!(window_icon().is_some());
    }

    #[test]
    #[ignore = "Helper manual para gerar PNG/ICO em packaging/assets a partir do SVG"]
    fn generate_static_packaging_icons() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging/assets");
        write_packaging_assets(&dir).unwrap();
    }
}
