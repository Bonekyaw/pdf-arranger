//! Helpers for building split grids and merge layouts.

pub use crate::model::page::{equal_splits, percent_splits};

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
        Self {
            columns: 1,
            rows: 1,
            margin_pt: 0.0,
            horizontal_order: true,
        }
    }
}
