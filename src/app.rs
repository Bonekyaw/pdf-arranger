use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AppContext, ClickEvent, Context, ExternalPaths, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ObjectFit, ParentElement, Pixels, Render, RenderImage,
    SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img, px, rgb,
};
use gpui::prelude::FluentBuilder;

use crate::actions::*;
use crate::model::{Dims, Page, PasteMode, SourceRegistry, Workspace};
use crate::pdf::booklet::{
    impose_booklet, impose_booklet_merged_pairs, unimpose_booklet, unimpose_booklet_merged_pairs,
};
use crate::pdf::merge::merge_pages_to_sheet;
use crate::pdf::{
    ExportPreset, MergeLayout, MergeOrientation, ThumbKey, create_blank_pages, export_selection,
    export_pdf_with_preset, import_pdfs, init_pdfium, render_thumbnail,
};
use crate::rules::{Step, delete_ruleset, run_ex as run_rules, save_ruleset};
use crate::ui::auto_arrange::AutoArrangeUi;
use crate::ui::dialogs::{CropField, CropMode, Dialog};

/// Shown in the status bar / about line; keep in sync with Cargo.toml (DMG builds read the same).
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
use crate::ui::guide::{auto_arrange_guide_entries, toolbar_guide_entries};
use crate::ui::theme;

const BASE_THUMB: f32 = 140.0;

pub struct AppView {
    pub workspace: Workspace,
    focus_handle: FocusHandle,
    thumbnails: HashMap<ThumbKey, Arc<RenderImage>>,
    pending_thumbs: HashMap<ThumbKey, bool>,
    status: SharedString,
    dialog: Option<Dialog>,
    /// One-shot smoke: import test PDF and Run Auto Arrange when env is set.
    verify_aa_started: bool,
    /// True while Auto Arrange is applying (full-app loading overlay).
    aa_running: bool,
    /// Last Save / Save As quality choice (reused by Save when path exists).
    last_export_preset: ExportPreset,
}

impl AppView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        if let Err(e) = init_pdfium() {
            eprintln!("PDFium init warning: {e}");
        }
        let verify = std::env::var_os("PDF_RANGER_VERIFY_AA").is_some();
        Self {
            workspace: Workspace::new(),
            focus_handle: cx.focus_handle(),
            thumbnails: HashMap::new(),
            pending_thumbs: HashMap::new(),
            status: "Open a PDF to begin".into(),
            // Show Burmese guide on first launch (skip when verifying Auto Arrange).
            dialog: if verify {
                None
            } else {
                Some(Dialog::guide())
            },
            verify_aa_started: false,
            aa_running: false,
            last_export_preset: ExportPreset::High,
        }
    }

    fn maybe_start_aa_verify(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.verify_aa_started || std::env::var_os("PDF_RANGER_VERIFY_AA").is_none() {
            return;
        }
        self.verify_aa_started = true;

        eprintln!("[auto-arrange] verify: creating 2 blank pages");
        match create_blank_pages(&mut self.workspace.sources, 2, Dims::new(200.0, 100.0)) {
            Ok(pages) => {
                let n = pages.len();
                self.workspace.append_pages(pages);
                eprintln!("[auto-arrange] verify: ready with {n} page(s)");
            }
            Err(e) => {
                eprintln!("[auto-arrange] verify: blank pages failed: {e}");
                self.status = format!("Verify setup failed: {e}").into();
                cx.notify();
                return;
            }
        }

        let mut ui = AutoArrangeUi::new();
        ui.set = crate::rules::RuleSet::example_unbound_keep_left();
        ui.selected_rule = 0;
        ui.show_help = false;
        self.dialog = Some(Dialog::AutoArrange(ui));
        let set = crate::rules::RuleSet::example_unbound_keep_left();
        // Uses the normal Run path (loading overlay → engine → replace pages).
        self.run_auto_arrange_with_rules(&set, window, cx);
    }

    fn set_status(&mut self, msg: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.status = msg.into();
        cx.notify();
    }

    fn thumb_edge(&self) -> u32 {
        ((BASE_THUMB * self.workspace.zoom).round() as u32).clamp(64, 512)
    }

    fn tile_size(&self) -> Pixels {
        px(BASE_THUMB * self.workspace.zoom)
    }

    fn request_thumbs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let max_edge = self.thumb_edge();
        let entity = cx.entity().clone();
        let mut jobs = Vec::new();

        for page in &self.workspace.pages {
            let key = ThumbKey::from_page(page, max_edge);
            if self.thumbnails.contains_key(&key) || self.pending_thumbs.contains_key(&key) {
                continue;
            }
            let Some(path) = self.workspace.sources.path_for(page.source_id) else {
                continue;
            };
            self.pending_thumbs.insert(key.clone(), true);
            jobs.push((key, path.to_path_buf(), page.clone()));
        }

        for (key, path, page) in jobs {
            let entity = entity.clone();
            window
                .spawn(cx, async move |cx| {
                    let result = cx
                        .background_spawn(async move { render_thumbnail(&path, &page, max_edge) })
                        .await;
                    cx.update_entity(&entity, |this, cx| {
                        this.pending_thumbs.remove(&key);
                        match result {
                            Ok(image) => {
                                this.thumbnails.insert(key, image);
                            }
                            Err(e) => {
                                eprintln!("thumbnail error: {e}");
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
        }
    }

    fn import_paths(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        match import_pdfs(&paths, &mut self.workspace.sources) {
            Ok(pages) => {
                let n = pages.len();
                self.workspace.append_pages(pages);
                self.set_status(format!("Imported {n} page(s)"), cx);
                self.request_thumbs(window, cx);
            }
            Err(e) => self.set_status(format!("Import failed: {e}"), cx),
        }
    }

    fn open_files(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        let entity = cx.entity().clone();
        window
            .spawn(cx, async move |cx| {
                let paths = cx
                    .background_spawn(async {
                        rfd::AsyncFileDialog::new()
                            .add_filter("PDF & Images", &["pdf", "png", "jpg", "jpeg", "webp"])
                            .pick_files()
                            .await
                            .map(|files| {
                                files
                                    .into_iter()
                                    .map(|f| f.path().to_path_buf())
                                    .collect::<Vec<_>>()
                            })
                    })
                    .await;

                if let Some(paths) = paths {
                    cx.update_entity(&entity, |this, cx| {
                        if replace {
                            this.workspace = Workspace::new();
                            this.thumbnails.clear();
                            this.pending_thumbs.clear();
                        }
                        match import_pdfs(&paths, &mut this.workspace.sources) {
                            Ok(pages) => {
                                let n = pages.len();
                                this.workspace.append_pages(pages);
                                this.status = format!("Opened {n} page(s)").into();
                            }
                            Err(e) => {
                                this.status = format!("Open failed: {e}").into();
                            }
                        }
                        cx.notify();
                    });
                }
            })
            .detach();
    }

    fn save_to(&mut self, path: PathBuf, preset: ExportPreset, cx: &mut Context<Self>) {
        // Always export the live workspace (includes post–Auto Arrange edits).
        match export_pdf_with_preset(
            &self.workspace.pages,
            &self.workspace.sources,
            &path,
            preset,
        ) {
            Ok(()) => {
                self.last_export_preset = preset;
                let kind = match preset {
                    ExportPreset::High => "high quality",
                    ExportPreset::Compact => "smaller file",
                };
                // Re-import the written PDF so further edits sit on top of what was
                // saved (not temp Booklet/Merge sources). Next Save re-exports those edits.
                match self.rebase_workspace_from_pdf(&path) {
                    Ok(n) => {
                        self.thumbnails.clear();
                        self.pending_thumbs.clear();
                        self.set_status(
                            format!("Saved {} ({kind}, {n} page(s)) — further edits will be included on next Save", path.display()),
                            cx,
                        );
                    }
                    Err(e) => {
                        // File is on disk; keep in-memory pages if reload fails.
                        self.workspace.save_path = Some(path.clone());
                        self.workspace.dirty = false;
                        self.set_status(
                            format!(
                                "Saved {} ({kind}), but could not reload for continued editing: {e}",
                                path.display()
                            ),
                            cx,
                        );
                    }
                }
            }
            Err(e) => self.set_status(format!("Save failed: {e}"), cx),
        }
    }

    /// Replace workspace sources/pages with a fresh import of `path` (post-save checkpoint).
    fn rebase_workspace_from_pdf(&mut self, path: &Path) -> anyhow::Result<usize> {
        let mut sources = SourceRegistry::new();
        let pages = import_pdfs(&[path.to_path_buf()], &mut sources)?;
        let n = pages.len();
        if n == 0 {
            anyhow::bail!("saved PDF has no pages");
        }
        self.workspace
            .rebase_after_save(pages, sources, path.to_path_buf());
        Ok(n)
    }

    fn open_export_quality_dialog(&mut self, cx: &mut Context<Self>) {
        self.dialog = Some(Dialog::export_quality());
        cx.notify();
    }

    fn choose_export_quality(
        &mut self,
        preset: ExportPreset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.last_export_preset = preset;
        self.dialog = None;
        cx.notify();
        self.save_as_dialog(preset, window, cx);
    }

    fn save_as_dialog(
        &mut self,
        preset: ExportPreset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entity = cx.entity().clone();
        window
            .spawn(cx, async move |cx| {
                let path = cx
                    .background_spawn(async {
                        rfd::AsyncFileDialog::new()
                            .add_filter("PDF", &["pdf"])
                            .set_file_name("output.pdf")
                            .save_file()
                            .await
                            .map(|f| f.path().to_path_buf())
                    })
                    .await;
                if let Some(path) = path {
                    cx.update_entity(&entity, |this, cx| {
                        this.save_to(path, preset, cx);
                    });
                }
            })
            .detach();
    }

    fn export_selection_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.selection.is_empty() {
            self.set_status("Select pages to export", cx);
            return;
        }
        let entity = cx.entity().clone();
        window
            .spawn(cx, async move |cx| {
                let path = cx
                    .background_spawn(async {
                        rfd::AsyncFileDialog::new()
                            .add_filter("PDF", &["pdf"])
                            .set_file_name("selection.pdf")
                            .save_file()
                            .await
                            .map(|f| f.path().to_path_buf())
                    })
                    .await;
                if let Some(path) = path {
                    cx.update_entity(&entity, |this, cx| {
                        let indices = this.workspace.selected_indices();
                        match export_selection(
                            &this.workspace.pages,
                            &indices,
                            &this.workspace.sources,
                            &path,
                        ) {
                            Ok(()) => {
                                this.status = format!("Exported {}", path.display()).into();
                            }
                            Err(e) => {
                                this.status = format!("Export failed: {e}").into();
                            }
                        }
                        cx.notify();
                    });
                }
            })
            .detach();
    }

    fn after_mutation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.request_thumbs(window, cx);
        cx.notify();
    }

    fn on_open(&mut self, _: &Open, window: &mut Window, cx: &mut Context<Self>) {
        self.open_files(true, window, cx);
    }
    fn on_import(&mut self, _: &Import, window: &mut Window, cx: &mut Context<Self>) {
        self.open_files(false, window, cx);
    }
    fn on_save(&mut self, _: &Save, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.workspace.save_path.clone() {
            self.save_to(path, self.last_export_preset, cx);
        } else {
            let _ = window;
            self.open_export_quality_dialog(cx);
        }
    }
    fn on_save_as(&mut self, _: &SaveAs, _window: &mut Window, cx: &mut Context<Self>) {
        self.open_export_quality_dialog(cx);
    }
    fn on_export_sel(&mut self, _: &ExportSelection, window: &mut Window, cx: &mut Context<Self>) {
        self.export_selection_dialog(window, cx);
    }
    fn on_undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.undo();
        self.after_mutation(window, cx);
    }
    fn on_redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.redo();
        self.after_mutation(window, cx);
    }
    fn on_cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.cut_selection();
        self.after_mutation(window, cx);
    }
    fn on_copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        self.workspace.copy_selection();
        self.set_status("Copied", cx);
    }
    fn on_paste_after(&mut self, _: &PasteAfter, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.paste(PasteMode::After);
        self.after_mutation(window, cx);
    }
    fn on_paste_before(&mut self, _: &PasteBefore, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.paste(PasteMode::Before);
        self.after_mutation(window, cx);
    }
    fn on_paste_overlay(&mut self, _: &PasteOverlay, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.paste(PasteMode::Overlay);
        self.after_mutation(window, cx);
    }
    fn on_paste_underlay(
        &mut self,
        _: &PasteUnderlay,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.workspace.paste(PasteMode::Underlay);
        self.after_mutation(window, cx);
    }
    fn on_delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        // While a modal is open (especially Crop typing), don't delete pages.
        if self.dialog.is_some() {
            if matches!(&self.dialog, Some(Dialog::Crop { .. })) {
                self.crop_backspace(cx);
            }
            return;
        }
        self.workspace.delete_selection();
        self.after_mutation(window, cx);
    }
    fn on_duplicate(&mut self, _: &Duplicate, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.duplicate_selection();
        self.after_mutation(window, cx);
    }
    fn on_select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.workspace.select_all();
        cx.notify();
    }
    fn on_rotate_left(&mut self, _: &RotateLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.rotate_selection(-90);
        self.after_mutation(window, cx);
    }
    fn on_rotate_right(&mut self, _: &RotateRight, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.rotate_selection(90);
        self.after_mutation(window, cx);
    }
    fn on_split_cols(&mut self, _: &SplitColumns, window: &mut Window, cx: &mut Context<Self>) {
        if !self.workspace.split_selection_equal(2, 1) {
            self.set_status("Select page(s) first, then Split Col", cx);
            return;
        }
        self.after_mutation(window, cx);
    }
    fn on_split_rows(&mut self, _: &SplitRows, window: &mut Window, cx: &mut Context<Self>) {
        if !self.workspace.split_selection_equal(1, 2) {
            self.set_status("Select page(s) first, then Split Row", cx);
            return;
        }
        self.after_mutation(window, cx);
    }
    fn on_split_custom(&mut self, _: &SplitCustom, _: &mut Window, cx: &mut Context<Self>) {
        self.dialog = Some(Dialog::split_equal());
        cx.notify();
    }
    fn on_crop(&mut self, _: &CropPages, _: &mut Window, cx: &mut Context<Self>) {
        self.dialog = Some(Dialog::crop());
        cx.notify();
    }
    fn on_hide(&mut self, _: &HideMargins, _: &mut Window, cx: &mut Context<Self>) {
        self.dialog = Some(Dialog::hide());
        cx.notify();
    }
    fn on_merge(&mut self, _: &MergePages, _: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.selection.len() < 2 {
            self.set_status("Select at least 2 pages to merge", cx);
            return;
        }
        self.dialog = Some(Dialog::merge());
        cx.notify();
    }
    fn on_reverse(&mut self, _: &ReverseOrder, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.reverse_order();
        self.after_mutation(window, cx);
    }
    fn on_swap(&mut self, _: &SwapOddEven, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.swap_odd_even();
        self.after_mutation(window, cx);
    }
    fn on_blank(&mut self, _: &AddBlank, window: &mut Window, cx: &mut Context<Self>) {
        let size = self
            .workspace
            .pages
            .first()
            .map(|p| p.size_orig)
            .unwrap_or(Dims::new(612.0, 792.0));
        match create_blank_pages(&mut self.workspace.sources, 1, size) {
            Ok(pages) => {
                self.workspace.insert_blank_pages(pages);
                self.after_mutation(window, cx);
            }
            Err(e) => self.set_status(format!("Blank page failed: {e}"), cx),
        }
    }
    fn on_zoom_in(&mut self, _: &ZoomIn, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.zoom = (self.workspace.zoom * 1.2).min(4.0);
        self.thumbnails.clear();
        self.pending_thumbs.clear();
        self.after_mutation(window, cx);
    }
    fn on_zoom_out(&mut self, _: &ZoomOut, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.zoom = (self.workspace.zoom / 1.2).max(0.4);
        self.thumbnails.clear();
        self.pending_thumbs.clear();
        self.after_mutation(window, cx);
    }
    fn on_zoom_fit(&mut self, _: &ZoomFit, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.zoom = 1.0;
        self.thumbnails.clear();
        self.pending_thumbs.clear();
        self.after_mutation(window, cx);
    }
    fn on_booklet_impose(
        &mut self,
        _: &BookletImpose,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let size = self
            .workspace
            .pages
            .first()
            .map(|p| p.size_orig)
            .unwrap_or(Dims::new(612.0, 792.0));
        let blank = match create_blank_pages(&mut self.workspace.sources, 1, size) {
            Ok(mut p) => p.pop().unwrap(),
            Err(e) => {
                self.set_status(format!("Booklet failed: {e}"), cx);
                return;
            }
        };
        let new_pages = impose_booklet(&self.workspace.pages, &blank);
        self.workspace.select_all();
        self.workspace.delete_selection();
        self.workspace.append_pages(new_pages);
        self.after_mutation(window, cx);
    }
    fn on_booklet_unimpose(
        &mut self,
        _: &BookletUnimpose,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let new_pages = unimpose_booklet(&self.workspace.pages);
        self.workspace.select_all();
        self.workspace.delete_selection();
        self.workspace.append_pages(new_pages);
        self.after_mutation(window, cx);
    }
    fn on_quit(&mut self, _: &Quit, _: &mut Window, cx: &mut Context<Self>) {
        cx.quit();
    }
    fn on_show_guide(&mut self, _: &ShowGuide, _: &mut Window, cx: &mut Context<Self>) {
        self.dialog = Some(Dialog::guide());
        cx.notify();
    }

    fn on_show_auto_arrange(
        &mut self,
        _: &ShowAutoArrange,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dialog = Some(Dialog::auto_arrange());
        cx.notify();
    }

    fn on_run_auto_arrange(
        &mut self,
        _: &RunAutoArrange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let set = match &self.dialog {
            Some(Dialog::AutoArrange(ui)) => ui.set.clone(),
            _ => AutoArrangeUi::new().set,
        };
        self.run_auto_arrange_with_rules(&set, window, cx);
    }

    fn run_auto_arrange_with_rules(
        &mut self,
        set: &crate::rules::RuleSet,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.aa_running {
            return;
        }
        if self.workspace.pages.is_empty() {
            self.set_status("Open a PDF before running Auto Arrange", cx);
            if let Some(Dialog::AutoArrange(ui)) = &mut self.dialog {
                ui.running = false;
                ui.status = "PDF ဖွင့်ပြီးမှ Run နှိပ်ပါ။".into();
            }
            return;
        }
        if set.booklet_merge_pairs {
            self.run_booklet_merge_pairs(window, cx);
            return;
        }
        if set.booklet_unmerge_pairs {
            self.run_booklet_unmerge_pairs(window, cx);
            return;
        }
        if set.rules.is_empty() {
            self.set_status("Auto Arrange failed: no rules to run — add rules first", cx);
            if let Some(Dialog::AutoArrange(ui)) = &mut self.dialog {
                ui.running = false;
                ui.status = "Rule မရှိသေး — + Rule ဖြင့် ထည့်ပါ။".into();
            }
            return;
        }

        if let Some(Dialog::AutoArrange(ui)) = &mut self.dialog {
            ui.running = true;
            ui.status.clear();
        }
        self.aa_running = true;
        self.status = "Auto Arrange running…".into();
        cx.notify();

        let pages = self.workspace.pages.clone();
        let n0 = pages.len();
        let rules = set.rules.clone();
        let reverse_deferred = set.reverse_deferred;
        eprintln!(
            "[auto-arrange] start — {n0} page(s), {} rule(s), reverse_deferred={reverse_deferred}",
            rules.len()
        );

        // Background run so the loading overlay can paint; apply only the final
        // page list (or show the error without wiping thumbnails).
        let entity = cx.entity().clone();
        window
            .spawn(cx, async move |cx| {
                // Yield once so `aa_running` / modal overlay can render.
                cx.background_executor()
                    .timer(Duration::from_millis(32))
                    .await;
                let result = cx
                    .background_spawn({
                        let rules = rules.clone();
                        async move { run_rules(&pages, &rules, reverse_deferred) }
                    })
                    .await;
                let _ = cx.update(|window, app| {
                    entity.update(app, |this, cx| {
                        this.aa_running = false;
                        match result {
                            Ok(out) => {
                                let n1 = out.len();
                                eprintln!("[auto-arrange] done — {n0} → {n1} page(s)");
                                this.dialog = None;
                                this.workspace.replace_all_pages(out);
                                this.thumbnails.clear();
                                this.pending_thumbs.clear();
                                this.status = format!(
                                    "Auto Arrange preview — {n0} → {n1} page(s). Check the grid, then Save / Save As (Undo reverts)."
                                )
                                .into();
                                this.request_thumbs(window, cx);
                            }
                            Err(e) => {
                                eprintln!("[auto-arrange] failed: {e}");
                                let msg = format!("Auto Arrange failed: {e}");
                                if let Some(Dialog::AutoArrange(ui)) = &mut this.dialog {
                                    ui.running = false;
                                    ui.status = msg.clone();
                                } else {
                                    let mut ui = AutoArrangeUi::new();
                                    ui.set.rules = rules;
                                    ui.running = false;
                                    ui.status = msg.clone();
                                    this.dialog = Some(Dialog::AutoArrange(ui));
                                }
                                // Keep existing thumbnails — pages did not change.
                                this.status = msg.into();
                            }
                        }
                        cx.notify();
                    });
                });
            })
            .detach();
    }

    /// Reverse Booklet Sheets: split each print sheet, then unimpose booklet order.
    fn run_booklet_unmerge_pairs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Dialog::AutoArrange(ui)) = &mut self.dialog {
            ui.running = true;
            ui.status = "Unbooklet sheets: split + restore order…".into();
        }
        self.aa_running = true;
        self.status = "Auto Arrange: unbooklet sheets…".into();
        cx.notify();

        let n0 = self.workspace.pages.len();
        let entity = cx.entity().clone();
        window
            .spawn(cx, async move |cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(32))
                    .await;
                let _ = cx.update(|window, app| {
                    entity.update(app, |this, cx| {
                        let pages = this.workspace.pages.clone();
                        let out = unimpose_booklet_merged_pairs(&pages);
                        let n1 = out.len();
                        this.aa_running = false;
                        eprintln!("[auto-arrange] unbooklet sheets — {n0} → {n1} page(s)");
                        this.dialog = None;
                        this.workspace.replace_all_pages(out);
                        this.thumbnails.clear();
                        this.pending_thumbs.clear();
                        this.status = format!(
                            "Unbooklet sheets — {n0} sheet(s) → {n1} page(s). Check the grid, then Save / Save As (Undo reverts)."
                        )
                        .into();
                        this.request_thumbs(window, cx);
                        cx.notify();
                    });
                });
            })
            .detach();
    }

    /// Booklet impose, then merge every two pages side-by-side into print sheets.
    fn run_booklet_merge_pairs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Dialog::AutoArrange(ui)) = &mut self.dialog {
            ui.running = true;
            ui.status = "Booklet order + merging pairs…".into();
        }
        self.aa_running = true;
        self.status = "Auto Arrange: booklet sheets…".into();
        cx.notify();

        let n0 = self.workspace.pages.len();
        let entity = cx.entity().clone();
        window
            .spawn(cx, async move |cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(32))
                    .await;
                let _ = cx.update(|window, app| {
                    entity.update(app, |this, cx| {
                        let size = this
                            .workspace
                            .pages
                            .first()
                            .map(|p| p.size_orig)
                            .unwrap_or(Dims::new(612.0, 792.0));
                        let result = (|| -> anyhow::Result<Vec<Page>> {
                            let blank = create_blank_pages(
                                &mut this.workspace.sources,
                                1,
                                size,
                            )?
                            .pop()
                            .ok_or_else(|| anyhow::anyhow!("blank page missing"))?;
                            let pages = this.workspace.pages.clone();
                            impose_booklet_merged_pairs(
                                &pages,
                                &blank,
                                &mut this.workspace.sources,
                            )
                        })();
                        this.aa_running = false;
                        match result {
                            Ok(out) => {
                                let n1 = out.len();
                                eprintln!(
                                    "[auto-arrange] booklet sheets — {n0} → {n1} sheet(s)"
                                );
                                this.dialog = None;
                                this.workspace.replace_all_pages(out);
                                this.thumbnails.clear();
                                this.pending_thumbs.clear();
                                this.status = format!(
                                    "Booklet sheets — {n0} pages → {n1} side-by-side sheet(s). Check the grid, then Save / Save As (Undo reverts)."
                                )
                                .into();
                                this.request_thumbs(window, cx);
                            }
                            Err(e) => {
                                eprintln!("[auto-arrange] booklet sheets failed: {e}");
                                let msg = format!("Booklet sheets failed: {e}");
                                if let Some(Dialog::AutoArrange(ui)) = &mut this.dialog {
                                    ui.running = false;
                                    ui.status = msg.clone();
                                }
                                this.status = msg.into();
                            }
                        }
                        cx.notify();
                    });
                });
            })
            .detach();
    }

    fn with_auto_arrange_ui<R>(
        &mut self,
        f: impl FnOnce(&mut AutoArrangeUi) -> R,
    ) -> Option<R> {
        match &mut self.dialog {
            Some(Dialog::AutoArrange(ui)) => Some(f(ui)),
            _ => None,
        }
    }

    fn apply_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        match dialog {
            Dialog::Split {
                columns,
                rows,
                col_percents,
                row_percents,
                equal,
            } => {
                if self.workspace.selection.is_empty() {
                    self.set_status("Select page(s) first, then Split", cx);
                    return;
                }
                if equal {
                    let _ = self
                        .workspace
                        .split_selection_equal(columns.max(1), rows.max(1));
                } else {
                    self.workspace
                        .split_selection_percents(&col_percents, &row_percents);
                }
                self.after_mutation(window, cx);
            }
            Dialog::Crop {
                left,
                right,
                top,
                bottom,
                mode,
                ..
            } => {
                if self.workspace.selection.is_empty() {
                    self.set_status("Select page(s) first, then Crop", cx);
                    return;
                }
                let sides = Dialog::crop_sides(&left, &right, &top, &bottom);
                match mode {
                    CropMode::Crop => self.workspace.crop_selection(sides),
                    CropMode::Hide => self.workspace.hide_selection(sides),
                }
                self.set_status(
                    format!(
                        "{} L{:.0}% R{:.0}% T{:.0}% B{:.0}%",
                        match mode {
                            CropMode::Crop => "Cropped",
                            CropMode::Hide => "Hidden",
                        },
                        sides.left * 100.0,
                        sides.right * 100.0,
                        sides.top * 100.0,
                        sides.bottom * 100.0
                    ),
                    cx,
                );
                self.after_mutation(window, cx);
            }
            Dialog::Merge { orientation } => {
                let selected = self.workspace.selected_pages();
                if selected.len() < 2 {
                    self.set_status("Select at least 2 pages to merge", cx);
                    return;
                }
                let at = self
                    .workspace
                    .selection
                    .iter()
                    .next()
                    .copied()
                    .unwrap_or(0);
                let layout = MergeLayout::from_orientation(orientation, selected.len());
                match merge_pages_to_sheet(&selected, &layout, &mut self.workspace.sources) {
                    Ok(page) => {
                        let n = selected.len();
                        self.workspace.delete_selection();
                        let insert_at = at.min(self.workspace.pages.len());
                        self.workspace.clipboard = vec![page];
                        self.workspace.clear_selection();
                        if insert_at < self.workspace.pages.len() {
                            self.workspace.selection.insert(insert_at);
                            self.workspace.paste(PasteMode::Before);
                        } else {
                            self.workspace.paste(PasteMode::After);
                        }
                        self.set_status(
                            format!(
                                "Merged {n} pages ({})",
                                orientation.label().to_ascii_lowercase()
                            ),
                            cx,
                        );
                        self.after_mutation(window, cx);
                    }
                    Err(e) => self.set_status(format!("Merge failed: {e}"), cx),
                }
            }
            Dialog::Scale { percent } => {
                self.workspace.scale_selection((percent / 100.0).max(0.01));
                self.after_mutation(window, cx);
            }
            Dialog::Message { .. }
            | Dialog::Guide
            | Dialog::AutoArrange(_)
            | Dialog::ExportQuality => {}
        }
    }

    fn btn(
        id: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static,
    ) -> gpui::AnyElement {
        div()
            .id(id)
            .px_3()
            .py_1()
            .rounded_lg()
            .bg(theme::surface())
            .border_1()
            .border_color(theme::border())
            .hover(|s| s.bg(theme::surface_hover()).border_color(theme::border_strong()))
            .cursor_pointer()
            .text_sm()
            .text_color(theme::text())
            .on_click(cx.listener(on_click))
            .child(label)
            .into_any_element()
    }

    fn btn_primary(
        id: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static,
    ) -> gpui::AnyElement {
        div()
            .id(id)
            .px_3()
            .py_2()
            .rounded_lg()
            .bg(theme::accent())
            .hover(|s| s.bg(theme::accent_muted()))
            .cursor_pointer()
            .text_sm()
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(theme::on_accent())
            .on_click(cx.listener(on_click))
            .child(label)
            .into_any_element()
    }

    fn btn_ghost(
        id: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static,
    ) -> gpui::AnyElement {
        div()
            .id(id)
            .px_3()
            .py_2()
            .rounded_lg()
            .bg(theme::surface_active())
            .hover(|s| s.bg(theme::surface_hover()))
            .cursor_pointer()
            .text_sm()
            .text_color(theme::text())
            .on_click(cx.listener(on_click))
            .child(label)
            .into_any_element()
    }

    /// Shared modal backdrop + card shell. Keeps body text wrapping inside the card.
    fn modal_shell(
        width: f32,
        height: Option<f32>,
        content: gpui::AnyElement,
    ) -> gpui::AnyElement {
        let mut card = div()
            .w(px(width))
            .max_w(px(width))
            .p_5()
            .rounded_xl()
            .bg(theme::surface())
            .border_1()
            .border_color(theme::border_strong())
            .shadow_lg()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap_3()
            .min_w_0();
        if let Some(h) = height {
            card = card.h(px(h)).max_h(px(h));
        } else {
            card = card.max_h(px(720.));
        }
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .bg(theme::overlay())
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(card.child(content))
            .into_any_element()
    }

    fn modal_title(text: impl Into<SharedString>) -> gpui::AnyElement {
        div()
            .min_w_0()
            .w_full()
            .text_lg()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(theme::text())
            .whitespace_normal()
            .child(text.into())
            .into_any_element()
    }

    fn modal_body_text(text: impl Into<SharedString>) -> gpui::AnyElement {
        div()
            .min_w_0()
            .w_full()
            .text_sm()
            .text_color(theme::text_dim())
            .whitespace_normal()
            .child(text.into())
            .into_any_element()
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap_2()
            .p_3()
            .bg(theme::bg_elevated())
            .border_b_1()
            .border_color(theme::border())
            .children(vec![
                Self::btn("open", "Open", cx, |t, _, w, cx| t.on_open(&Open, w, cx)),
                Self::btn("import", "Import", cx, |t, _, w, cx| {
                    t.on_import(&Import, w, cx)
                }),
                Self::btn("save", "Save", cx, |t, _, w, cx| t.on_save(&Save, w, cx)),
                Self::btn("saveas", "Save As", cx, |t, _, w, cx| {
                    t.on_save_as(&SaveAs, w, cx)
                }),
                Self::btn("export", "Export Sel", cx, |t, _, w, cx| {
                    t.on_export_sel(&ExportSelection, w, cx)
                }),
                Self::btn("undo", "Undo", cx, |t, _, w, cx| t.on_undo(&Undo, w, cx)),
                Self::btn("redo", "Redo", cx, |t, _, w, cx| t.on_redo(&Redo, w, cx)),
                Self::btn("cut", "Cut", cx, |t, _, w, cx| t.on_cut(&Cut, w, cx)),
                Self::btn("copy", "Copy", cx, |t, _, w, cx| t.on_copy(&Copy, w, cx)),
                Self::btn("paste", "Paste After", cx, |t, _, w, cx| {
                    t.on_paste_after(&PasteAfter, w, cx)
                }),
                Self::btn("pasteb", "Paste Before", cx, |t, _, w, cx| {
                    t.on_paste_before(&PasteBefore, w, cx)
                }),
                Self::btn("del", "Delete", cx, |t, _, w, cx| t.on_delete(&Delete, w, cx)),
                Self::btn("dup", "Duplicate", cx, |t, _, w, cx| {
                    t.on_duplicate(&Duplicate, w, cx)
                }),
                Self::btn("rotl", "Rot L", cx, |t, _, w, cx| {
                    t.on_rotate_left(&RotateLeft, w, cx)
                }),
                Self::btn("rotr", "Rot R", cx, |t, _, w, cx| {
                    t.on_rotate_right(&RotateRight, w, cx)
                }),
                Self::btn("splitc", "Split Col", cx, |t, _, w, cx| {
                    t.on_split_cols(&SplitColumns, w, cx)
                }),
                Self::btn("splitr", "Split Row", cx, |t, _, w, cx| {
                    t.on_split_rows(&SplitRows, w, cx)
                }),
                Self::btn("splitx", "Split…", cx, |t, _, w, cx| {
                    t.on_split_custom(&SplitCustom, w, cx)
                }),
                Self::btn("crop", "Crop…", cx, |t, _, w, cx| t.on_crop(&CropPages, w, cx)),
                Self::btn("merge", "Merge…", cx, |t, _, w, cx| {
                    t.on_merge(&MergePages, w, cx)
                }),
                Self::btn("rev", "Reverse", cx, |t, _, w, cx| {
                    t.on_reverse(&ReverseOrder, w, cx)
                }),
                Self::btn("swap", "Swap O/E", cx, |t, _, w, cx| {
                    t.on_swap(&SwapOddEven, w, cx)
                }),
                Self::btn("blank", "Blank", cx, |t, _, w, cx| t.on_blank(&AddBlank, w, cx)),
                Self::btn("zi", "Zoom+", cx, |t, _, w, cx| t.on_zoom_in(&ZoomIn, w, cx)),
                Self::btn("zo", "Zoom-", cx, |t, _, w, cx| t.on_zoom_out(&ZoomOut, w, cx)),
                Self::btn("book", "Booklet", cx, |t, _, w, cx| {
                    t.on_booklet_impose(&BookletImpose, w, cx)
                }),
                Self::btn("unbook", "Unbooklet", cx, |t, _, w, cx| {
                    t.on_booklet_unimpose(&BookletUnimpose, w, cx)
                }),
                Self::btn("auto", "Auto Arrange", cx, |t, _, w, cx| {
                    t.on_show_auto_arrange(&ShowAutoArrange, w, cx)
                }),
                Self::btn("help", "Help", cx, |t, _, w, cx| {
                    t.on_show_guide(&ShowGuide, w, cx)
                }),
            ])
    }

    fn render_page_tile(
        &self,
        index: usize,
        page: &Page,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let size = self.tile_size();
        let key = ThumbKey::from_page(page, self.thumb_edge());
        let thumb = self.thumbnails.get(&key).cloned();
        let label = format!("{}", index + 1);
        let border = if selected {
            theme::accent()
        } else {
            theme::border()
        };
        let page_label = format!("p{}", page.page_index);

        let preview = if let Some(img_data) = thumb {
            img(img_data)
                .w(size)
                .h(size)
                .object_fit(ObjectFit::Contain)
                .into_any_element()
        } else {
            div()
                .text_xs()
                .text_color(theme::text_dim())
                .child(page_label)
                .into_any_element()
        };

        div()
            .id(("page", page.id.as_u128() as usize))
            .flex()
            .flex_col()
            .gap_1()
            .p_1()
            .rounded_xl()
            .border_2()
            .border_color(border)
            .bg(theme::surface())
            .shadow_sm()
            .cursor_pointer()
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                let mods = event.modifiers();
                let extend = mods.shift;
                let toggle = mods.secondary(cx);
                this.workspace.select_click(index, extend, toggle);
                this.request_thumbs(window, cx);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    if !this.workspace.selection.contains(&index) {
                        this.workspace.select_click(index, false, false);
                    }
                    cx.notify();
                }),
            )
            .on_drag(index, |idx, _pos, _, cx| cx.new(|_| DragPage(*idx)))
            .on_drop(cx.listener(move |this, from: &usize, window, cx| {
                this.workspace.selection.clear();
                this.workspace.selection.insert(*from);
                this.workspace.move_selection_to(index);
                this.after_mutation(window, cx);
            }))
            .child(
                div()
                    .w(size)
                    .h(size)
                    .bg(rgb(theme::PAGE_BG))
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(preview),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme::text_dim())
                    .text_center()
                    .child(label),
            )
            .into_any_element()
    }

    fn render_guide_modal(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let entries: Vec<_> = toolbar_guide_entries()
            .iter()
            .enumerate()
            .map(|(i, entry)| {
                div()
                    .id(("guide-row", i))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .pb_3()
                    .mb_2()
                    .min_w_0()
                    .border_b_1()
                    .border_color(theme::border())
                    .child(
                        div()
                            .min_w_0()
                            .w_full()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::accent())
                            .whitespace_normal()
                            .child(entry.label.to_string()),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .w_full()
                            .text_sm()
                            .text_color(theme::text())
                            .whitespace_normal()
                            .child(entry.description_my.to_string()),
                    )
                    .into_any_element()
            })
            .collect();

        let content = div()
            .flex()
            .flex_col()
            .gap_3()
            .min_w_0()
            .w_full()
            .h_full()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .justify_between()
                    .gap_3()
                    .min_w_0()
                    .child(Self::modal_title("လမ်းညွှန် — မီနူးခလုတ်များ"))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(theme::text_dim())
                            .child("F1 / ⌘/"),
                    ),
            )
            .child(Self::modal_body_text(
                "အပေါ်ဘားရှိ ခလုတ်တစ်ခုချင်းစီ၏ လုပ်ဆောင်ချက်ကို အောက်တွင် မြန်မာလို ရှင်းပြထားသည်။",
            ))
            .child(
                div()
                    .id("guide-scroll")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_y_scroll()
                    .overflow_x_hidden()
                    .pr_2()
                    .children(entries),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .child(Self::btn_primary("guide-close", "ပိတ်မည်", cx, |this, _, _, cx| {
                        this.dialog = None;
                        this.status =
                            "လမ်းညွှန်ကို ပိတ်ပြီးပါပြီ — Help ဖြင့် ပြန်ဖွင့်နိုင်သည်".into();
                        cx.notify();
                    })),
            )
            .into_any_element();

        Self::modal_shell(560.0, Some(560.0), content)
    }

    fn render_auto_arrange_modal(
        &self,
        ui: &AutoArrangeUi,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let rule_rows: Vec<_> = ui
            .set
            .rules
            .iter()
            .enumerate()
            .map(|(i, rule)| {
                let selected = i == ui.selected_rule;
                let bg = if selected {
                    theme::accent()
                } else {
                    theme::surface()
                };
                let fg = if selected {
                    theme::on_accent()
                } else {
                    theme::text()
                };
                div()
                    .id(("aa-rule", i))
                    .px_2()
                    .py_1()
                    .rounded_lg()
                    .bg(bg)
                    .text_color(fg)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.with_auto_arrange_ui(|ui| ui.selected_rule = i);
                        cx.notify();
                    }))
                    .child(format!("{}. {}", i + 1, rule.name))
                    .into_any_element()
            })
            .collect();

        let steps = ui
            .selected_rule()
            .map(|r| r.steps.clone())
            .unwrap_or_default();
        let take_count = ui.selected_rule().map(|r| r.take_count).unwrap_or(1);
        let step_rows: Vec<_> = steps
            .iter()
            .enumerate()
            .map(|(i, step)| {
                div()
                    .id(("aa-step", i))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_lg()
                    .bg(theme::bg_elevated())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .text_color(theme::text())
                            .whitespace_normal()
                            .child(step.label()),
                    )
                    .child(
                        div()
                            .id(("aa-step-up", i))
                            .px_1()
                            .cursor_pointer()
                            .text_color(theme::text_dim())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.with_auto_arrange_ui(|ui| ui.move_step(i, -1));
                                cx.notify();
                            }))
                            .child("↑"),
                    )
                    .child(
                        div()
                            .id(("aa-step-dn", i))
                            .px_1()
                            .cursor_pointer()
                            .text_color(theme::text_dim())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.with_auto_arrange_ui(|ui| ui.move_step(i, 1));
                                cx.notify();
                            }))
                            .child("↓"),
                    )
                    .child(
                        div()
                            .id(("aa-step-del", i))
                            .px_1()
                            .cursor_pointer()
                            .text_color(rgb(theme::DANGER))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.with_auto_arrange_ui(|ui| ui.remove_step(i));
                                cx.notify();
                            }))
                            .child("×"),
                    )
                    .into_any_element()
            })
            .collect();

        let palette = |id: &'static str,
                       label: &'static str,
                       step: Step,
                       cx: &mut Context<Self>| {
            div()
                .id(id)
                .px_2()
                .py_1()
                .rounded_lg()
                .bg(theme::bg_elevated())
                .border_1()
                .border_color(theme::border())
                .hover(|s| s.bg(theme::surface_hover()))
                .cursor_pointer()
                .text_xs()
                .text_color(theme::text())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let step = step.clone();
                    this.with_auto_arrange_ui(|ui| ui.add_step(step));
                    cx.notify();
                }))
                .child(label)
                .into_any_element()
        };

        let idx = ui.index_draft.max(1);
        let show_help = ui.show_help;
        let running = ui.running;
        let page_count = self.workspace.pages.len();
        let cycle_legend = ui.cycle_legend();
        let page_rule_preview = ui.page_rule_preview(page_count);

        let help_rows: Vec<_> = auto_arrange_guide_entries()
            .iter()
            .enumerate()
            .map(|(i, entry)| {
                div()
                    .id(("aa-help-row", i))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .pb_3()
                    .mb_2()
                    .min_w_0()
                    .border_b_1()
                    .border_color(theme::border())
                    .child(
                        div()
                            .min_w_0()
                            .w_full()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::accent())
                            .whitespace_normal()
                            .child(entry.label.to_string()),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .w_full()
                            .text_sm()
                            .text_color(theme::text())
                            .whitespace_normal()
                            .child(entry.description_my.to_string()),
                    )
                    .into_any_element()
            })
            .collect();

        let saved_chips: Vec<_> = ui
            .saved_names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let name_click = name.clone();
                let label = name.clone();
                div()
                    .id(("aa-saved", i))
                    .px_2()
                    .py_1()
                    .rounded_lg()
                    .bg(theme::bg_elevated())
                    .border_1()
                    .border_color(theme::border())
                    .hover(|s| s.bg(theme::surface_hover()))
                    .cursor_pointer()
                    .text_xs()
                    .text_color(theme::text())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.with_auto_arrange_ui(|ui| ui.load_named(&name_click));
                        cx.notify();
                    }))
                    .child(label)
                    .into_any_element()
            })
            .collect();

        let builder_body = div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_row()
            .gap_3()
            // Left: rules (list first so it gets the vertical space)
            .child(
                div()
                    .w(px(240.))
                    .min_w_0()
                    .min_h_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme::accent())
                            .child("Rules (cycle order)"),
                    )
                    .child(
                        div()
                            .id("aa-rules")
                            .flex_1()
                            .min_h(px(260.))
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .p_1()
                            .rounded_lg()
                            .border_1()
                            .border_color(theme::border())
                            .bg(theme::bg_elevated())
                            .children(if rule_rows.is_empty() {
                                vec![div()
                                    .px_2()
                                    .py_3()
                                    .text_xs()
                                    .text_color(theme::text_dim())
                                    .whitespace_normal()
                                    .child("No rules yet — + Rule or load a preset.")
                                    .into_any_element()]
                            } else {
                                rule_rows
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .child(Self::btn("aa-add-rule", "+ Rule", cx, |t, _, _, cx| {
                                t.with_auto_arrange_ui(|ui| ui.add_rule());
                                cx.notify();
                            }))
                            .child(Self::btn("aa-del-rule", "− Rule", cx, |t, _, _, cx| {
                                t.with_auto_arrange_ui(|ui| ui.remove_selected_rule());
                                cx.notify();
                            }))
                            .child(Self::btn("aa-reset-rules", "Reset", cx, |t, _, _, cx| {
                                t.with_auto_arrange_ui(|ui| ui.reset_rules());
                                t.status = "Auto Arrange rules cleared".into();
                                cx.notify();
                            }))
                            .child(Self::btn("aa-rule-up", "↑", cx, |t, _, _, cx| {
                                t.with_auto_arrange_ui(|ui| ui.move_rule(-1));
                                cx.notify();
                            }))
                            .child(Self::btn("aa-rule-dn", "↓", cx, |t, _, _, cx| {
                                t.with_auto_arrange_ui(|ui| ui.move_rule(1));
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .id("aa-cycle-preview")
                            .max_h(px(72.))
                            .overflow_y_scroll()
                            .min_w_0()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .min_w_0()
                                    .w_full()
                                    .text_xs()
                                    .text_color(theme::text_dim())
                                    .whitespace_normal()
                                    .child(cycle_legend),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .w_full()
                                    .text_xs()
                                    .text_color(theme::accent())
                                    .whitespace_normal()
                                    .child(page_rule_preview),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::text_dim())
                            .child(format!("Take count: {take_count}")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .child(Self::btn("aa-take-1", "Take 1", cx, |t, _, _, cx| {
                                t.with_auto_arrange_ui(|ui| {
                                    if let Some(r) = ui.selected_rule_mut() {
                                        r.take_count = 1;
                                    }
                                });
                                cx.notify();
                            }))
                            .child(Self::btn("aa-take-2", "Take 2", cx, |t, _, _, cx| {
                                t.with_auto_arrange_ui(|ui| {
                                    if let Some(r) = ui.selected_rule_mut() {
                                        r.take_count = 2;
                                    }
                                });
                                cx.notify();
                            })),
                    ),
            )
            // Right: steps + palette
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme::accent())
                            .child("Steps for selected rule"),
                    )
                    .child(
                        div()
                            .id("aa-steps")
                            .flex_1()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .children(step_rows)
                            .when(steps.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_sm()
                                        .text_color(theme::text_dim())
                                        .child(
                                            "အောက်ရှိ palette မှ အဆင့်များ ထည့်ပါ။ အဆင့်မရှိပါက scratch ကို အလိုအလျောက် Emit လုပ်သည်။",
                                        ),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::text_dim())
                            .child(format!(
                                "Extra index (Keep/Delete or Emit/Defer beyond #2): {idx}"
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .children(vec![
                                palette(
                                    "aa-rot-l",
                                    "Rot L",
                                    Step::Rotate { degrees: -90 },
                                    cx,
                                ),
                                palette(
                                    "aa-rot-r",
                                    "Rot R",
                                    Step::Rotate { degrees: 90 },
                                    cx,
                                ),
                                palette(
                                    "aa-rot-180",
                                    "Rot 180",
                                    Step::Rotate { degrees: 180 },
                                    cx,
                                ),
                                palette(
                                    "aa-split-c",
                                    "Split Col",
                                    Step::SplitColumn { parts: 2 },
                                    cx,
                                ),
                                palette(
                                    "aa-split-r",
                                    "Split Row",
                                    Step::SplitRow { parts: 2 },
                                    cx,
                                ),
                                palette("aa-emit", "Emit all", Step::Emit, cx),
                                palette("aa-defer", "Defer all", Step::Defer, cx),
                            ]),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .children(vec![
                                // Always available for every rule (not tied to Idx draft).
                                palette(
                                    "aa-emit-1",
                                    "Emit #1",
                                    Step::EmitIndex { index_1based: 1 },
                                    cx,
                                ),
                                palette(
                                    "aa-emit-2",
                                    "Emit #2",
                                    Step::EmitIndex { index_1based: 2 },
                                    cx,
                                ),
                                palette(
                                    "aa-defer-1",
                                    "Defer #1",
                                    Step::DeferIndex { index_1based: 1 },
                                    cx,
                                ),
                                palette(
                                    "aa-defer-2",
                                    "Defer #2",
                                    Step::DeferIndex { index_1based: 2 },
                                    cx,
                                ),
                                palette(
                                    "aa-keep-1",
                                    "Keep #1",
                                    Step::Keep {
                                        indices_1based: vec![1],
                                    },
                                    cx,
                                ),
                                palette(
                                    "aa-keep-2",
                                    "Keep #2",
                                    Step::Keep {
                                        indices_1based: vec![2],
                                    },
                                    cx,
                                ),
                                palette(
                                    "aa-del-1",
                                    "Delete #1",
                                    Step::Delete {
                                        indices_1based: vec![1],
                                    },
                                    cx,
                                ),
                                palette(
                                    "aa-del-2",
                                    "Delete #2",
                                    Step::Delete {
                                        indices_1based: vec![2],
                                    },
                                    cx,
                                ),
                            ]),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .child(Self::btn("aa-idx-dec", "Idx−", cx, |t, _, _, cx| {
                                t.with_auto_arrange_ui(|ui| {
                                    ui.index_draft = ui.index_draft.saturating_sub(1).max(1);
                                });
                                cx.notify();
                            }))
                            .child(Self::btn("aa-idx-inc", "Idx+", cx, |t, _, _, cx| {
                                t.with_auto_arrange_ui(|ui| {
                                    ui.index_draft = (ui.index_draft + 1).min(99);
                                });
                                cx.notify();
                            }))
                            .child(Self::btn("aa-emit-i", "Emit #", cx, move |t, _, _, cx| {
                                t.with_auto_arrange_ui(|ui| {
                                    let i = ui.index_draft.max(1);
                                    ui.add_step(Step::EmitIndex { index_1based: i });
                                });
                                cx.notify();
                            }))
                            .child(Self::btn("aa-defer-i", "Defer #", cx, move |t, _, _, cx| {
                                t.with_auto_arrange_ui(|ui| {
                                    let i = ui.index_draft.max(1);
                                    ui.add_step(Step::DeferIndex { index_1based: i });
                                });
                                cx.notify();
                            }))
                            .child(Self::btn("aa-keep-i", "Keep #", cx, move |t, _, _, cx| {
                                t.with_auto_arrange_ui(|ui| {
                                    let i = ui.index_draft.max(1);
                                    ui.add_step(Step::Keep {
                                        indices_1based: vec![i],
                                    });
                                });
                                cx.notify();
                            }))
                            .child(Self::btn("aa-del-i", "Delete #", cx, move |t, _, _, cx| {
                                t.with_auto_arrange_ui(|ui| {
                                    let i = ui.index_draft.max(1);
                                    ui.add_step(Step::Delete {
                                        indices_1based: vec![i],
                                    });
                                });
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element();

        let help_body = div()
            .id("aa-help-scroll")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll()
            .overflow_x_hidden()
            .pr_2()
            .children(help_rows)
            .into_any_element();

        let status_line = {
            let is_err = ui.status.contains("failed") || ui.status.contains("Failed");
            let text: SharedString = if ui.status.is_empty() {
                if ui.saved_names.is_empty() {
                    "သိမ်းထားသော RuleSet မရှိသေး — Save ဖြင့် သိမ်းပါ။".into()
                } else {
                    "သိမ်းထားသော စုများ (နှိပ်၍ တင်ရန်):".into()
                }
            } else {
                ui.status.clone().into()
            };
            div()
                .min_w_0()
                .w_full()
                .text_xs()
                .text_color(if is_err {
                    rgb(theme::DANGER)
                } else {
                    theme::text_dim()
                })
                .whitespace_normal()
                .child(text)
        };

        let content = div()
            .relative()
            .flex()
            .flex_col()
            .gap_3()
            .min_w_0()
            .w_full()
            .h_full()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .justify_between()
                    .gap_3()
                    .min_w_0()
                    .child(Self::modal_title(format!("Auto Arrange — {}", ui.set.name)))
                    .child(
                        div()
                            .id("aa-toggle-help")
                            .flex_shrink_0()
                            .px_3()
                            .py_1()
                            .rounded_lg()
                            .bg(if show_help {
                                theme::accent()
                            } else {
                                theme::surface_active()
                            })
                            .cursor_pointer()
                            .text_color(if show_help {
                                theme::on_accent()
                            } else {
                                theme::text()
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.with_auto_arrange_ui(|ui| {
                                    if ui.running {
                                        return;
                                    }
                                    ui.show_help = !ui.show_help;
                                });
                                cx.notify();
                            }))
                            .child(if show_help {
                                "ပြန်သို့"
                            } else {
                                "လမ်းညွှန်"
                            }),
                    ),
            )
            .child(Self::modal_body_text(if show_help {
                "Auto Arrange အတွင်းရှိ လုပ်ဆောင်ချက်များကို မြန်မာလို ရှင်းပြထားသည်။"
            } else {
                "Rules စာရင်းကို ကြည့်/ပြင်ပါ။ Reset ဖြင့် rule အားလုံး ဖျက်နိုင်သည်။ «လမ်းညွှန်» ဖြင့် အသေးစိတ်။"
            }))
            .child(if show_help { help_body } else { builder_body })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .min_w_0()
                    .child(status_line)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap_1()
                            .children(saved_chips),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .justify_end()
                    .child(Self::btn("aa-load-booklet", "Booklet Sheets", cx, |t, _, _, cx| {
                        t.with_auto_arrange_ui(|ui| {
                            ui.set = crate::rules::RuleSet::example_booklet_sheets();
                            ui.selected_rule = 0;
                            ui.show_help = false;
                            ui.status =
                                "Loaded Booklet Sheets (booklet order → merge pairs side-by-side)"
                                    .into();
                        });
                        cx.notify();
                    }))
                    .child(Self::btn("aa-load-unbooklet", "Unbooklet Sheets", cx, |t, _, _, cx| {
                        t.with_auto_arrange_ui(|ui| {
                            ui.set = crate::rules::RuleSet::example_unbooklet_sheets();
                            ui.selected_rule = 0;
                            ui.show_help = false;
                            ui.status =
                                "Loaded Unbooklet Sheets (split print sheets → restore reading order)"
                                    .into();
                        });
                        cx.notify();
                    }))
                    .child(Self::btn("aa-load-ex", "Load Example", cx, |t, _, _, cx| {
                        t.with_auto_arrange_ui(|ui| {
                            ui.set = crate::rules::RuleSet::example_unbound_flip();
                            ui.selected_rule = 0;
                            ui.show_help = false;
                            ui.status = "Loaded Unbound Flip (both rules Emit #2 / Defer #1; even +180°; reverse deferred)".into();
                        });
                        cx.notify();
                    }))
                    .child(Self::btn("aa-load-ul", "Unbound L", cx, |t, _, _, cx| {
                        t.with_auto_arrange_ui(|ui| {
                            ui.set = crate::rules::RuleSet::example_unbound_keep_left();
                            ui.selected_rule = 0;
                            ui.show_help = false;
                            ui.status =
                                "Loaded Unbound Keep Left (Emit #1 at current index, Defer #2 after last page)"
                                    .into();
                        });
                        cx.notify();
                    }))
                    .child(Self::btn("aa-load-ur", "Unbound R", cx, |t, _, _, cx| {
                        t.with_auto_arrange_ui(|ui| {
                            ui.set = crate::rules::RuleSet::example_unbound_keep_right();
                            ui.selected_rule = 0;
                            ui.show_help = false;
                            ui.status =
                                "Loaded Unbound Keep Right (Emit #2 at current index, Defer #1 after last page)"
                                    .into();
                        });
                        cx.notify();
                    }))
                    .child(Self::btn("aa-save", "Save", cx, |t, _, _, cx| {
                        let mut msg = String::new();
                        t.with_auto_arrange_ui(|ui| match save_ruleset(&ui.set) {
                            Ok(path) => {
                                ui.refresh_saved_names();
                                msg = format!("Saved {}", path.display());
                                ui.status = msg.clone();
                            }
                            Err(e) => {
                                msg = format!("Save failed: {e}");
                                ui.status = msg.clone();
                            }
                        });
                        t.status = msg.into();
                        cx.notify();
                    }))
                    .child(Self::btn("aa-delete-set", "Delete Saved", cx, |t, _, _, cx| {
                        t.with_auto_arrange_ui(|ui| {
                            let name = ui.set.name.clone();
                            match delete_ruleset(&name) {
                                Ok(()) => {
                                    ui.refresh_saved_names();
                                    ui.status = format!("Deleted saved set '{name}'");
                                }
                                Err(e) => ui.status = format!("Delete failed: {e}"),
                            }
                        });
                        cx.notify();
                    }))
                    .child(Self::btn_ghost("aa-cancel", "Cancel", cx, |this, _, _, cx| {
                        if matches!(
                            &this.dialog,
                            Some(Dialog::AutoArrange(ui)) if ui.running
                        ) {
                            return;
                        }
                        this.dialog = None;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .id("aa-run")
                            .px_3()
                            .py_2()
                            .rounded_lg()
                            .bg(if running {
                                theme::surface_active()
                            } else {
                                theme::accent()
                            })
                            .cursor_pointer()
                            .text_sm()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(if running {
                                theme::text_dim()
                            } else {
                                theme::on_accent()
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                if matches!(
                                    &this.dialog,
                                    Some(Dialog::AutoArrange(ui)) if ui.running
                                ) {
                                    return;
                                }
                                let set = match &this.dialog {
                                    Some(Dialog::AutoArrange(ui)) => ui.set.clone(),
                                    _ => AutoArrangeUi::new().set,
                                };
                                if let Some(Dialog::AutoArrange(ui)) = &this.dialog {
                                    let _ = save_ruleset(&ui.set);
                                }
                                this.run_auto_arrange_with_rules(&set, window, cx);
                            }))
                            .child(if running {
                                "Running…"
                            } else {
                                "Run (preview in app)"
                            }),
                    ),
            )
            .when(running, |el| {
                el.child(
                    div()
                        .id("aa-loading")
                        .absolute()
                        .inset_0()
                        .rounded_xl()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_3()
                        .bg(theme::overlay())
                        .occlude()
                        .child(
                            div()
                                .px_5()
                                .py_3()
                                .rounded_xl()
                                .bg(theme::surface())
                                .border_1()
                                .border_color(theme::accent())
                                .shadow_lg()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap_2()
                                .max_w(px(320.))
                                .child(
                                    div()
                                        .text_lg()
                                        .text_color(theme::accent())
                                        .whitespace_normal()
                                        .child("လုပ်ဆောင်နေသည်…"),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(theme::text_dim())
                                        .whitespace_normal()
                                        .text_center()
                                        .child("Running Auto Arrange on current PDF"),
                                ),
                        ),
                )
            })
            .into_any_element();

        Self::modal_shell(860.0, Some(720.0), content)
    }

    fn crop_field_mut<'a>(
        left: &'a mut String,
        right: &'a mut String,
        top: &'a mut String,
        bottom: &'a mut String,
        field: CropField,
    ) -> &'a mut String {
        match field {
            CropField::Left => left,
            CropField::Right => right,
            CropField::Top => top,
            CropField::Bottom => bottom,
        }
    }

    fn crop_nudge(&mut self, field: CropField, delta: i32, cx: &mut Context<Self>) {
        let Some(Dialog::Crop {
            left,
            right,
            top,
            bottom,
            focused,
            ..
        }) = &mut self.dialog
        else {
            return;
        };
        *focused = field;
        let draft = Self::crop_field_mut(left, right, top, bottom, field);
        let cur: i32 = draft.parse().unwrap_or(0);
        let next = (cur + delta).clamp(0, 49);
        *draft = next.to_string();
        cx.notify();
    }

    fn crop_set_all(&mut self, pct: i32, cx: &mut Context<Self>) {
        let Some(Dialog::Crop {
            left,
            right,
            top,
            bottom,
            ..
        }) = &mut self.dialog
        else {
            return;
        };
        let s = pct.clamp(0, 49).to_string();
        *left = s.clone();
        *right = s.clone();
        *top = s.clone();
        *bottom = s;
        cx.notify();
    }

    fn crop_type_char(&mut self, ch: char, cx: &mut Context<Self>) {
        let Some(Dialog::Crop {
            left,
            right,
            top,
            bottom,
            focused,
            ..
        }) = &mut self.dialog
        else {
            return;
        };
        if !ch.is_ascii_digit() {
            return;
        }
        let draft = Self::crop_field_mut(left, right, top, bottom, *focused);
        if draft == "0" {
            draft.clear();
        }
        if draft.len() >= 2 {
            return;
        }
        draft.push(ch);
        if let Ok(v) = draft.parse::<i32>() {
            if v > 49 {
                *draft = "49".into();
            }
        }
        cx.notify();
    }

    fn crop_backspace(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Crop {
            left,
            right,
            top,
            bottom,
            focused,
            ..
        }) = &mut self.dialog
        else {
            return;
        };
        let draft = Self::crop_field_mut(left, right, top, bottom, *focused);
        draft.pop();
        if draft.is_empty() {
            *draft = "0".into();
        }
        cx.notify();
    }

    fn render_crop_field_row(
        &self,
        field: CropField,
        value: &str,
        focused: CropField,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let is_focused = field == focused;
        let dec_id: SharedString = format!("crop-{}-dec", field.label()).into();
        let inc_id: SharedString = format!("crop-{}-inc", field.label()).into();
        let field_id: SharedString = format!("crop-{}-field", field.label()).into();
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .min_w_0()
            .w_full()
            .child(
                div()
                    .w(px(72.))
                    .text_sm()
                    .text_color(theme::text_dim())
                    .child(field.label()),
            )
            .child(
                div()
                    .id(dec_id)
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(theme::surface_active())
                    .cursor_pointer()
                    .text_sm()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.crop_nudge(field, -1, cx);
                    }))
                    .child("−"),
            )
            .child(
                div()
                    .id(field_id)
                    .flex_1()
                    .min_w_0()
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .border_1()
                    .border_color(if is_focused {
                        theme::accent()
                    } else {
                        theme::border_strong()
                    })
                    .bg(theme::bg_elevated())
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(Dialog::Crop { focused, .. }) = &mut this.dialog {
                            *focused = field;
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_between()
                            .min_w_0()
                            .child(
                                div()
                                    .text_color(theme::text())
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .child(format!("{value}%")),
                            )
                            .when(is_focused, |el| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .text_color(theme::accent())
                                        .child("type"),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .id(inc_id)
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(theme::surface_active())
                    .cursor_pointer()
                    .text_sm()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.crop_nudge(field, 1, cx);
                    }))
                    .child("+"),
            )
            .into_any_element()
    }

    fn render_crop_modal(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let (left, right, top, bottom, focused, mode) = match &self.dialog {
            Some(Dialog::Crop {
                left,
                right,
                top,
                bottom,
                focused,
                mode,
            }) => (
                left.clone(),
                right.clone(),
                top.clone(),
                bottom.clone(),
                *focused,
                *mode,
            ),
            _ => (
                "0".into(),
                "0".into(),
                "0".into(),
                "0".into(),
                CropField::Left,
                CropMode::Crop,
            ),
        };
        let title = match mode {
            CropMode::Crop => "Crop margins",
            CropMode::Hide => "Hide margins",
        };

        let content = div()
            .flex()
            .flex_col()
            .gap_3()
            .min_w_0()
            .w_full()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if !matches!(&this.dialog, Some(Dialog::Crop { .. })) {
                    return;
                }
                let key = event.keystroke.key.as_str();
                if key == "backspace" || key == "delete" {
                    this.crop_backspace(cx);
                    cx.stop_propagation();
                    return;
                }
                if key.len() == 1 {
                    if let Some(ch) = key.chars().next() {
                        if ch.is_ascii_digit() {
                            this.crop_type_char(ch, cx);
                            cx.stop_propagation();
                        }
                    }
                }
            }))
            .child(Self::modal_title(title))
            .child(Self::modal_body_text(
                "Enter how much to trim from each side (0–49%). Click a field, then type or use − / +.",
            ))
            .child(self.render_crop_field_row(CropField::Left, &left, focused, cx))
            .child(self.render_crop_field_row(CropField::Right, &right, focused, cx))
            .child(self.render_crop_field_row(CropField::Top, &top, focused, cx))
            .child(self.render_crop_field_row(CropField::Bottom, &bottom, focused, cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(Self::btn_ghost("crop-preset-5", "5% all", cx, |this, _, _, cx| {
                        this.crop_set_all(5, cx);
                    }))
                    .child(Self::btn_ghost("crop-preset-10", "10% all", cx, |this, _, _, cx| {
                        this.crop_set_all(10, cx);
                    }))
                    .child(Self::btn_ghost("crop-preset-0", "Reset", cx, |this, _, _, cx| {
                        this.crop_set_all(0, cx);
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .justify_end()
                    .child(Self::btn_ghost("crop-cancel", "Cancel", cx, |this, _, _, cx| {
                        this.dialog = None;
                        cx.notify();
                    }))
                    .child(Self::btn_primary("crop-ok", "Apply", cx, |this, _, window, cx| {
                        this.apply_dialog(window, cx);
                    })),
            )
            .into_any_element();

        Self::modal_shell(460.0, None, content)
    }

    fn render_export_quality_modal(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let content = div()
            .flex()
            .flex_col()
            .gap_3()
            .min_w_0()
            .w_full()
            .child(Self::modal_title("Export quality"))
            .child(Self::modal_body_text(
                "Option 1 keeps full resolution. Option 2 uses lower resolution and JPEG quality for a smaller file.",
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .min_w_0()
                    .child(
                        div()
                            .id("export-opt1")
                            .px_3()
                            .py_3()
                            .rounded_lg()
                            .bg(theme::accent())
                            .cursor_pointer()
                            .text_color(theme::on_accent())
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .whitespace_normal()
                            .min_w_0()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.choose_export_quality(ExportPreset::High, window, cx);
                            }))
                            .child(ExportPreset::High.label()),
                    )
                    .child(
                        div()
                            .id("export-opt2")
                            .px_3()
                            .py_3()
                            .rounded_lg()
                            .bg(theme::surface_hover())
                            .border_1()
                            .border_color(theme::border_strong())
                            .cursor_pointer()
                            .text_color(theme::text())
                            .whitespace_normal()
                            .min_w_0()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.choose_export_quality(ExportPreset::Compact, window, cx);
                            }))
                            .child(ExportPreset::Compact.label()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .child(Self::btn_ghost("export-quality-cancel", "Cancel", cx, |this, _, _, cx| {
                        this.dialog = None;
                        cx.notify();
                    })),
            )
            .into_any_element();

        Self::modal_shell(460.0, None, content)
    }

    fn render_merge_modal(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let selected = match &self.dialog {
            Some(Dialog::Merge { orientation }) => *orientation,
            _ => MergeOrientation::SideBySide,
        };
        let n = self.workspace.selection.len().max(2);

        let option_btn = |id: &'static str,
                          orientation_choice: MergeOrientation,
                          selected: MergeOrientation,
                          cx: &mut Context<Self>| {
            let is_sel = orientation_choice == selected;
            div()
                .id(id)
                .px_3()
                .py_3()
                .rounded_lg()
                .bg(if is_sel {
                    theme::accent()
                } else {
                    theme::surface_hover()
                })
                .when(!is_sel, |el| {
                    el.border_1().border_color(theme::border_strong())
                })
                .cursor_pointer()
                .text_color(if is_sel {
                    theme::on_accent()
                } else {
                    theme::text()
                })
                .font_weight(if is_sel {
                    gpui::FontWeight::MEDIUM
                } else {
                    gpui::FontWeight::NORMAL
                })
                .whitespace_normal()
                .min_w_0()
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(Dialog::Merge { orientation }) = &mut this.dialog {
                        *orientation = orientation_choice;
                    }
                    cx.notify();
                }))
                .child(orientation_choice.label())
        };

        let content = div()
            .flex()
            .flex_col()
            .gap_3()
            .min_w_0()
            .w_full()
            .child(Self::modal_title("Merge pages"))
            .child(Self::modal_body_text(format!(
                "Combine {n} selected pages onto one sheet. Side by side leaves a fold gutter in the middle for booklet printing."
            )))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .min_w_0()
                    .child(option_btn(
                        "merge-side",
                        MergeOrientation::SideBySide,
                        selected,
                        cx,
                    ))
                    .child(option_btn(
                        "merge-stack",
                        MergeOrientation::Stacked,
                        selected,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .justify_end()
                    .child(Self::btn_ghost("merge-cancel", "Cancel", cx, |this, _, _, cx| {
                        this.dialog = None;
                        cx.notify();
                    }))
                    .child(Self::btn_primary("merge-ok", "Merge", cx, |this, _, window, cx| {
                        this.apply_dialog(window, cx);
                    })),
            )
            .into_any_element();

        Self::modal_shell(460.0, None, content)
    }

    fn render_dialog(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(dialog) = &self.dialog else {
            return div().into_any_element();
        };

        if matches!(dialog, Dialog::Guide) {
            return self.render_guide_modal(cx);
        }
        if let Dialog::AutoArrange(ui) = dialog {
            return self.render_auto_arrange_modal(ui, cx);
        }
        if matches!(dialog, Dialog::ExportQuality) {
            return self.render_export_quality_modal(cx);
        }
        if matches!(dialog, Dialog::Merge { .. }) {
            return self.render_merge_modal(cx);
        }
        if matches!(dialog, Dialog::Crop { .. }) {
            return self.render_crop_modal(cx);
        }

        let title = match dialog {
            Dialog::Split { .. } => "Split Pages",
            Dialog::Scale { .. } => "Page Scale",
            Dialog::Message { title, .. } => title.as_str(),
            Dialog::Guide
            | Dialog::AutoArrange(_)
            | Dialog::ExportQuality
            | Dialog::Merge { .. }
            | Dialog::Crop { .. } => unreachable!(),
        };

        let body: SharedString = match dialog {
            Dialog::Split {
                columns, rows, equal, ..
            } => format!(
                "Columns: {columns}  Rows: {rows}  ({})",
                if *equal { "equal" } else { "custom %" }
            )
            .into(),
            Dialog::Scale { percent } => format!("{percent:.0}%").into(),
            Dialog::Message { body, .. } => body.clone().into(),
            Dialog::Guide
            | Dialog::AutoArrange(_)
            | Dialog::ExportQuality
            | Dialog::Merge { .. }
            | Dialog::Crop { .. } => SharedString::default(),
        };

        let content = div()
            .flex()
            .flex_col()
            .gap_3()
            .min_w_0()
            .w_full()
            .child(Self::modal_title(title.to_string()))
            .child(Self::modal_body_text(body))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .justify_end()
                    .child(Self::btn_ghost("dlg-cancel", "Cancel", cx, |this, _, _, cx| {
                        this.dialog = None;
                        cx.notify();
                    }))
                    .child(Self::btn_primary("dlg-ok", "OK", cx, |this, _, window, cx| {
                        this.apply_dialog(window, cx);
                    })),
            )
            .into_any_element();

        Self::modal_shell(440.0, None, content)
    }
}

struct DragPage(usize);

impl Render for DragPage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .bg(theme::accent())
            .text_color(theme::on_accent())
            .rounded_lg()
            .shadow_lg()
            .child(format!("Page {}", self.0 + 1))
    }
}

impl Focusable for AppView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.maybe_start_aa_verify(window, cx);
        self.request_thumbs(window, cx);

        let page_count = self.workspace.pages.len();
        let sel_count = self.workspace.selection.len();
        let dirty = if self.workspace.dirty { " *" } else { "" };
        let aa_running = self.aa_running
            || matches!(&self.dialog, Some(Dialog::AutoArrange(ui)) if ui.running);
        let status = format!(
            "v{APP_VERSION}  |  {}{}  |  {} page(s), {} selected  |  zoom {:.0}%",
            self.status,
            dirty,
            page_count,
            sel_count,
            self.workspace.zoom * 100.0
        );

        let tiles: Vec<_> = self
            .workspace
            .pages
            .iter()
            .enumerate()
            .map(|(i, page)| {
                let selected = self.workspace.selection.contains(&i);
                self.render_page_tile(i, page, selected, cx)
            })
            .collect();

        div()
            .id("pdf-ranger")
            .key_context("PdfRanger")
            .track_focus(&self.focus_handle)
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(theme::bg())
            .text_color(theme::text())
            .on_action(cx.listener(Self::on_open))
            .on_action(cx.listener(Self::on_import))
            .on_action(cx.listener(Self::on_save))
            .on_action(cx.listener(Self::on_save_as))
            .on_action(cx.listener(Self::on_export_sel))
            .on_action(cx.listener(Self::on_undo))
            .on_action(cx.listener(Self::on_redo))
            .on_action(cx.listener(Self::on_cut))
            .on_action(cx.listener(Self::on_copy))
            .on_action(cx.listener(Self::on_paste_after))
            .on_action(cx.listener(Self::on_paste_before))
            .on_action(cx.listener(Self::on_paste_overlay))
            .on_action(cx.listener(Self::on_paste_underlay))
            .on_action(cx.listener(Self::on_delete))
            .on_action(cx.listener(Self::on_duplicate))
            .on_action(cx.listener(Self::on_select_all))
            .on_action(cx.listener(Self::on_rotate_left))
            .on_action(cx.listener(Self::on_rotate_right))
            .on_action(cx.listener(Self::on_split_cols))
            .on_action(cx.listener(Self::on_split_rows))
            .on_action(cx.listener(Self::on_split_custom))
            .on_action(cx.listener(Self::on_crop))
            .on_action(cx.listener(Self::on_hide))
            .on_action(cx.listener(Self::on_merge))
            .on_action(cx.listener(Self::on_reverse))
            .on_action(cx.listener(Self::on_swap))
            .on_action(cx.listener(Self::on_blank))
            .on_action(cx.listener(Self::on_zoom_in))
            .on_action(cx.listener(Self::on_zoom_out))
            .on_action(cx.listener(Self::on_zoom_fit))
            .on_action(cx.listener(Self::on_booklet_impose))
            .on_action(cx.listener(Self::on_booklet_unimpose))
            .on_action(cx.listener(Self::on_show_guide))
            .on_action(cx.listener(Self::on_show_auto_arrange))
            .on_action(cx.listener(Self::on_run_auto_arrange))
            .on_action(cx.listener(Self::on_quit))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                let paths = paths.paths().to_vec();
                this.import_paths(paths, window, cx);
            }))
            .child(self.render_toolbar(cx))
            .child(
                div()
                    .id("page-grid")
                    .flex_1()
                    .overflow_y_scroll()
                    .p_3()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap_3()
                            .children(tiles)
                            .when(page_count == 0, |el| {
                                el.child(
                                    div()
                                        .p_8()
                                        .rounded_xl()
                                        .border_1()
                                        .border_color(theme::border())
                                        .bg(theme::surface())
                                        .text_color(theme::text_dim())
                                        .whitespace_normal()
                                        .child("Drop PDF files here, or click Open."),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .px_3()
                    .py_2()
                    .bg(theme::bg_elevated())
                    .border_t_1()
                    .border_color(theme::border())
                    .text_xs()
                    .text_color(theme::text_dim())
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(status),
            )
            .child(self.render_dialog(cx))
            .when(aa_running, |el| {
                el.child(
                    div()
                        .id("aa-app-loading")
                        .absolute()
                        .inset_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_3()
                        .bg(theme::overlay())
                        .occlude()
                        .child(
                            div()
                                .px_5()
                                .py_3()
                                .rounded_xl()
                                .bg(theme::surface())
                                .border_1()
                                .border_color(theme::accent())
                                .shadow_lg()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap_2()
                                .max_w(px(360.))
                                .child(
                                    div()
                                        .text_lg()
                                        .text_color(theme::accent())
                                        .whitespace_normal()
                                        .child("လုပ်ဆောင်နေသည်…"),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(theme::text_dim())
                                        .whitespace_normal()
                                        .text_center()
                                        .child("Running Auto Arrange on all pages…"),
                                ),
                        ),
                )
            })
    }
}
