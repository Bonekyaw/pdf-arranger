use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tempfile::TempDir;
use uuid::Uuid;

use super::page::Dims;

#[derive(Debug)]
pub struct SourceDoc {
    pub id: Uuid,
    pub original_path: PathBuf,
    pub copy_path: PathBuf,
    pub page_count: u32,
    pub page_sizes: Vec<Dims>,
    pub description: String,
}

#[derive(Debug, Default)]
pub struct SourceRegistry {
    docs: HashMap<Uuid, SourceDoc>,
    /// Keep temp dirs alive for the app lifetime.
    _temp_dirs: Vec<TempDir>,
}

impl SourceRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, id: Uuid) -> Option<&SourceDoc> {
        self.docs.get(&id)
    }

    pub fn path_for(&self, id: Uuid) -> Option<&Path> {
        self.docs.get(&id).map(|d| d.copy_path.as_path())
    }

    pub fn insert(&mut self, doc: SourceDoc, temp_dir: Option<TempDir>) -> Uuid {
        let id = doc.id;
        if let Some(dir) = temp_dir {
            self._temp_dirs.push(dir);
        }
        self.docs.insert(id, doc);
        id
    }

    pub fn len(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }
}
