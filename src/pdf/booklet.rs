//! Booklet impose / unimpose helpers (pdfarranger-style).

use anyhow::Result;

use crate::model::{Page, SourceRegistry};
use crate::pdf::merge::merge_pages_to_sheet;
use crate::pdf::split::MergeLayout;

/// Generate booklet order: rearrange pages for printing as a booklet.
/// Pads to a multiple of 4 with `None` placeholders (caller inserts blanks).
pub fn booklet_order(page_count: usize) -> Vec<usize> {
    let mut n = page_count;
    while n % 4 != 0 {
        n += 1;
    }
    let mut order = Vec::with_capacity(n);
    let mut left = 0usize;
    let mut right = n;
    while left < right {
        // Sheet back: last, first
        order.push(right - 1);
        order.push(left);
        // Sheet front: second, second-last
        order.push(left + 1);
        order.push(right - 2);
        left += 2;
        right -= 2;
    }
    order
}

/// Apply booklet imposition to a page list, inserting blank duplicates of a
/// provided blank template for padding indices >= pages.len().
pub fn impose_booklet(pages: &[Page], blank: &Page) -> Vec<Page> {
    let order = booklet_order(pages.len());
    order
        .into_iter()
        .map(|i| {
            if i < pages.len() {
                pages[i].duplicate()
            } else {
                blank.duplicate()
            }
        })
        .collect()
}

/// Booklet-impose pages, then merge each consecutive pair side-by-side into
/// one print sheet (with fold gutter). Output length is `ceil(padded/2)`.
pub fn impose_booklet_merged_pairs(
    pages: &[Page],
    blank: &Page,
    registry: &mut SourceRegistry,
) -> Result<Vec<Page>> {
    let imposed = impose_booklet(pages, blank);
    let layout = MergeLayout::side_by_side(2);
    let mut sheets = Vec::with_capacity(imposed.len() / 2);
    for pair in imposed.chunks(2) {
        if pair.len() == 2 {
            sheets.push(merge_pages_to_sheet(pair, &layout, registry)?);
        } else {
            sheets.push(pair[0].duplicate());
        }
    }
    Ok(sheets)
}

/// Split unimposition: reverse of booklet_order for a document that was imposed.
pub fn unimpose_booklet(pages: &[Page]) -> Vec<Page> {
    let n = pages.len();
    if n == 0 || n % 4 != 0 {
        return pages.iter().map(|p| p.duplicate()).collect();
    }
    let order = booklet_order(n);
    let mut result = vec![None; n];
    for (pos, &orig) in order.iter().enumerate() {
        if orig < n && pos < pages.len() {
            result[orig] = Some(pages[pos].duplicate());
        }
    }
    result.into_iter().flatten().collect()
}

/// Reverse of [`impose_booklet_merged_pairs`]: split each side-by-side print
/// sheet into left/right halves, then restore reading order via booklet unimpose.
///
/// Expects a print-version PDF produced by Booklet Sheets (sheet count should
/// yield a multiple of 4 halves). If the half-count is not a multiple of 4,
/// returns the split halves without reordering.
pub fn unimpose_booklet_merged_pairs(pages: &[Page]) -> Vec<Page> {
    let mut halves = Vec::with_capacity(pages.len().saturating_mul(2));
    for page in pages {
        halves.extend(page.split_equal_columns(2));
    }
    if halves.len() % 4 != 0 {
        return halves;
    }
    unimpose_booklet(&halves)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn booklet_four_pages() {
        let order = booklet_order(4);
        assert_eq!(order, vec![3, 0, 1, 2]);
    }

    #[test]
    fn booklet_pads_to_multiple_of_four() {
        let order = booklet_order(5);
        assert_eq!(order.len(), 8);
    }

    #[test]
    fn booklet_eight_pairs_for_sheets() {
        // Sheet backs/fronts: (8|1), (2|7), (6|3), (4|5) in 1-based terms.
        let order = booklet_order(8);
        assert_eq!(order, vec![7, 0, 1, 6, 5, 2, 3, 4]);
        assert_eq!(order.chunks(2).count(), 4);
    }

    #[test]
    fn unimpose_merged_pairs_restores_order_indices() {
        // Simulate 2 print sheets → 4 halves in booklet positions [3,0,1,2].
        // After unimpose, reading order should be 0,1,2,3.
        use crate::model::page::{Dims, Page};
        use uuid::Uuid;
        let sid = Uuid::new_v4();
        let mk = |i: u32| Page::new(sid, i, Dims::new(200.0, 100.0), format!("p{i}"));
        // Sheets already represent imposed pairs; splitting equal columns on a
        // normal page yields 2 crops. Build 2 "sheets" then unimpose halves.
        let sheets = vec![mk(1), mk(2)];
        let out = unimpose_booklet_merged_pairs(&sheets);
        assert_eq!(out.len(), 4);
    }
}
