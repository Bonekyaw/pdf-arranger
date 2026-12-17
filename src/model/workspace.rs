use std::collections::BTreeSet;
use std::path::PathBuf;

use uuid::Uuid;

use super::document::SourceRegistry;
use super::page::{LayerPage, LayerPos, Page, Sides, percent_splits};

#[derive(Debug, Clone)]
pub enum Command {
    Insert {
        at: usize,
        pages: Vec<Page>,
    },
    Remove {
        /// Indices in ascending order at the time of removal.
        indices: Vec<usize>,
        pages: Vec<Page>,
    },
    Replace {
        index: usize,
        old: Page,
        new: Vec<Page>,
    },
    Transform {
        indices: Vec<usize>,
        before: Vec<Page>,
        after: Vec<Page>,
    },
    Reorder {
        from: Vec<usize>,
        to: usize,
        pages: Vec<Page>,
    },
    /// Replace the entire page list (e.g. Auto Arrange) — one undo restores the previous document.
    ReplaceAll {
        before: Vec<Page>,
        after: Vec<Page>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteMode {
    Before,
    After,
    Overlay,
    Underlay,
}

#[derive(Debug)]
pub struct Workspace {
    pub sources: SourceRegistry,
    pub pages: Vec<Page>,
    pub selection: BTreeSet<usize>,
    pub clipboard: Vec<Page>,
    pub save_path: Option<PathBuf>,
    pub dirty: bool,
    pub zoom: f32,
    undo_stack: Vec<Command>,
    redo_stack: Vec<Command>,
    anchor: Option<usize>,
}

impl Default for Workspace {
    fn default() -> Self {
        Self::new()
    }
}

impl Workspace {
    pub fn new() -> Self {
        Self {
            sources: SourceRegistry::new(),
            pages: Vec::new(),
            selection: BTreeSet::new(),
            clipboard: Vec::new(),
            save_path: None,
            dirty: false,
            zoom: 1.0,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            anchor: None,
        }
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub fn selected_indices(&self) -> Vec<usize> {
        self.selection.iter().copied().collect()
    }

    pub fn selected_pages(&self) -> Vec<Page> {
        self.selection
            .iter()
            .filter_map(|&i| self.pages.get(i).cloned())
            .collect()
    }

    pub fn clear_selection(&mut self) {
        self.selection.clear();
        self.anchor = None;
    }

    pub fn select_all(&mut self) {
        self.selection = (0..self.pages.len()).collect();
        self.anchor = self.pages.len().checked_sub(1);
    }

    pub fn select_click(&mut self, index: usize, extend: bool, toggle: bool) {
        if index >= self.pages.len() {
            return;
        }
        if toggle {
            if !self.selection.remove(&index) {
                self.selection.insert(index);
            }
            self.anchor = Some(index);
        } else if extend {
            let anchor = self.anchor.unwrap_or(index);
            let (a, b) = if anchor <= index {
                (anchor, index)
            } else {
                (index, anchor)
            };
            self.selection = (a..=b).collect();
        } else {
            self.selection.clear();
            self.selection.insert(index);
            self.anchor = Some(index);
        }
    }

    pub fn append_pages(&mut self, pages: Vec<Page>) {
        if pages.is_empty() {
            return;
        }
        let at = self.pages.len();
        self.apply(Command::Insert { at, pages });
    }

    pub fn copy_selection(&mut self) {
        self.clipboard = self.selected_pages();
        for page in &mut self.clipboard {
            *page = page.duplicate();
        }
    }

    pub fn cut_selection(&mut self) {
        self.copy_selection();
        self.delete_selection();
    }

    pub fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let indices: Vec<usize> = self.selection.iter().copied().collect();
        let pages: Vec<Page> = indices.iter().map(|&i| self.pages[i].clone()).collect();
        self.apply(Command::Remove { indices, pages });
    }

    pub fn duplicate_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let indices: Vec<usize> = self.selection.iter().copied().collect();
        let last = *indices.last().unwrap();
        let pages: Vec<Page> = indices
            .iter()
            .map(|&i| self.pages[i].duplicate())
            .collect();
        self.apply(Command::Insert {
            at: last + 1,
            pages,
        });
    }

    pub fn paste(&mut self, mode: PasteMode) {
        if self.clipboard.is_empty() {
            return;
        }
        match mode {
            PasteMode::Before | PasteMode::After => {
                let pages: Vec<Page> = self.clipboard.iter().map(|p| p.duplicate()).collect();
                let at = if self.selection.is_empty() {
                    if mode == PasteMode::Before {
                        0
                    } else {
                        self.pages.len()
                    }
                } else {
                    let first = *self.selection.iter().next().unwrap();
                    let last = *self.selection.iter().next_back().unwrap();
                    if mode == PasteMode::Before {
                        first
                    } else {
                        last + 1
                    }
                };
                self.apply(Command::Insert { at, pages });
            }
            PasteMode::Overlay | PasteMode::Underlay => {
                if self.selection.is_empty() || self.clipboard.is_empty() {
                    return;
                }
                let laypos = if mode == PasteMode::Overlay {
                    LayerPos::Overlay
                } else {
                    LayerPos::Underlay
                };
                let indices: Vec<usize> = self.selection.iter().copied().collect();
                let before: Vec<Page> = indices.iter().map(|&i| self.pages[i].clone()).collect();
                let layer_src = self.clipboard[0].clone();
                let after: Vec<Page> = before
                    .iter()
                    .map(|p| {
                        let mut np = p.clone();
                        np.layer_pages.push(LayerPage {
                            source_id: layer_src.source_id,
                            page_index: layer_src.page_index,
                            angle: layer_src.angle,
                            scale: layer_src.scale,
                            crop: layer_src.crop,
                            offset: Sides::default(),
                            laypos,
                            size_orig: layer_src.size_orig,
                        });
                        np
                    })
                    .collect();
                self.apply(Command::Transform {
                    indices,
                    before,
                    after,
                });
            }
        }
    }

    pub fn rotate_selection(&mut self, degrees: i32) {
        if self.selection.is_empty() {
            return;
        }
        let indices: Vec<usize> = self.selection.iter().copied().collect();
        let before: Vec<Page> = indices.iter().map(|&i| self.pages[i].clone()).collect();
        let after: Vec<Page> = before
            .iter()
            .map(|p| {
                let mut np = p.clone();
                np.rotate(degrees);
                np
            })
            .collect();
        self.apply(Command::Transform {
            indices,
            before,
            after,
        });
    }

    pub fn split_selection_equal(&mut self, columns: usize, rows: usize) -> bool {
        let columns = columns.max(1);
        let rows = rows.max(1);
        if self.selection.is_empty() {
            return false;
        }
        // Split each selected page from highest index to lowest so indices stay valid.
        let indices: Vec<usize> = self.selection.iter().copied().rev().collect();
        for index in indices {
            let old = self.pages[index].clone();
            // Visual-space grid: columns first along visual X, then rows along visual Y.
            let mut new = Vec::new();
            for col_page in old.split_equal_columns(columns) {
                new.extend(col_page.split_equal_rows(rows));
            }
            self.apply(Command::Replace { index, old, new });
        }
        true
    }

    pub fn split_selection_percents(&mut self, col_percents: &[f32], row_percents: &[f32]) {
        if self.selection.is_empty() {
            return;
        }
        self.split_selection(
            &percent_splits(col_percents),
            &percent_splits(row_percents),
        );
    }

    fn split_selection(&mut self, vcrops: &[(f32, f32)], hcrops: &[(f32, f32)]) {
        if vcrops.is_empty() || hcrops.is_empty() {
            return;
        }
        // Split each selected page from highest index to lowest so indices stay valid.
        let indices: Vec<usize> = self.selection.iter().copied().rev().collect();
        for index in indices {
            let old = self.pages[index].clone();
            let new = old.split(vcrops, hcrops);
            self.apply(Command::Replace { index, old, new });
        }
    }

    pub fn crop_selection(&mut self, crop: Sides) {
        if self.selection.is_empty() {
            return;
        }
        let indices: Vec<usize> = self.selection.iter().copied().collect();
        let before: Vec<Page> = indices.iter().map(|&i| self.pages[i].clone()).collect();
        let after: Vec<Page> = before
            .iter()
            .map(|p| {
                let mut np = p.clone();
                np.crop = crop;
                np
            })
            .collect();
        self.apply(Command::Transform {
            indices,
            before,
            after,
        });
    }

    pub fn hide_selection(&mut self, hide: Sides) {
        if self.selection.is_empty() {
            return;
        }
        let indices: Vec<usize> = self.selection.iter().copied().collect();
        let before: Vec<Page> = indices.iter().map(|&i| self.pages[i].clone()).collect();
        let after: Vec<Page> = before
            .iter()
            .map(|p| {
                let mut np = p.clone();
                np.hide = hide;
                np
            })
            .collect();
        self.apply(Command::Transform {
            indices,
            before,
            after,
        });
    }

    pub fn scale_selection(&mut self, scale: f32) {
        if self.selection.is_empty() || scale <= 0.0 {
            return;
        }
        let indices: Vec<usize> = self.selection.iter().copied().collect();
        let before: Vec<Page> = indices.iter().map(|&i| self.pages[i].clone()).collect();
        let after: Vec<Page> = before
            .iter()
            .map(|p| {
                let mut np = p.clone();
                np.scale = scale;
                np
            })
            .collect();
        self.apply(Command::Transform {
            indices,
            before,
            after,
        });
    }

    pub fn reverse_order(&mut self) {
        if self.pages.len() < 2 {
            return;
        }
        let indices: Vec<usize> = (0..self.pages.len()).collect();
        let before = self.pages.clone();
        let mut after = before.clone();
        after.reverse();
        self.apply(Command::Transform {
            indices,
            before,
            after,
        });
    }

    pub fn swap_odd_even(&mut self) {
        if self.pages.len() < 2 {
            return;
        }
        let indices: Vec<usize> = (0..self.pages.len()).collect();
        let before = self.pages.clone();
        let mut after = before.clone();
        for i in (0..after.len().saturating_sub(1)).step_by(2) {
            after.swap(i, i + 1);
        }
        self.apply(Command::Transform {
            indices,
            before,
            after,
        });
    }

    pub fn add_blank_pages(&mut self, count: usize, size: super::page::Dims) {
        if count == 0 {
            return;
        }
        // Blank pages need a blank source; caller should provide via import.
        // Placeholder: create pages referencing a nil source — actual blank PDF
        // is created in pdf::import::blank_page_source.
        let _ = (count, size);
    }

    pub fn insert_blank_pages(&mut self, pages: Vec<Page>) {
        if pages.is_empty() {
            return;
        }
        let at = self
            .selection
            .iter()
            .next_back()
            .map(|i| i + 1)
            .unwrap_or(self.pages.len());
        self.apply(Command::Insert { at, pages });
    }

    pub fn move_selection_to(&mut self, to: usize) {
        if self.selection.is_empty() {
            return;
        }
        let from: Vec<usize> = self.selection.iter().copied().collect();
        let pages: Vec<Page> = from.iter().map(|&i| self.pages[i].clone()).collect();
        self.apply(Command::Reorder { from, to, pages });
    }

    /// Replace all pages in one undoable step (Auto Arrange).
    pub fn replace_all_pages(&mut self, after: Vec<Page>) {
        let before = self.pages.clone();
        if before.is_empty() && after.is_empty() {
            return;
        }
        self.apply(Command::ReplaceAll { before, after });
    }

    /// After a successful Save, reload from freshly imported pages/sources so
    /// later edits build on the file that was written (not temp AA merges).
    /// Clears undo/redo because prior commands reference dropped sources.
    pub fn rebase_after_save(
        &mut self,
        pages: Vec<Page>,
        sources: SourceRegistry,
        save_path: PathBuf,
    ) {
        self.sources = sources;
        self.pages = pages;
        self.save_path = Some(save_path);
        self.dirty = false;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.clear_selection();
        self.clipboard.clear();
    }

    /// Update the visible page list without touching undo (live Auto Arrange preview).
    pub fn set_pages_preview(&mut self, pages: Vec<Page>) {
        self.pages = pages;
        self.clear_selection();
        self.dirty = true;
    }

    /// Commit the current page list as a single undoable ReplaceAll from `before`.
    pub fn commit_replace_all(&mut self, before: Vec<Page>) {
        let after = self.pages.clone();
        if before.is_empty() && after.is_empty() {
            return;
        }
        self.undo_stack.push(Command::ReplaceAll { before, after });
        self.redo_stack.clear();
        self.dirty = true;
        self.clear_selection();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(cmd) = self.undo_stack.pop() {
            self.revert_command(&cmd);
            self.redo_stack.push(cmd);
            self.dirty = true;
        }
    }

    pub fn redo(&mut self) {
        if let Some(cmd) = self.redo_stack.pop() {
            self.execute_command(&cmd);
            self.undo_stack.push(cmd);
            self.dirty = true;
        }
    }

    fn apply(&mut self, cmd: Command) {
        self.execute_command(&cmd);
        self.undo_stack.push(cmd);
        self.redo_stack.clear();
        self.dirty = true;
    }

    fn execute_command(&mut self, cmd: &Command) {
        match cmd {
            Command::Insert { at, pages } => {
                let at = (*at).min(self.pages.len());
                for (offset, page) in pages.iter().enumerate() {
                    self.pages.insert(at + offset, page.clone());
                }
                self.selection = (at..at + pages.len()).collect();
                self.anchor = self.selection.iter().next_back().copied();
            }
            Command::Remove { indices, .. } => {
                for &i in indices.iter().rev() {
                    if i < self.pages.len() {
                        self.pages.remove(i);
                    }
                }
                self.clear_selection();
            }
            Command::Replace { index, new, .. } => {
                if *index < self.pages.len() {
                    self.pages.remove(*index);
                    for (offset, page) in new.iter().enumerate() {
                        self.pages.insert(index + offset, page.clone());
                    }
                    self.selection = (*index..*index + new.len()).collect();
                    self.anchor = self.selection.iter().next_back().copied();
                }
            }
            Command::Transform {
                indices, after, ..
            } => {
                for (slot, page) in indices.iter().zip(after.iter()) {
                    if *slot < self.pages.len() {
                        self.pages[*slot] = page.clone();
                    }
                }
            }
            Command::Reorder { from, to, pages } => {
                let mut remaining = Vec::new();
                let remove_set: BTreeSet<usize> = from.iter().copied().collect();
                for (i, page) in self.pages.iter().enumerate() {
                    if !remove_set.contains(&i) {
                        remaining.push(page.clone());
                    }
                }
                let mut insert_at = *to;
                // Adjust insert position for removed indices before `to`.
                let removed_before = from.iter().filter(|&&i| i < *to).count();
                insert_at = insert_at.saturating_sub(removed_before);
                insert_at = insert_at.min(remaining.len());
                for (offset, page) in pages.iter().enumerate() {
                    remaining.insert(insert_at + offset, page.clone());
                }
                self.pages = remaining;
                self.selection = (insert_at..insert_at + pages.len()).collect();
                self.anchor = self.selection.iter().next_back().copied();
            }
            Command::ReplaceAll { after, .. } => {
                self.pages = after.clone();
                self.clear_selection();
            }
        }
    }

    fn revert_command(&mut self, cmd: &Command) {
        match cmd {
            Command::Insert { at, pages } => {
                for _ in 0..pages.len() {
                    if *at < self.pages.len() {
                        self.pages.remove(*at);
                    }
                }
                self.clear_selection();
            }
            Command::Remove { indices, pages } => {
                for (&i, page) in indices.iter().zip(pages.iter()) {
                    let i = i.min(self.pages.len());
                    self.pages.insert(i, page.clone());
                }
                self.selection = indices.iter().copied().collect();
            }
            Command::Replace { index, old, new } => {
                for _ in 0..new.len() {
                    if *index < self.pages.len() {
                        self.pages.remove(*index);
                    }
                }
                if *index <= self.pages.len() {
                    self.pages.insert(*index, old.clone());
                }
                self.selection = BTreeSet::from([*index]);
            }
            Command::Transform {
                indices, before, ..
            } => {
                for (slot, page) in indices.iter().zip(before.iter()) {
                    if *slot < self.pages.len() {
                        self.pages[*slot] = page.clone();
                    }
                }
            }
            Command::Reorder { .. } => {
                // Re-apply inverse by using stored from/pages is lossy for full history;
                // redo stack holds the forward command; for undo we rebuild from before state
                // by re-inserting at original indices. Simplified: treat as transform via
                // storing isn't enough. Re-execute by removing current selection and
                // restoring pages at original `from` positions.
                // Fall back: pop pages at current selection and insert at original indices.
                if let Command::Reorder { from, pages, .. } = cmd {
                    // Remove the moved block (currently contiguous after last execute).
                    // Find pages by id.
                    let ids: BTreeSet<Uuid> = pages.iter().map(|p| p.id).collect();
                    self.pages.retain(|p| !ids.contains(&p.id));
                    for (&i, page) in from.iter().zip(pages.iter()) {
                        let i = i.min(self.pages.len());
                        self.pages.insert(i, page.clone());
                    }
                    self.selection = from.iter().copied().collect();
                }
            }
            Command::ReplaceAll { before, .. } => {
                self.pages = before.clone();
                self.clear_selection();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::page::Dims;

    fn sample_pages(n: u32) -> Vec<Page> {
        let sid = Uuid::new_v4();
        (1..=n)
            .map(|i| Page::new(sid, i, Dims::new(100.0, 100.0), format!("p{i}")))
            .collect()
    }

    #[test]
    fn cut_paste_after() {
        let mut ws = Workspace::new();
        ws.append_pages(sample_pages(3));
        ws.selection = BTreeSet::from([0]);
        ws.cut_selection();
        assert_eq!(ws.pages.len(), 2);
        ws.selection = BTreeSet::from([1]);
        ws.paste(PasteMode::After);
        assert_eq!(ws.pages.len(), 3);
        assert_eq!(ws.pages[2].page_index, 1);
    }

    #[test]
    fn undo_insert() {
        let mut ws = Workspace::new();
        ws.append_pages(sample_pages(2));
        assert_eq!(ws.pages.len(), 2);
        ws.undo();
        assert!(ws.pages.is_empty());
        ws.redo();
        assert_eq!(ws.pages.len(), 2);
    }

    #[test]
    fn undo_replace_all() {
        let mut ws = Workspace::new();
        ws.append_pages(sample_pages(3));
        let replacement = sample_pages(2);
        let first = replacement[0].page_index;
        ws.replace_all_pages(replacement);
        assert_eq!(ws.pages.len(), 2);
        assert_eq!(ws.pages[0].page_index, first);
        ws.undo();
        assert_eq!(ws.pages.len(), 3);
        ws.redo();
        assert_eq!(ws.pages.len(), 2);
    }
}
