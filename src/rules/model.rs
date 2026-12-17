use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleSet {
    pub name: String,
    pub rules: Vec<Rule>,
    /// When true, deferred pages are reversed before appending (unbound flip scans).
    #[serde(default)]
    pub reverse_deferred: bool,
    /// When true, Auto Arrange ignores Emit/Defer steps and instead booklet-imposes
    /// then merges consecutive pairs side-by-side into print sheets.
    #[serde(default)]
    pub booklet_merge_pairs: bool,
    /// When true, reverse Booklet Sheets: split each print sheet into halves,
    /// then unimpose booklet order back to reading order.
    #[serde(default)]
    pub booklet_unmerge_pairs: bool,
}

impl Default for RuleSet {
    fn default() -> Self {
        Self {
            name: "Default".into(),
            rules: Vec::new(),
            reverse_deferred: false,
            booklet_merge_pairs: false,
            booklet_unmerge_pairs: false,
        }
    }
}

impl RuleSet {
    /// Booklet print sheets: reorder like the Booklet toolbar action, then merge
    /// each pair side-by-side (with fold gutter) into one output page per sheet.
    pub fn example_booklet_sheets() -> Self {
        Self {
            name: "Booklet Sheets".into(),
            reverse_deferred: false,
            booklet_merge_pairs: true,
            booklet_unmerge_pairs: false,
            rules: vec![Rule {
                id: Uuid::new_v4(),
                name: "Booklet order → merge pairs".into(),
                take_count: 1,
                steps: Vec::new(),
            }],
        }
    }

    /// Reverse of [`Self::example_booklet_sheets`]: open a print-version PDF and
    /// restore single-page reading order (split sheets → unimpose booklet).
    pub fn example_unbooklet_sheets() -> Self {
        Self {
            name: "Unbooklet Sheets".into(),
            reverse_deferred: false,
            booklet_merge_pairs: false,
            booklet_unmerge_pairs: true,
            rules: vec![Rule {
                id: Uuid::new_v4(),
                name: "Split pairs → unimpose booklet".into(),
                take_count: 1,
                steps: Vec::new(),
            }],
        }
    }

    /// Unbound flip scan: odd spreads upright, even spreads upside-down.
    /// Emits ascending fronts, defers backs, then reverses deferred so the
    /// back half also reads forward (…, 31, 32, 33) instead of interleaved
    /// (3, 33, 5, 31).
    pub fn example_unbound_flip() -> Self {
        Self {
            name: "Unbound Flip".into(),
            reverse_deferred: true,
            booklet_merge_pairs: false,
            booklet_unmerge_pairs: false,
            rules: vec![
                Rule {
                    id: Uuid::new_v4(),
                    name: "Odd upright".into(),
                    take_count: 1,
                    steps: vec![
                        Step::SplitColumn { parts: 2 },
                        Step::EmitIndex { index_1based: 2 },
                        Step::DeferIndex { index_1based: 1 },
                    ],
                },
                Rule {
                    id: Uuid::new_v4(),
                    name: "Even +180°".into(),
                    take_count: 1,
                    steps: vec![
                        Step::Rotate { degrees: 180 },
                        Step::SplitColumn { parts: 2 },
                        // Crop is in source space; right half (#2) is the next front
                        // page on upside-down spreads (left half is the back).
                        Step::EmitIndex { index_1based: 2 },
                        Step::DeferIndex { index_1based: 1 },
                    ],
                },
            ],
        }
    }

    /// Alias for [`Self::example_unbound_flip`] (Load Example button).
    pub fn example_pair() -> Self {
        Self::example_unbound_flip()
    }

    /// Unbound-book scan: keep left half in place, paste right half after the last page.
    /// Emit/Defer use stable #1/#2 (order of Emit vs Defer does not renumber).
    pub fn example_unbound_keep_left() -> Self {
        Self {
            name: "Unbound Keep Left".into(),
            reverse_deferred: false,
            booklet_merge_pairs: false,
            booklet_unmerge_pairs: false,
            rules: vec![Rule {
                id: Uuid::new_v4(),
                name: "Split keep L, end R".into(),
                take_count: 1,
                steps: vec![
                    Step::SplitColumn { parts: 2 },
                    Step::EmitIndex { index_1based: 1 },
                    Step::DeferIndex { index_1based: 2 },
                ],
            }],
        }
    }

    /// Unbound-book scan: keep right half in place, paste left half after the last page.
    pub fn example_unbound_keep_right() -> Self {
        Self {
            name: "Unbound Keep Right".into(),
            reverse_deferred: false,
            booklet_merge_pairs: false,
            booklet_unmerge_pairs: false,
            rules: vec![Rule {
                id: Uuid::new_v4(),
                name: "Emit right, defer left→end".into(),
                take_count: 1,
                steps: vec![
                    Step::SplitColumn { parts: 2 },
                    Step::EmitIndex { index_1based: 2 },
                    Step::DeferIndex { index_1based: 1 },
                ],
            }],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub id: Uuid,
    pub name: String,
    pub take_count: usize,
    pub steps: Vec<Step>,
}

impl Rule {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            take_count: 1,
            steps: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Step {
    Rotate { degrees: i32 },
    SplitColumn { parts: usize },
    SplitRow { parts: usize },
    Keep { indices_1based: Vec<usize> },
    Delete { indices_1based: Vec<usize> },
    /// Keep all scratch pages at the current result position (stable order).
    Emit,
    /// Keep one scratch page at the current result position (stable #).
    EmitIndex { index_1based: usize },
    /// Paste all scratch pages after the last page (after previously deferred pages).
    Defer,
    /// Paste one scratch page after the last page (after previously deferred pages).
    DeferIndex { index_1based: usize },
}

impl Step {
    pub fn label(&self) -> String {
        match self {
            Step::Rotate { degrees } => format!("Rotate {degrees}°"),
            Step::SplitColumn { parts } => format!("Split Col ×{parts}"),
            Step::SplitRow { parts } => format!("Split Row ×{parts}"),
            Step::Keep { indices_1based } => format!("Keep {:?}", indices_1based),
            Step::Delete { indices_1based } => format!("Delete {:?}", indices_1based),
            Step::Emit => "Emit all".into(),
            Step::EmitIndex { index_1based } => format!("Emit #{index_1based}"),
            Step::Defer => "Defer all".into(),
            Step::DeferIndex { index_1based } => format!("Defer #{index_1based}"),
        }
    }
}
