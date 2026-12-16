use std::collections::{HashSet, VecDeque};

use thiserror::Error;

use crate::model::page::Page;
use crate::rules::model::{Rule, Step};

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("no rules to run")]
    NoRules,
    #[error("rule '{rule}' needs {need} page(s) but only {have} remain in the queue")]
    NotEnoughPages {
        rule: String,
        need: usize,
        have: usize,
    },
    #[error(
        "rule '{rule}': scratch index {index} out of range (scratch has {len} page(s)). Emit/Defer use stable post-split numbers (#1, #2, …) for the whole rule — Emit keeps that page at the current result position; Defer pastes it after the last page"
    )]
    ScratchIndex {
        rule: String,
        index: usize,
        len: usize,
    },
    #[error("rule '{rule}': invalid split parts ({parts})")]
    InvalidSplit { rule: String, parts: usize },
}

/// Snapshot after one rule application (for live in-app preview).
#[derive(Debug, Clone)]
pub struct RunSnapshot {
    pub output: Vec<Page>,
    pub deferred: Vec<Page>,
    pub queue: Vec<Page>,
    pub rule_name: String,
    pub rule_number_1based: usize,
    pub application: usize,
}

impl RunSnapshot {
    /// Live grid order: emitted so far, then still-queued pages, then deferred (end).
    pub fn preview_pages(&self) -> Vec<Page> {
        let mut pages = self.output.clone();
        pages.extend(self.queue.iter().cloned());
        pages.extend(self.deferred.iter().cloned());
        pages
    }
}

/// Result of one [`RunState::step`].
#[derive(Debug, Clone)]
pub enum StepOutcome {
    /// One rule application completed; `output` holds pages emitted so far.
    Progress(RunSnapshot),
    /// Queue empty; final page list (emitted + deferred).
    Done(Vec<Page>),
}

/// Iterative working-queue runner — one rule application per [`Self::step`].
#[derive(Debug, Clone)]
pub struct RunState {
    queue: VecDeque<Page>,
    output: Vec<Page>,
    deferred: Vec<Page>,
    rules: Vec<Rule>,
    rule_idx: usize,
    application: usize,
    reverse_deferred: bool,
}

impl RunState {
    pub fn start(pages: &[Page], rules: &[Rule]) -> Result<Self, EngineError> {
        Self::start_ex(pages, rules, false)
    }

    pub fn start_ex(
        pages: &[Page],
        rules: &[Rule],
        reverse_deferred: bool,
    ) -> Result<Self, EngineError> {
        if rules.is_empty() {
            return Err(EngineError::NoRules);
        }
        Ok(Self {
            queue: pages.iter().cloned().collect(),
            output: Vec::new(),
            deferred: Vec::new(),
            rules: rules.to_vec(),
            rule_idx: 0,
            application: 0,
            reverse_deferred,
        })
    }

    fn finish(&self) -> Vec<Page> {
        let mut done = self.output.clone();
        let mut deferred = self.deferred.clone();
        if self.reverse_deferred {
            deferred.reverse();
        }
        done.extend(deferred);
        done
    }

    /// Apply the next rule once, or finish when the queue is empty.
    pub fn step(&mut self) -> Result<StepOutcome, EngineError> {
        if self.queue.is_empty() {
            return Ok(StepOutcome::Done(self.finish()));
        }

        let ri = self.rule_idx % self.rules.len();
        let rule = self.rules[ri].clone();
        self.rule_idx += 1;
        apply_rule(
            &rule,
            &mut self.queue,
            &mut self.output,
            &mut self.deferred,
        )?;
        self.application += 1;
        Ok(StepOutcome::Progress(RunSnapshot {
            output: self.output.clone(),
            deferred: self.deferred.clone(),
            queue: self.queue.iter().cloned().collect(),
            rule_name: rule.name,
            rule_number_1based: ri + 1,
            application: self.application,
        }))
    }
}

/// Run the rule cycle over `pages` using a working queue.
/// Returns main emitted pages, then any deferred pages at the end.
/// Aborts entirely on error (caller should not apply).
pub fn run(pages: &[Page], rules: &[Rule]) -> Result<Vec<Page>, EngineError> {
    run_ex(pages, rules, false)
}

/// Like [`run`], with optional reverse of the deferred tail (unbound flip).
pub fn run_ex(
    pages: &[Page],
    rules: &[Rule],
    reverse_deferred: bool,
) -> Result<Vec<Page>, EngineError> {
    run_with_progress_ex(pages, rules, reverse_deferred, |_| {})
}

/// Like [`run`], but invokes `on_progress` after every successful rule application
/// so the UI can show pages already processed.
pub fn run_with_progress(
    pages: &[Page],
    rules: &[Rule],
    on_progress: impl FnMut(&RunSnapshot),
) -> Result<Vec<Page>, EngineError> {
    run_with_progress_ex(pages, rules, false, on_progress)
}

pub fn run_with_progress_ex(
    pages: &[Page],
    rules: &[Rule],
    reverse_deferred: bool,
    mut on_progress: impl FnMut(&RunSnapshot),
) -> Result<Vec<Page>, EngineError> {
    if pages.is_empty() {
        // Still require rules so empty+no-rules stays an error for callers that care.
        if rules.is_empty() {
            return Err(EngineError::NoRules);
        }
        return Ok(Vec::new());
    }

    let mut state = RunState::start_ex(pages, rules, reverse_deferred)?;
    loop {
        match state.step()? {
            StepOutcome::Progress(snap) => on_progress(&snap),
            StepOutcome::Done(out) => return Ok(out),
        }
    }
}

fn apply_rule(
    rule: &Rule,
    queue: &mut VecDeque<Page>,
    output: &mut Vec<Page>,
    deferred: &mut Vec<Page>,
) -> Result<(), EngineError> {
    let take = rule.take_count.max(1);
    if queue.len() < take {
        return Err(EngineError::NotEnoughPages {
            rule: rule.name.clone(),
            need: take,
            have: queue.len(),
        });
    }

    let mut scratch: Vec<Page> = Vec::with_capacity(take);
    for _ in 0..take {
        scratch.push(queue.pop_front().unwrap());
    }

    // Emit/Defer mark stable scratch indices (no mid-rule renumbering).
    // Emit → keep at current result position; Defer → paste after the last page
    // (after any pages already deferred earlier in this run).
    let mut emit_idxs: Vec<usize> = Vec::new();
    let mut defer_idxs: Vec<usize> = Vec::new();
    let mut placed_any = false;

    for step in &rule.steps {
        match step {
            Step::Rotate { degrees } => {
                for page in &mut scratch {
                    page.rotate(*degrees);
                }
            }
            Step::SplitColumn { parts } => {
                // Scratch layout changed — prior Emit/Defer marks no longer apply.
                emit_idxs.clear();
                defer_idxs.clear();
                placed_any = false;
                scratch = split_all(&scratch, *parts, true, &rule.name)?;
            }
            Step::SplitRow { parts } => {
                emit_idxs.clear();
                defer_idxs.clear();
                placed_any = false;
                scratch = split_all(&scratch, *parts, false, &rule.name)?;
            }
            Step::Keep { indices_1based } => {
                emit_idxs.clear();
                defer_idxs.clear();
                placed_any = false;
                scratch = pick_keep(&scratch, indices_1based, &rule.name)?;
            }
            Step::Delete { indices_1based } => {
                emit_idxs.clear();
                defer_idxs.clear();
                placed_any = false;
                scratch = pick_delete(&scratch, indices_1based, &rule.name)?;
            }
            Step::Emit => {
                for i in 0..scratch.len() {
                    mark_emit(&mut emit_idxs, &mut defer_idxs, i);
                }
                placed_any = true;
            }
            Step::EmitIndex { index_1based } => {
                let i = to_zero(*index_1based, scratch.len(), &rule.name)?;
                mark_emit(&mut emit_idxs, &mut defer_idxs, i);
                placed_any = true;
            }
            Step::Defer => {
                for i in 0..scratch.len() {
                    mark_defer(&mut emit_idxs, &mut defer_idxs, i);
                }
                placed_any = true;
            }
            Step::DeferIndex { index_1based } => {
                let i = to_zero(*index_1based, scratch.len(), &rule.name)?;
                mark_defer(&mut emit_idxs, &mut defer_idxs, i);
                placed_any = true;
            }
        }
    }

    if !placed_any {
        // No Emit/Defer steps — keep every scratch page at the current position.
        output.extend(scratch);
        return Ok(());
    }

    // Emit in scratch order so kept pages stay in their relative positions.
    let mut emit_sorted = emit_idxs;
    emit_sorted.sort_unstable();
    emit_sorted.dedup();
    for i in emit_sorted {
        output.push(scratch[i].clone());
    }
    // Defer in mark order so each paste goes after the last deferred page.
    let mut seen_defer = HashSet::new();
    for i in defer_idxs {
        if seen_defer.insert(i) {
            deferred.push(scratch[i].clone());
        }
    }

    Ok(())
}

fn mark_emit(emit_idxs: &mut Vec<usize>, defer_idxs: &mut Vec<usize>, idx: usize) {
    defer_idxs.retain(|&x| x != idx);
    if !emit_idxs.contains(&idx) {
        emit_idxs.push(idx);
    }
}

fn mark_defer(emit_idxs: &mut Vec<usize>, defer_idxs: &mut Vec<usize>, idx: usize) {
    emit_idxs.retain(|&x| x != idx);
    if !defer_idxs.contains(&idx) {
        defer_idxs.push(idx);
    }
}

fn split_all(
    scratch: &[Page],
    parts: usize,
    by_column: bool,
    rule: &str,
) -> Result<Vec<Page>, EngineError> {
    if parts == 0 {
        return Err(EngineError::InvalidSplit {
            rule: rule.into(),
            parts,
        });
    }
    let mut out = Vec::new();
    for page in scratch {
        let splits = if by_column {
            page.split_equal_columns(parts)
        } else {
            page.split_equal_rows(parts)
        };
        out.extend(splits);
    }
    Ok(out)
}

fn to_zero(index_1based: usize, len: usize, rule: &str) -> Result<usize, EngineError> {
    if index_1based == 0 || index_1based > len {
        return Err(EngineError::ScratchIndex {
            rule: rule.into(),
            index: index_1based,
            len,
        });
    }
    Ok(index_1based - 1)
}

fn pick_keep(
    scratch: &[Page],
    indices_1based: &[usize],
    rule: &str,
) -> Result<Vec<Page>, EngineError> {
    let mut out = Vec::with_capacity(indices_1based.len());
    for &idx in indices_1based {
        let i = to_zero(idx, scratch.len(), rule)?;
        out.push(scratch[i].clone());
    }
    Ok(out)
}

fn pick_delete(
    scratch: &[Page],
    indices_1based: &[usize],
    rule: &str,
) -> Result<Vec<Page>, EngineError> {
    let mut remove = Vec::new();
    for &idx in indices_1based {
        remove.push(to_zero(idx, scratch.len(), rule)?);
    }
    remove.sort_unstable();
    remove.dedup();
    Ok(scratch
        .iter()
        .enumerate()
        .filter(|(i, _)| !remove.binary_search(i).is_ok())
        .map(|(_, p)| p.clone())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::page::Dims;
    use crate::rules::model::{Rule, RuleSet, Step};
    use uuid::Uuid;

    fn pages(n: u32) -> Vec<Page> {
        let sid = Uuid::new_v4();
        (1..=n)
            .map(|i| Page::new(sid, i, Dims::new(200.0, 100.0), format!("p{i}")))
            .collect()
    }


    #[test]
    fn empty_pages_ok() {
        let set = RuleSet::example_pair();
        let out = run(&[], &set.rules).unwrap();
        assert!(out.is_empty());
    }

    #[test]
    fn no_rules_errors() {
        assert!(matches!(run(&pages(2), &[]), Err(EngineError::NoRules)));
    }

    #[test]
    fn example_unbound_flip_keeps_both_halves() {
        let set = RuleSet::example_unbound_flip();
        let input = pages(2);
        let out = run_ex(&input, &set.rules, set.reverse_deferred).unwrap();
        // Emit + Defer on each spread → 4 pages
        assert_eq!(out.len(), 4);
        // Fronts first: both rules emit #2 (right half in source space)
        assert!((out[0].crop.left - 0.5).abs() < 1e-4);
        assert_eq!(out[0].page_index, 1);
        assert_eq!(out[0].angle.rem_euclid(360), 0);
        assert_eq!(out[1].page_index, 2);
        assert_eq!(out[1].angle.rem_euclid(360), 180);
        assert!((out[1].crop.left - 0.5).abs() < 1e-4);
        // Reversed deferred backs: page 2 back then page 1 back
        assert_eq!(out[2].page_index, 2);
        assert_eq!(out[3].page_index, 1);
    }

    #[test]
    fn unbound_flip_not_interleaved() {
        let set = RuleSet::example_unbound_flip();
        let input = pages(4);
        let out = run_ex(&input, &set.rules, set.reverse_deferred).unwrap();
        assert_eq!(out.len(), 8);

        // First half = ascending fronts from spreads 1..4 (not 1, back, 3, back…)
        assert_eq!(out[0].page_index, 1);
        assert_eq!(out[1].page_index, 2);
        assert_eq!(out[2].page_index, 3);
        assert_eq!(out[3].page_index, 4);
        // All fronts are right halves in source crop space
        assert!((out[0].crop.left - 0.5).abs() < 1e-4);
        assert!((out[1].crop.left - 0.5).abs() < 1e-4);
        assert!((out[2].crop.left - 0.5).abs() < 1e-4);
        assert!((out[3].crop.left - 0.5).abs() < 1e-4);

        // Second half = reversed backs (4,3,2,1)
        assert_eq!(out[4].page_index, 4);
        assert_eq!(out[5].page_index, 3);
        assert_eq!(out[6].page_index, 2);
        assert_eq!(out[7].page_index, 1);

        // Wrong Rule2 (Emit #1 after rot) picks the left/back half on even spreads.
        let wrong = {
            let mut bad = set.clone();
            bad.rules[1].steps = vec![
                Step::Rotate { degrees: 180 },
                Step::SplitColumn { parts: 2 },
                Step::EmitIndex { index_1based: 1 },
                Step::DeferIndex { index_1based: 2 },
            ];
            run_ex(&input, &bad.rules, true).unwrap()
        };
        assert!((wrong[1].crop.left - 0.0).abs() < 1e-4 || wrong[1].crop.left < 0.1);
        assert!((out[1].crop.left - 0.5).abs() < 1e-4);
    }

    #[test]
    fn not_enough_pages_aborts() {
        let rule = Rule {
            id: Uuid::new_v4(),
            name: "NeedTwo".into(),
            take_count: 2,
            steps: vec![Step::Emit],
        };
        let err = run(&pages(1), &[rule]).unwrap_err();
        assert!(matches!(err, EngineError::NotEnoughPages { .. }));
    }

    #[test]
    fn implicit_emit_rotate_only() {
        let rule = Rule {
            id: Uuid::new_v4(),
            name: "Rot".into(),
            take_count: 1,
            steps: vec![Step::Rotate { degrees: 90 }],
        };
        let out = run(&pages(1), &[rule]).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].angle.rem_euclid(360), 90);
    }

    #[test]
    fn cycles_rules() {
        let r1 = Rule {
            id: Uuid::new_v4(),
            name: "R1".into(),
            take_count: 1,
            steps: vec![Step::Emit],
        };
        let r2 = Rule {
            id: Uuid::new_v4(),
            name: "R2".into(),
            take_count: 1,
            steps: vec![Step::Rotate { degrees: 90 }, Step::Emit],
        };
        let out = run(&pages(4), &[r1, r2]).unwrap();
        assert_eq!(out.len(), 4);
        assert_eq!(out[0].angle.rem_euclid(360), 0);
        assert_eq!(out[1].angle.rem_euclid(360), 90);
        assert_eq!(out[2].angle.rem_euclid(360), 0);
        assert_eq!(out[3].angle.rem_euclid(360), 90);
    }

    #[test]
    fn defer_then_emit_keeps_stable_indices() {
        // User rule that used to fail when indices renumbered after Defer.
        let rule = Rule {
            id: Uuid::new_v4(),
            name: "Rule 1".into(),
            take_count: 1,
            steps: vec![
                Step::SplitColumn { parts: 2 },
                Step::DeferIndex { index_1based: 1 },
                Step::EmitIndex { index_1based: 2 },
            ],
        };
        let out = run(&pages(2), &[rule]).unwrap();
        assert_eq!(out.len(), 4);
        // Emit #2 keeps rights at current positions; Defer #1 pastes lefts after the end.
        assert!((out[0].crop.left - 0.5).abs() < 1e-4);
        assert_eq!(out[0].page_index, 1);
        assert!((out[1].crop.left - 0.5).abs() < 1e-4);
        assert_eq!(out[1].page_index, 2);
        assert!((out[2].crop.left - 0.0).abs() < 1e-4);
        assert_eq!(out[2].page_index, 1);
        assert!((out[3].crop.left - 0.0).abs() < 1e-4);
        assert_eq!(out[3].page_index, 2);
    }

    #[test]
    fn unbound_keep_left_defers_rights_to_end() {
        let set = RuleSet::example_unbound_keep_left();
        let input = pages(2);
        let out = run(&input, &set.rules).unwrap();
        assert_eq!(out.len(), 4);
        // Left halves first (crop.left ≈ 0), then right halves (crop.left ≈ 0.5)
        assert!((out[0].crop.left - 0.0).abs() < 1e-4);
        assert_eq!(out[0].page_index, 1);
        assert!((out[1].crop.left - 0.0).abs() < 1e-4);
        assert_eq!(out[1].page_index, 2);
        assert!((out[2].crop.left - 0.5).abs() < 1e-4);
        assert_eq!(out[2].page_index, 1);
        assert!((out[3].crop.left - 0.5).abs() < 1e-4);
        assert_eq!(out[3].page_index, 2);
    }

    #[test]
    fn unbound_keep_right_defers_lefts_to_end() {
        let set = RuleSet::example_unbound_keep_right();
        let input = pages(2);
        let out = run(&input, &set.rules).unwrap();
        assert_eq!(out.len(), 4);
        // Rights first, then lefts
        assert!((out[0].crop.left - 0.5).abs() < 1e-4);
        assert_eq!(out[0].page_index, 1);
        assert!((out[1].crop.left - 0.5).abs() < 1e-4);
        assert_eq!(out[1].page_index, 2);
        assert!((out[2].crop.left - 0.0).abs() < 1e-4);
        assert_eq!(out[2].page_index, 1);
        assert!((out[3].crop.left - 0.0).abs() < 1e-4);
        assert_eq!(out[3].page_index, 2);
    }

    fn page_keys(pages: &[Page]) -> Vec<(u32, i32, u32, u32)> {
        pages
            .iter()
            .map(|p| {
                (
                    p.page_index,
                    p.angle.rem_euclid(360),
                    (p.crop.left * 10_000.0).round() as u32,
                    (p.crop.right * 10_000.0).round() as u32,
                )
            })
            .collect()
    }

    fn run_via_steps(pages: &[Page], rules: &[Rule]) -> Vec<Page> {
        let mut state = RunState::start(pages, rules).unwrap();
        let mut progress_count = 0usize;
        loop {
            match state.step().unwrap() {
                StepOutcome::Progress(_) => progress_count += 1,
                StepOutcome::Done(out) => {
                    assert!(progress_count > 0 || pages.is_empty());
                    return out;
                }
            }
        }
    }

    #[test]
    fn step_matches_run_unbound_keep_right() {
        let set = RuleSet::example_unbound_keep_right();
        let input = pages(3);
        let via_run = run(&input, &set.rules).unwrap();
        let via_step = run_via_steps(&input, &set.rules);
        assert_eq!(page_keys(&via_run), page_keys(&via_step));
    }

    #[test]
    fn unbound_flip_on_sample_pdf_if_present() {
        let path = std::path::PathBuf::from(
            "/Users/phonenyo/Downloads/ဘကြီး စာအုပ်အကြီးများ 3/(၈)facebookဓနယောဂများ.pdf",
        );
        if !path.exists() {
            eprintln!("skip: sample PDF not found");
            return;
        }
        let mut registry = crate::model::SourceRegistry::new();
        let input = match crate::pdf::import::import_pdf(&path, &mut registry) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("skip: could not import sample PDF ({e})");
                return;
            }
        };
        assert_eq!(input.len(), 20);

        let set = RuleSet::example_unbound_flip();
        let out = run_ex(&input, &set.rules, set.reverse_deferred).expect("run flip");
        assert_eq!(out.len(), 40);

        // Fronts: one half from each spread in order 1..20
        for i in 0..20 {
            assert_eq!(out[i].page_index, (i as u32) + 1);
        }
        // Reversed backs: 20..1
        for i in 0..20 {
            assert_eq!(out[20 + i].page_index, 20 - i as u32);
        }
        // All fronts are right halves (source crop); even spreads also rotated 180°
        assert!((out[0].crop.left - 0.5).abs() < 1e-3);
        assert!((out[1].crop.left - 0.5).abs() < 1e-3);
        assert_eq!(out[1].angle.rem_euclid(360), 180);
        assert!((out[4].crop.left - 0.5).abs() < 1e-3);
    }

    #[test]
    fn step_matches_run_cycle_rules() {
        let r1 = Rule {
            id: Uuid::new_v4(),
            name: "R1".into(),
            take_count: 1,
            steps: vec![Step::Emit],
        };
        let r2 = Rule {
            id: Uuid::new_v4(),
            name: "R2".into(),
            take_count: 1,
            steps: vec![Step::Rotate { degrees: 90 }, Step::Emit],
        };
        let rules = vec![r1, r2];
        let input = pages(4);
        let via_run = run(&input, &rules).unwrap();
        let via_step = run_via_steps(&input, &rules);
        assert_eq!(page_keys(&via_run), page_keys(&via_step));
    }
}
