use std::fmt;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frontmatter {
    pub title: String,
    pub date: String,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedMemoryFile {
    pub frontmatter: Frontmatter,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryEntry {
    pub title: String,
    pub id: String,
    pub path: PathBuf,
    pub summary: String,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub entry: MemoryEntry,
    pub score: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddRequest {
    pub filepath: PathBuf,
    pub title: String,
    pub summary: Option<String>,
    pub date: Option<String>,
    pub category: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateRequest {
    pub title: Option<String>,
    pub summary: Option<String>,
    pub clear_summary: bool,
    pub date: Option<String>,
    pub category: Option<String>,
    pub clear_category: bool,
    pub filepath: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SortBy {
    Date,
    Title,
    Path,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListOptions {
    pub limit: usize,
    pub category: Option<String>,
    pub sort_by: SortBy,
}

impl Default for ListOptions {
    fn default() -> Self {
        Self {
            limit: 20,
            category: None,
            sort_by: SortBy::Date,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchOptions {
    pub keywords: Vec<String>,
    pub limit: usize,
    pub category: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckIssue {
    pub path: String,
    pub field: String,
    pub message: String,
    pub line: Option<usize>,
    pub column: Option<usize>,
}

impl CheckIssue {
    pub fn new(
        path: impl Into<String>,
        field: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            path: path.into(),
            field: field.into(),
            message: message.into(),
            line: None,
            column: None,
        }
    }

    pub fn with_location(mut self, line: Option<usize>, column: Option<usize>) -> Self {
        self.line = line;
        self.column = column;
        self
    }
}

impl fmt::Display for CheckIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ERROR path={} field={}{} message={}",
            self.path,
            self.field,
            format_location(self.line, self.column),
            self.message
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CheckReport {
    pub checked_files: usize,
    pub issues: Vec<CheckIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueList(pub Vec<CheckIssue>);

impl fmt::Display for IssueList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, issue) in self.0.iter().enumerate() {
            if index > 0 {
                writeln!(f)?;
            }
            write!(f, "{issue}")?;
        }
        Ok(())
    }
}

fn format_location(line: Option<usize>, column: Option<usize>) -> String {
    match (line, column) {
        (Some(line), Some(column)) => format!(" line={line} column={column}"),
        (Some(line), None) => format!(" line={line}"),
        (None, Some(column)) => format!(" column={column}"),
        (None, None) => String::new(),
    }
}
