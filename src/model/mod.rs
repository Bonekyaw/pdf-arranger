pub mod document;
pub mod page;
pub mod workspace;

pub use document::{SourceDoc, SourceRegistry};
pub use page::{Dims, Page, Sides, equal_splits, percent_splits};
pub use workspace::{PasteMode, Workspace};
