use gpui::rgb;

/// Cool slate shell with a teal accent (keeps the existing dark desktop look,
/// but reads cleaner than the previous purple-gray palette).
pub const BG: u32 = 0x0f1419;
pub const BG_ELEVATED: u32 = 0x151b23;
pub const SURFACE: u32 = 0x1c2430;
pub const SURFACE_HOVER: u32 = 0x263041;
pub const SURFACE_ACTIVE: u32 = 0x2e3a4d;
pub const BORDER: u32 = 0x2a3544;
pub const BORDER_STRONG: u32 = 0x3d4d63;
pub const TEXT: u32 = 0xe8eef6;
pub const TEXT_DIM: u32 = 0x8b9bb0;
pub const ACCENT: u32 = 0x3dbaa0;
pub const ACCENT_MUTED: u32 = 0x2a7f6d;
pub const SELECT: u32 = 0x3dbaa0;
pub const DANGER: u32 = 0xe86a7a;
pub const PAGE_BG: u32 = 0xffffff;
pub const OVERLAY: u32 = 0x05080c;

pub fn bg() -> gpui::Rgba {
    rgb(BG)
}
pub fn bg_elevated() -> gpui::Rgba {
    rgb(BG_ELEVATED)
}
pub fn surface() -> gpui::Rgba {
    rgb(SURFACE)
}
pub fn surface_hover() -> gpui::Rgba {
    rgb(SURFACE_HOVER)
}
pub fn surface_active() -> gpui::Rgba {
    rgb(SURFACE_ACTIVE)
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
pub fn accent_muted() -> gpui::Rgba {
    rgb(ACCENT_MUTED)
}
pub fn border() -> gpui::Rgba {
    rgb(BORDER)
}
pub fn border_strong() -> gpui::Rgba {
    rgb(BORDER_STRONG)
}
pub fn overlay() -> gpui::Rgba {
    rgb(OVERLAY).opacity(0.62)
}
pub fn on_accent() -> gpui::Rgba {
    rgb(0x06241c)
}
