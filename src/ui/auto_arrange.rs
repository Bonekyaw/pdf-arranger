//! Auto Arrange modal editing state (visual rule / step builder).

use crate::rules::{Rule, RuleSet, Step, list_rulesets, load_ruleset};

#[derive(Debug, Clone)]
pub struct AutoArrangeUi {
    pub set: RuleSet,
    pub selected_rule: usize,
    /// Draft for EmitIndex / Keep single index fields.
    pub index_draft: usize,
    pub saved_names: Vec<String>,
    pub status: String,
    /// When true, the modal shows the Burmese feature guide instead of the builder.
    pub show_help: bool,
    /// True while Auto Arrange is running (show loading overlay).
    pub running: bool,
}

impl Default for AutoArrangeUi {
    fn default() -> Self {
        Self::new()
    }
}

impl AutoArrangeUi {
    pub fn new() -> Self {
        // Default: booklet order + side-by-side pair merge (print sheets).
        // Load Example / Unbound L/R still available for scan workflows.
        Self {
            set: RuleSet::example_booklet_sheets(),
            selected_rule: 0,
            index_draft: 1,
            saved_names: list_rulesets().unwrap_or_default(),
            status: "Booklet Sheets — Run merges pairs side-by-side after booklet order."
                .into(),
            show_help: false,
            running: false,
        }
    }

    pub fn load_named(&mut self, name: &str) {
        match load_ruleset(name) {
            Ok(set) => {
                self.set = set;
                self.selected_rule = 0;
                self.status = format!("Loaded '{name}'");
            }
            Err(e) => {
                self.status = format!("Load failed: {e}");
            }
        }
    }

    pub fn selected_rule_mut(&mut self) -> Option<&mut Rule> {
        self.set.rules.get_mut(self.selected_rule)
    }

    pub fn selected_rule(&self) -> Option<&Rule> {
        self.set.rules.get(self.selected_rule)
    }

    pub fn add_rule(&mut self) {
        let n = self.set.rules.len() + 1;
        self.set.rules.push(Rule::new(format!("Rule {n}")));
        self.selected_rule = self.set.rules.len() - 1;
    }

    pub fn remove_selected_rule(&mut self) {
        if self.set.rules.is_empty() {
            return;
        }
        self.set.rules.remove(self.selected_rule);
        if self.set.rules.is_empty() {
            self.selected_rule = 0;
        } else if self.selected_rule >= self.set.rules.len() {
            self.selected_rule = self.set.rules.len() - 1;
        }
    }

    /// Clear all rules and booklet/unbooklet special modes (empty custom set).
    pub fn reset_rules(&mut self) {
        self.set = RuleSet {
            name: "Custom".into(),
            rules: Vec::new(),
            reverse_deferred: false,
            booklet_merge_pairs: false,
            booklet_unmerge_pairs: false,
        };
        self.selected_rule = 0;
        self.index_draft = 1;
        self.show_help = false;
        self.status = "Rules cleared — add rules or load a preset.".into();
    }

    pub fn move_rule(&mut self, delta: isize) {
        if self.set.rules.is_empty() {
            return;
        }
        let i = self.selected_rule;
        let j = i as isize + delta;
        if j < 0 || j as usize >= self.set.rules.len() {
            return;
        }
        self.set.rules.swap(i, j as usize);
        self.selected_rule = j as usize;
    }

    pub fn add_step(&mut self, step: Step) {
        if self.set.rules.is_empty() {
            self.add_rule();
            self.status = "Created Rule 1 — step added. Add more rules with + Rule if needed.".into();
        }
        if let Some(rule) = self.selected_rule_mut() {
            rule.steps.push(step);
        }
    }

    pub fn remove_step(&mut self, index: usize) {
        if let Some(rule) = self.selected_rule_mut() {
            if index < rule.steps.len() {
                rule.steps.remove(index);
            }
        }
    }

    pub fn move_step(&mut self, index: usize, delta: isize) {
        let Some(rule) = self.selected_rule_mut() else {
            return;
        };
        let j = index as isize + delta;
        if j < 0 || j as usize >= rule.steps.len() {
            return;
        }
        rule.steps.swap(index, j as usize);
    }

    pub fn refresh_saved_names(&mut self) {
        self.saved_names = list_rulesets().unwrap_or_default();
    }

    /// English cycle legend, e.g. `Cycle: R1 → R2 → R1 → …`.
    pub fn cycle_legend(&self) -> String {
        let n = self.set.rules.len();
        if n == 0 {
            return "Cycle: (no rules)".into();
        }
        if n == 1 {
            return "Cycle: R1 → R1 → … (one rule, every page)".into();
        }
        let mut parts: Vec<String> = (1..=n).map(|i| format!("R{i}")).collect();
        // Show one full period then the start of the next to make looping obvious.
        parts.push("R1".into());
        format!("Cycle: {} → …", parts.join(" → "))
    }

    /// Compact page→rule preview for the first applications over `page_count` queue pages.
    pub fn page_rule_preview(&self, page_count: usize) -> String {
        let rules = &self.set.rules;
        if rules.is_empty() {
            return "p→rule: add rules to preview".into();
        }
        if page_count == 0 {
            let names: Vec<String> = rules
                .iter()
                .enumerate()
                .map(|(i, r)| format!("R{}={}", i + 1, r.name))
                .collect();
            return format!("Open a PDF to preview p→rule. Rules: {}", names.join(", "));
        }

        const MAX_SLOTS: usize = 12;
        let mut remaining = page_count;
        let mut page_cursor = 1usize; // 1-based queue slot
        let mut rule_idx = 0usize;
        let mut slots = Vec::new();

        while remaining > 0 && slots.len() < MAX_SLOTS {
            let rule = &rules[rule_idx % rules.len()];
            let take = rule.take_count.max(1);
            if remaining < take {
                slots.push(format!(
                    "p{page_cursor}…→R{} (need {take}, have {remaining})",
                    rule_idx % rules.len() + 1
                ));
                break;
            }
            if take == 1 {
                slots.push(format!("p{page_cursor}→R{}", rule_idx % rules.len() + 1));
            } else {
                let end = page_cursor + take - 1;
                slots.push(format!(
                    "p{page_cursor}–{end}→R{}",
                    rule_idx % rules.len() + 1
                ));
            }
            page_cursor += take;
            remaining -= take;
            rule_idx += 1;
        }

        let mut s = slots.join(", ");
        if remaining > 0 && slots.len() >= MAX_SLOTS {
            s.push_str(", …");
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{Rule, Step};
    use uuid::Uuid;

    #[test]
    fn cycle_legend_two_rules() {
        let mut ui = AutoArrangeUi::new();
        ui.set.rules = vec![
            Rule::new("A"),
            Rule {
                id: Uuid::new_v4(),
                name: "B".into(),
                take_count: 1,
                steps: vec![Step::Emit],
            },
        ];
        let legend = ui.cycle_legend();
        assert!(legend.contains("R1 → R2 → R1"));
    }

    #[test]
    fn page_rule_preview_alternates() {
        let mut ui = AutoArrangeUi::new();
        ui.set.rules = vec![Rule::new("A"), Rule::new("B")];
        let preview = ui.page_rule_preview(4);
        assert!(preview.contains("p1→R1"));
        assert!(preview.contains("p2→R2"));
        assert!(preview.contains("p3→R1"));
        assert!(preview.contains("p4→R2"));
    }
}
