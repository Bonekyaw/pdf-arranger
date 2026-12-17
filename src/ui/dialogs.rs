//! Simple in-app modal dialog state for split / crop / merge / guide / auto-arrange.

use crate::model::Sides;
use crate::pdf::MergeOrientation;
use crate::ui::auto_arrange::AutoArrangeUi;

#[derive(Debug, Clone)]
pub enum Dialog {
    Split {
        columns: usize,
        rows: usize,
        col_percents: Vec<f32>,
        row_percents: Vec<f32>,
        equal: bool,
    },
    Crop {
        /// Percent strings shown in the Left / Right / Top / Bottom fields (0–49).
        left: String,
        right: String,
        top: String,
        bottom: String,
        focused: CropField,
        mode: CropMode,
    },
    Merge {
        orientation: MergeOrientation,
    },
    Scale {
        percent: f32,
    },
    Message {
        title: String,
        body: String,
    },
    /// Scrollable Burmese guide for toolbar buttons.
    Guide,
    AutoArrange(AutoArrangeUi),
    /// Choose High vs Compact before Save As file picker.
    ExportQuality,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CropMode {
    Crop,
    Hide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CropField {
    Left,
    Right,
    Top,
    Bottom,
}

impl CropField {
    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Top => "Top",
            Self::Bottom => "Bottom",
        }
    }
}

impl Dialog {
    pub fn split_equal() -> Self {
        Self::Split {
            columns: 2,
            rows: 1,
            col_percents: vec![50.0, 50.0],
            row_percents: vec![100.0],
            equal: true,
        }
    }

    pub fn crop() -> Self {
        Self::Crop {
            left: "0".into(),
            right: "0".into(),
            top: "0".into(),
            bottom: "0".into(),
            focused: CropField::Left,
            mode: CropMode::Crop,
        }
    }

    pub fn hide() -> Self {
        Self::Crop {
            left: "0".into(),
            right: "0".into(),
            top: "0".into(),
            bottom: "0".into(),
            focused: CropField::Left,
            mode: CropMode::Hide,
        }
    }

    pub fn merge() -> Self {
        Self::Merge {
            orientation: MergeOrientation::SideBySide,
        }
    }

    pub fn scale() -> Self {
        Self::Scale { percent: 100.0 }
    }

    pub fn guide() -> Self {
        Self::Guide
    }

    pub fn auto_arrange() -> Self {
        Self::AutoArrange(AutoArrangeUi::new())
    }

    pub fn export_quality() -> Self {
        Self::ExportQuality
    }

    /// Parse crop/hide percent fields into fractional [`Sides`] (0.0–0.49 each).
    pub fn crop_sides(left: &str, right: &str, top: &str, bottom: &str) -> Sides {
        Sides::new(
            Self::parse_pct(left),
            Self::parse_pct(right),
            Self::parse_pct(top),
            Self::parse_pct(bottom),
        )
    }

    fn parse_pct(raw: &str) -> f32 {
        let cleaned: String = raw
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        let v: f32 = cleaned.parse().unwrap_or(0.0);
        (v / 100.0).clamp(0.0, 0.49)
    }
}
