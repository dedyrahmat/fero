use gpui::{AssetSource, Rgba, SharedString, Styled, Svg, px, svg};
use std::borrow::Cow;

pub struct Icons;

pub const BRAND: &str = "brand/fero.svg";
pub const BRAND_SVG: &str =
    include_str!("../design/brand/svg/magnet/colors/fero-magnet-harbor-current.svg");

macro_rules! solar_icons {
    ($($name:literal),+ $(,)?) => {
        impl AssetSource for Icons {
            fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
                let bytes: &[u8] = match path {
                    BRAND => include_bytes!("../design/brand/fero-mark.svg"),
                    $($name => include_bytes!(concat!("../design/icons/", $name, ".svg")),)+
                    _ => return Ok(None),
                };
                Ok(Some(Cow::Borrowed(bytes)))
            }

            fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
                Ok(if path.is_empty() {
                    vec![BRAND.into(), $($name.into()),+]
                } else {
                    Vec::new()
                })
            }
        }
    };
}

solar_icons!(
    "add",
    "alt-arrow-down",
    "arrow-down",
    "arrow-left",
    "arrow-up",
    "calendar",
    "check",
    "clock-circle",
    "close",
    "danger-circle",
    "document",
    "download-minimalistic",
    "folder-open",
    "global",
    "import",
    "list",
    "list-minus",
    "magnet",
    "magnifier",
    "monitor",
    "palette",
    "panel-left-close",
    "panel-left-open",
    "pause",
    "play",
    "refresh",
    "rss",
    "server",
    "settings",
    "shield-check",
    "stop",
    "trash-bin-2",
    "tuning-2",
    "wi-fi-router",
);

pub fn icon(name: &'static str, color: Rgba, size: f32) -> Svg {
    svg()
        .path(name)
        .size(px(size))
        .flex_none()
        .text_color(color)
}
