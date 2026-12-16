use gpui::rgb;

pub const BG: u32 = 0x1e1e2e;
pub const SURFACE: u32 = 0x313244;
pub const SURFACE_HOVER: u32 = 0x45475a;
pub const BORDER: u32 = 0x45475a;
pub const TEXT: u32 = 0xcdd6f4;
pub const TEXT_DIM: u32 = 0x6c7086;
pub const ACCENT: u32 = 0x89b4fa;
pub const SELECT: u32 = 0x89b4fa;
pub const DANGER: u32 = 0xf38ba8;
pub const PAGE_BG: u32 = 0xffffff;

pub fn bg() -> gpui::Rgba {
    rgb(BG)
}
pub fn surface() -> gpui::Rgba {
    rgb(SURFACE)
}
pub fn surface_hover() -> gpui::Rgba {
    rgb(SURFACE_HOVER)
}
pub fn text() -> gpui::Rgba {
    rgb(TEXT)
}
pub fn text_dim() -> gpui::Rgba {
    rgb(TEXT_DIM)
}
pub fn accent() -> gpui::Rgba {
    rgb(ACCENT)
}
