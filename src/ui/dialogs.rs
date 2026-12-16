//! Simple in-app modal dialog state for split / crop / merge / guide / auto-arrange.

use crate::model::Sides;
use crate::pdf::MergeLayout;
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
        sides: Sides,
        mode: CropMode,
    },
    Merge {
        layout: MergeLayout,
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
            sides: Sides::default(),
            mode: CropMode::Crop,
        }
    }

    pub fn hide() -> Self {
        Self::Crop {
            sides: Sides::default(),
            mode: CropMode::Hide,
        }
    }

    pub fn merge() -> Self {
        Self::Merge {
            layout: MergeLayout {
                columns: 2,
                rows: 1,
                margin_pt: 0.0,
                horizontal_order: true,
            },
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
}
