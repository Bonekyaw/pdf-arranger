//! Helpers for building split grids and merge layouts.

pub use crate::model::page::{equal_splits, percent_splits};

/// Merge selected pages into a single sheet (N columns × M rows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeOrientation {
    /// Left-to-right (one row).
    SideBySide,
    /// Top-to-bottom (one column).
    Stacked,
}

impl MergeOrientation {
    pub fn label(self) -> &'static str {
        match self {
            Self::SideBySide => "Side by side",
            Self::Stacked => "One above the other",
        }
    }
}

/// Merge selected pages into a single sheet (N columns × M rows).
#[derive(Debug, Clone)]
pub struct MergeLayout {
    pub columns: usize,
    pub rows: usize,
    pub margin_pt: f32,
    pub horizontal_order: bool,
}

impl Default for MergeLayout {
    fn default() -> Self {
        Self::side_by_side(2)
    }
}

impl MergeLayout {
    pub fn side_by_side(page_count: usize) -> Self {
        let n = page_count.max(2);
        Self {
            columns: n,
            rows: 1,
            // ~0.7" fold gutter between pages (used for layout metadata / UI).
            margin_pt: 50.0,
            horizontal_order: true,
        }
    }

    pub fn stacked(page_count: usize) -> Self {
        let n = page_count.max(2);
        Self {
            columns: 1,
            rows: n,
            margin_pt: 8.0,
            horizontal_order: true,
        }
    }

    pub fn from_orientation(orientation: MergeOrientation, page_count: usize) -> Self {
        match orientation {
            MergeOrientation::SideBySide => Self::side_by_side(page_count),
            MergeOrientation::Stacked => Self::stacked(page_count),
        }
    }
}
