use uuid::Uuid;

/// Fractional margins relative to page size (0.0–1.0). Matches pdfarranger `Sides`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sides {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

impl Default for Sides {
    fn default() -> Self {
        Self {
            left: 0.0,
            right: 0.0,
            top: 0.0,
            bottom: 0.0,
        }
    }
}

impl Sides {
    pub fn new(left: f32, right: f32, top: f32, bottom: f32) -> Self {
        Self {
            left,
            right,
            top,
            bottom,
        }
    }

    pub fn is_zero(&self) -> bool {
        self.left == 0.0 && self.right == 0.0 && self.top == 0.0 && self.bottom == 0.0
    }

    /// Rotate 90° counter-clockwise `times` times (pdfarranger semantics).
    pub fn rotated(&self, times: i32) -> Self {
        let times = times.rem_euclid(4);
        let mut s = *self;
        for _ in 0..times {
            s = Sides {
                left: s.top,
                right: s.bottom,
                top: s.right,
                bottom: s.left,
            };
        }
        s
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dims {
    pub width: f32,
    pub height: f32,
}

impl Dims {
    pub fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }

    pub fn flipped(self) -> Self {
        Self {
            width: self.height,
            height: self.width,
        }
    }

    pub fn scaled(self, scale: f32) -> Self {
        Self {
            width: self.width * scale,
            height: self.height * scale,
        }
    }

    pub fn cropped(self, crop: Sides) -> Self {
        Self {
            width: self.width * (1.0 - crop.left - crop.right),
            height: self.height * (1.0 - crop.top - crop.bottom),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerPos {
    Overlay,
    Underlay,
}

#[derive(Debug, Clone)]
pub struct LayerPage {
    pub source_id: Uuid,
    pub page_index: u32,
    pub angle: i32,
    pub scale: f32,
    pub crop: Sides,
    pub offset: Sides,
    pub laypos: LayerPos,
    pub size_orig: Dims,
}

/// One virtual page in the workspace (pdfarranger `Page`).
#[derive(Debug, Clone)]
pub struct Page {
    pub id: Uuid,
    pub source_id: Uuid,
    /// 1-based page index in the source document.
    pub page_index: u32,
    pub angle: i32,
    pub scale: f32,
    pub crop: Sides,
    pub hide: Sides,
    pub size_orig: Dims,
    pub description: String,
    pub layer_pages: Vec<LayerPage>,
}

impl Page {
    pub fn new(
        source_id: Uuid,
        page_index: u32,
        size_orig: Dims,
        description: impl Into<String>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            source_id,
            page_index,
            angle: 0,
            scale: 1.0,
            crop: Sides::default(),
            hide: Sides::default(),
            size_orig,
            description: description.into(),
            layer_pages: Vec::new(),
        }
    }

    pub fn display_size(&self) -> Dims {
        // Match the thumbnail/export pipeline: crop in source space, then apply angle.
        let cropped = self.size_orig.scaled(self.scale).cropped(self.crop);
        if matches!(self.angle.rem_euclid(360), 90 | 270) {
            cropped.flipped()
        } else {
            cropped
        }
    }

    pub fn rotate(&mut self, degrees: i32) {
        let times = Self::rotate_times(degrees);
        if times == 0 {
            return;
        }
        self.crop = self.crop.rotated(times);
        self.hide = self.hide.rotated(times);
        for layer in &mut self.layer_pages {
            layer.crop = layer.crop.rotated(times);
            layer.offset = layer.offset.rotated(times);
            layer.angle = (layer.angle - 90 * times).rem_euclid(360);
        }
        self.angle = (self.angle + degrees).rem_euclid(360);
    }

    fn rotate_times(angle: i32) -> i32 {
        ((-angle as f32 / 90.0).round() as i32).rem_euclid(4)
    }

    pub fn duplicate(&self) -> Self {
        let mut page = self.clone();
        page.id = Uuid::new_v4();
        page
    }

    /// Equal column split in **visual** space (after `page.angle`).
    ///
    /// Crop is stored in source/PDFium space and applied before `angle` when
    /// rendering, so 90°/270° pages must split along the swapped axis.
    pub fn split_equal_columns(&self, parts: usize) -> Vec<Page> {
        if parts == 0 {
            return Vec::new();
        }
        match self.angle.rem_euclid(360) {
            // CW 90: visual left = source bottom → reverse row order.
            90 => {
                let mut pages = self.split(&equal_splits(1), &equal_splits(parts));
                pages.reverse();
                pages
            }
            // CW 270: visual left = source top → normal row order.
            270 => self.split(&equal_splits(1), &equal_splits(parts)),
            // 0/180: keep source L→R order (180 presets like Unbound Flip pick Emit # by design).
            _ => self.split(&equal_splits(parts), &equal_splits(1)),
        }
    }

    /// Equal row split in **visual** space (after `page.angle`).
    pub fn split_equal_rows(&self, parts: usize) -> Vec<Page> {
        if parts == 0 {
            return Vec::new();
        }
        match self.angle.rem_euclid(360) {
            90 => {
                let mut pages = self.split(&equal_splits(parts), &equal_splits(1));
                pages.reverse();
                pages
            }
            270 => self.split(&equal_splits(parts), &equal_splits(1)),
            _ => self.split(&equal_splits(1), &equal_splits(parts)),
        }
    }

    /// Split into a grid. `vcrops` / `hcrops` are (left_margin, right_margin) fractions of the
    /// *current visible* area (0–1), matching pdfarranger `Page.split`.
    ///
    /// These fractions are in **source/crop space** (before `page.angle`). Prefer
    /// [`Self::split_equal_columns`] / [`Self::split_equal_rows`] for UI/engine splits.
    pub fn split(&self, vcrops: &[(f32, f32)], hcrops: &[(f32, f32)]) -> Vec<Page> {
        let left = self.crop.left;
        let right = self.crop.right;
        let top = self.crop.top;
        let bottom = self.crop.bottom;

        let hscale = 1.0 - left - right;
        let vscale = 1.0 - top - bottom;

        let vcrops: Vec<(f32, f32)> = vcrops
            .iter()
            .map(|&(l, r)| (l * hscale, r * hscale))
            .collect();
        let hcrops: Vec<(f32, f32)> = hcrops
            .iter()
            .map(|&(t, b)| (t * vscale, b * vscale))
            .collect();

        let mut pages = Vec::new();
        for &(t, b) in hcrops.iter().rev() {
            let row_height = vscale - t - b;
            let topcrop = top + t;
            let bottomcrop = 1.0 - (topcrop + row_height);

            for &(l, r) in vcrops.iter().rev() {
                let col_width = hscale - l - r;
                let leftcrop = left + l;
                let rightcrop = 1.0 - (leftcrop + col_width);
                let crop = Sides::new(leftcrop, rightcrop, topcrop, bottomcrop);
                let mut new_page = self.duplicate();
                new_page.crop = crop;
                pages.push(new_page);
            }
        }
        pages.reverse();
        pages
    }
}

/// Build equal column/row split crop pairs like pdfarranger's default dialog.
pub fn equal_splits(n: usize) -> Vec<(f32, f32)> {
    if n == 0 {
        return Vec::new();
    }
    let step = 1.0 / n as f32;
    (0..n)
        .map(|i| {
            let start = i as f32 * step;
            let end = 1.0 - (i as f32 + 1.0) * step;
            (start, end.max(0.0))
        })
        .collect()
}

/// Build crop pairs from percentage widths/heights that sum to 100.
pub fn percent_splits(percents: &[f32]) -> Vec<(f32, f32)> {
    let total: f32 = percents.iter().sum();
    if total <= 0.0 || percents.is_empty() {
        return Vec::new();
    }
    let mut cursor = 0.0f32;
    percents
        .iter()
        .map(|&p| {
            let frac = p / total;
            let start = cursor;
            cursor += frac;
            let end = 1.0 - cursor;
            (start, end.max(0.0))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_two_columns() {
        let page = Page::new(Uuid::new_v4(), 1, Dims::new(200.0, 100.0), "t");
        let pages = page.split_equal_columns(2);
        assert_eq!(pages.len(), 2);
        assert!((pages[0].crop.left - 0.0).abs() < 1e-5);
        assert!((pages[0].crop.right - 0.5).abs() < 1e-5);
        assert!((pages[1].crop.left - 0.5).abs() < 1e-5);
        assert!((pages[1].crop.right - 0.0).abs() < 1e-5);
    }

    #[test]
    fn equal_two_rows() {
        let page = Page::new(Uuid::new_v4(), 1, Dims::new(100.0, 200.0), "t");
        let pages = page.split_equal_rows(2);
        assert_eq!(pages.len(), 2);
        assert!((pages[0].crop.top - 0.0).abs() < 1e-5);
        assert!((pages[0].crop.bottom - 0.5).abs() < 1e-5);
        assert!((pages[1].crop.top - 0.5).abs() < 1e-5);
    }

    #[test]
    fn split_columns_after_rotate_90_uses_source_rows() {
        let mut page = Page::new(Uuid::new_v4(), 1, Dims::new(200.0, 400.0), "t");
        page.rotate(90);
        let pages = page.split_equal_columns(2);
        assert_eq!(pages.len(), 2);
        // Visual L|R at 90° = source bottom|top (reversed row split).
        assert!((pages[0].crop.top - 0.5).abs() < 1e-5);
        assert!((pages[0].crop.bottom - 0.0).abs() < 1e-5);
        assert!((pages[1].crop.top - 0.0).abs() < 1e-5);
        assert!((pages[1].crop.bottom - 0.5).abs() < 1e-5);
    }

    #[test]
    fn display_size_crop_then_rotate() {
        let mut page = Page::new(Uuid::new_v4(), 1, Dims::new(200.0, 400.0), "t");
        page.crop = Sides::new(0.0, 0.5, 0.0, 0.0);
        page.angle = 90;
        let ds = page.display_size();
        // Crop half width → 100×400, then CW90 → 400×100.
        assert!((ds.width - 400.0).abs() < 1e-3);
        assert!((ds.height - 100.0).abs() < 1e-3);
    }
}
