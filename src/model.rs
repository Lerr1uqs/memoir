use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedDocument {
    pub title: Option<String>,
    pub summary: Option<String>,
    pub source: Option<String>,
    pub tags: Vec<String>,
    pub date: Option<String>,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Memory {
    pub id: String,
    pub title: String,
    pub content: String,
    pub summary: String,
    pub source: String,
    pub tags: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemorySummary {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub source: String,
    pub tags: Vec<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub memory: MemorySummary,
    pub score: f64,
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SearchMatch {
    pub memory: MemorySummary,
    pub score: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddRequest {
    pub title: Option<String>,
    pub summary: Option<String>,
    pub content_path: PathBuf,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateRequest {
    pub title: Option<String>,
    pub summary: Option<String>,
    pub content_path: Option<PathBuf>,
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListOptions {
    pub tags: Vec<String>,
    pub limit: usize,
    pub offset: usize,
}

impl Default for ListOptions {
    fn default() -> Self {
        Self {
            tags: Vec::new(),
            limit: 20,
            offset: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchOptions {
    pub tags: Vec<String>,
    pub limit: usize,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            tags: Vec::new(),
            limit: 20,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportRequest {
    pub dir: PathBuf,
    pub pattern: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportFailure {
    pub path: PathBuf,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportReport {
    pub imported: Vec<String>,
    pub failed: Vec<ImportFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagCount {
    pub tag: String,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stats {
    pub memory_count: usize,
    pub tag_count: usize,
    pub docs_dir: PathBuf,
    pub top_tags: Vec<TagCount>,
}
