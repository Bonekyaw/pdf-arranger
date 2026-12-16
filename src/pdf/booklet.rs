//! Booklet impose / unimpose helpers (pdfarranger-style).

use crate::model::Page;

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
}
