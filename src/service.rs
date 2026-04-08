use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use chrono::Local;
use pathdiff::diff_paths;
use uuid::Uuid;
use walkdir::WalkDir;

use crate::error::{MemoirError, Result};
use crate::frontmatter::{
    generate_summary, parse_memory_text, read_utf8_file, render_memory_file, validate_date,
};
use crate::model::{
    AddRequest, CheckIssue, CheckReport, Frontmatter, IssueList, ListOptions, MemoryEntry,
    SearchHit, SearchOptions, SortBy, UpdateRequest,
};

const SHORT_ID_LEN: usize = 8;

#[derive(Debug)]
pub struct MemoirService {
    root: PathBuf,
    cwd: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StoredMemory {
    id: String,
    title: String,
    date: String,
    summary: Option<String>,
    body: String,
    category: Option<String>,
    absolute_path: PathBuf,
    display_path: PathBuf,
}

impl StoredMemory {
    fn to_entry(&self) -> MemoryEntry {
        MemoryEntry {
            title: self.title.clone(),
            id: self.id.clone(),
            path: self.display_path.clone(),
            summary: display_summary(self.summary.as_deref(), &self.body),
            date: self.date.clone(),
        }
    }
}

impl MemoirService {
    pub fn init(root: impl AsRef<Path>) -> Result<Self> {
        let service = Self::from_root(root)?;
        fs::create_dir_all(&service.root).map_err(|err| MemoirError::io(&service.root, err))?;
        Ok(service)
    }

    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let service = Self::from_root(root)?;
        if !service.root.exists() {
            return Err(MemoirError::RootNotFound {
                root: service.root.clone(),
            });
        }
        if !service.root.is_dir() {
            return Err(MemoirError::RootNotDirectory {
                root: service.root.clone(),
            });
        }
        Ok(service)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn add(&self, request: AddRequest) -> Result<MemoryEntry> {
        let title = normalize_title(&request.title)?;
        let date = match request.date {
            Some(date) => validate_date(&date)?,
            None => current_timestamp(),
        };
        let category = normalize_category(request.category)?;
        let body = read_utf8_file(&request.filepath)?;
        let id = self.generate_id()?;
        let target_path = self.target_path(&id, category.as_deref());
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent).map_err(|err| MemoirError::io(parent, err))?;
        }

        let frontmatter = Frontmatter {
            title: title.clone(),
            date: date.clone(),
            summary: request.summary.map(|value| value.trim().to_string()),
        };
        let rendered = render_memory_file(&frontmatter, &body);
        fs::write(&target_path, rendered).map_err(|err| MemoirError::io(&target_path, err))?;

        Ok(StoredMemory {
            id,
            title,
            date,
            summary: frontmatter.summary,
            body,
            category,
            absolute_path: target_path.clone(),
            display_path: self.display_path(&target_path),
        }
        .to_entry())
    }

    pub fn remove(&self, id: &str) -> Result<MemoryEntry> {
        let path = self.resolve_unique_path_by_id(id)?;
        let memory = self.load_target(&path)?;
        fs::remove_file(&path).map_err(|err| MemoirError::io(&path, err))?;
        Ok(memory.to_entry())
    }

    pub fn list(&self, options: ListOptions) -> Result<Vec<MemoryEntry>> {
        let category = normalize_category(options.category)?;
        let mut documents = self.scan_documents_strict()?;
        documents.retain(|document| category_matches(document.category.as_deref(), category.as_deref()));
        sort_documents(&mut documents, options.sort_by);
        if documents.len() > options.limit {
            documents.truncate(options.limit);
        }
        Ok(documents.into_iter().map(|document| document.to_entry()).collect())
    }

    pub fn update(&self, id: &str, request: UpdateRequest) -> Result<MemoryEntry> {
        if request.clear_summary && request.summary.is_some() {
            return Err(MemoirError::ConflictingOptions {
                first: "--summary",
                second: "--clear-summary",
            });
        }
        if request.clear_category && request.category.is_some() {
            return Err(MemoirError::ConflictingOptions {
                first: "--category",
                second: "--clear-category",
            });
        }

        let path = self.resolve_unique_path_by_id(id)?;
        let memory = self.load_target(&path)?;

        let title = match request.title {
            Some(title) => normalize_title(&title)?,
            None => memory.title.clone(),
        };

        let summary = if request.clear_summary {
            None
        } else if let Some(summary) = request.summary {
            Some(summary.trim().to_string())
        } else {
            memory.summary.clone()
        };

        let date = match request.date {
            Some(date) => validate_date(&date)?,
            None => memory.date.clone(),
        };

        let category = if request.clear_category {
            None
        } else if let Some(category) = request.category {
            normalize_category(Some(category))?
        } else {
            memory.category.clone()
        };

        let body = if let Some(filepath) = request.filepath {
            read_utf8_file(&filepath)?
        } else {
            memory.body.clone()
        };

        if title == memory.title
            && summary == memory.summary
            && date == memory.date
            && category == memory.category
            && body == memory.body
        {
            return Err(MemoirError::EmptyUpdate);
        }

        let target_path = self.target_path(&memory.id, category.as_deref());
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent).map_err(|err| MemoirError::io(parent, err))?;
        }

        let rendered = render_memory_file(
            &Frontmatter {
                title: title.clone(),
                date: date.clone(),
                summary: summary.clone(),
            },
            &body,
        );
        fs::write(&target_path, rendered).map_err(|err| MemoirError::io(&target_path, err))?;
        if target_path != memory.absolute_path {
            fs::remove_file(&memory.absolute_path)
                .map_err(|err| MemoirError::io(&memory.absolute_path, err))?;
        }

        Ok(StoredMemory {
            id: memory.id,
            title,
            date,
            summary,
            body,
            category,
            absolute_path: target_path.clone(),
            display_path: self.display_path(&target_path),
        }
        .to_entry())
    }

    pub fn search(&self, options: SearchOptions) -> Result<Vec<SearchHit>> {
        let category = normalize_category(options.category)?;
        let keywords = normalize_keywords(options.keywords)?;
        let documents = self.scan_documents_strict()?;
        let mut matches = documents
            .into_iter()
            .filter(|document| category_matches(document.category.as_deref(), category.as_deref()))
            .filter_map(|document| {
                let score = score_body(&document.body, &keywords);
                if score == 0 {
                    None
                } else {
                    Some((document, score))
                }
            })
            .collect::<Vec<_>>();

        matches.sort_by(|(left, left_score), (right, right_score)| {
            right_score
                .cmp(left_score)
                .then_with(|| left.display_path.cmp(&right.display_path))
        });
        if matches.len() > options.limit {
            matches.truncate(options.limit);
        }

        Ok(matches
            .into_iter()
            .map(|(document, score)| SearchHit {
                entry: document.to_entry(),
                score,
            })
            .collect())
    }

    pub fn check(&self) -> Result<CheckReport> {
        let (documents, mut issues, checked_files) = self.scan_documents_collect_issues()?;
        let _ = documents;
        issues.sort_by(|left, right| {
            left.path
                .cmp(&right.path)
                .then_with(|| left.field.cmp(&right.field))
                .then_with(|| left.message.cmp(&right.message))
        });
        Ok(CheckReport {
            checked_files,
            issues,
        })
    }

    fn from_root(root: impl AsRef<Path>) -> Result<Self> {
        let cwd = std::env::current_dir().map_err(|err| MemoirError::io(".", err))?;
        Ok(Self::from_root_with_cwd(root.as_ref(), &cwd))
    }

    fn from_root_with_cwd(root: &Path, cwd: &Path) -> Self {
        let root = absolutize(cwd, root);
        Self {
            root,
            cwd: cwd.to_path_buf(),
        }
    }

    fn generate_id(&self) -> Result<String> {
        let mut seen = BTreeSet::new();
        for path in self.memory_paths()? {
            if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
                seen.insert(stem.to_string());
            }
        }
        for _ in 0..8 {
            let candidate = short_id();
            if !seen.contains(&candidate) {
                return Ok(candidate);
            }
        }
        Ok(short_id())
    }

    fn scan_documents_strict(&self) -> Result<Vec<StoredMemory>> {
        let (documents, issues, _checked_files) = self.scan_documents_collect_issues()?;
        if issues.is_empty() {
            Ok(documents)
        } else {
            Err(MemoirError::ValidationFailed(IssueList(issues)))
        }
    }

    fn scan_documents_collect_issues(&self) -> Result<(Vec<StoredMemory>, Vec<CheckIssue>, usize)> {
        let paths = self.memory_paths()?;
        let mut documents = Vec::new();
        let mut issues = Vec::new();
        let mut seen_ids = BTreeMap::<String, String>::new();

        for path in &paths {
            let display_path = self.display_path(path);
            let display_path_string = path_to_string(&display_path);

            let mut maybe_id = None;
            match self.id_from_path(path, &display_path_string) {
                Ok(id) => {
                    if let Some(first_seen) = seen_ids.insert(id.clone(), display_path_string.clone())
                    {
                        issues.push(CheckIssue::new(
                            display_path_string.clone(),
                            "id",
                            format!("duplicate id: {id}; first seen at {first_seen}"),
                        ));
                    }
                    maybe_id = Some(id);
                }
                Err(issue) => issues.push(issue),
            }

            let category = match self.category_from_path(path, &display_path_string) {
                Ok(category) => category,
                Err(issue) => {
                    issues.push(issue);
                    continue;
                }
            };

            let raw = match read_utf8_file(path) {
                Ok(raw) => raw,
                Err(MemoirError::InvalidUtf8 { .. }) => {
                    issues.push(CheckIssue::new(
                        display_path_string.clone(),
                        "encoding",
                        "file is not valid UTF-8",
                    ));
                    continue;
                }
                Err(err) => return Err(err),
            };

            let parsed = match parse_memory_text(&raw, &display_path_string) {
                Ok(parsed) => parsed,
                Err(issue) => {
                    issues.push(issue);
                    continue;
                }
            };

            if let Some(id) = maybe_id {
                documents.push(StoredMemory {
                    id,
                    title: parsed.frontmatter.title,
                    date: parsed.frontmatter.date,
                    summary: parsed.frontmatter.summary,
                    body: parsed.body,
                    category,
                    absolute_path: path.clone(),
                    display_path,
                });
            }
        }

        Ok((documents, issues, paths.len()))
    }

    fn resolve_unique_path_by_id(&self, id: &str) -> Result<PathBuf> {
        validate_id(id)?;
        let matches = self
            .memory_paths()?
            .into_iter()
            .filter(|path| {
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .map(|stem| stem == id)
                    .unwrap_or(false)
            })
            .collect::<Vec<_>>();

        match matches.as_slice() {
            [] => Err(MemoirError::MemoryNotFound {
                id: id.to_string(),
            }),
            [path] => Ok(path.clone()),
            many => {
                let issues = many
                    .iter()
                    .skip(1)
                    .map(|path| {
                        CheckIssue::new(
                            path_to_string(self.display_path(path)),
                            "id",
                            format!(
                                "duplicate id: {id}; first seen at {}",
                                path_to_string(self.display_path(&many[0]))
                            ),
                        )
                    })
                    .collect::<Vec<_>>();
                Err(MemoirError::ValidationFailed(IssueList(issues)))
            }
        }
    }

    fn load_target(&self, path: &Path) -> Result<StoredMemory> {
        let display_path = self.display_path(path);
        let display_path_string = path_to_string(&display_path);
        let id = self.id_from_path(path, &display_path_string).map_err(single_issue)?;
        let category = self
            .category_from_path(path, &display_path_string)
            .map_err(single_issue)?;
        let raw = read_utf8_file(path)?;
        let parsed = parse_memory_text(&raw, &display_path_string).map_err(single_issue)?;

        Ok(StoredMemory {
            id,
            title: parsed.frontmatter.title,
            date: parsed.frontmatter.date,
            summary: parsed.frontmatter.summary,
            body: parsed.body,
            category,
            absolute_path: path.to_path_buf(),
            display_path,
        })
    }

    fn memory_paths(&self) -> Result<Vec<PathBuf>> {
        if !self.root.exists() {
            return Err(MemoirError::RootNotFound {
                root: self.root.clone(),
            });
        }
        if !self.root.is_dir() {
            return Err(MemoirError::RootNotDirectory {
                root: self.root.clone(),
            });
        }

        let mut paths = Vec::new();
        for entry in WalkDir::new(&self.root) {
            let entry = entry.map_err(|err| MemoirError::io(&self.root, io_error(err)))?;
            if !entry.file_type().is_file() {
                continue;
            }
            if entry.path().extension().and_then(|ext| ext.to_str()) != Some("md") {
                continue;
            }
            paths.push(entry.path().to_path_buf());
        }
        paths.sort();
        Ok(paths)
    }

    fn id_from_path(&self, path: &Path, display_path: &str) -> std::result::Result<String, CheckIssue> {
        let stem = path.file_stem().and_then(|stem| stem.to_str()).ok_or_else(|| {
            CheckIssue::new(display_path, "id", "file stem is not valid UTF-8")
        })?;
        validate_id(stem).map_err(|_| {
            CheckIssue::new(display_path, "id", "file stem is not a valid UUID")
        })?;
        Ok(stem.to_string())
    }

    fn category_from_path(
        &self,
        path: &Path,
        display_path: &str,
    ) -> std::result::Result<Option<String>, CheckIssue> {
        let relative = path.strip_prefix(&self.root).map_err(|_| {
            CheckIssue::new(display_path, "path", "file is outside the memoir root")
        })?;
        let Some(parent) = relative.parent() else {
            return Ok(None);
        };
        if parent.as_os_str().is_empty() {
            return Ok(None);
        }

        let mut segments = Vec::new();
        for component in parent.components() {
            match component {
                Component::Normal(segment) => {
                    let segment = segment.to_string_lossy();
                    validate_category_segment(&segment).map_err(|_| {
                        CheckIssue::new(
                            display_path,
                            "category",
                            format!("invalid category segment: {segment}"),
                        )
                    })?;
                    segments.push(segment.into_owned());
                }
                _ => {
                    return Err(CheckIssue::new(
                        display_path,
                        "category",
                        "category path must only contain normal path segments",
                    ));
                }
            }
        }

        if segments.is_empty() {
            Ok(None)
        } else {
            Ok(Some(segments.join("/")))
        }
    }

    fn target_path(&self, id: &str, category: Option<&str>) -> PathBuf {
        let mut path = self.root.clone();
        if let Some(category) = category {
            for segment in category.split('/') {
                path.push(segment);
            }
        }
        path.push(format!("{id}.md"));
        path
    }

    fn display_path(&self, path: &Path) -> PathBuf {
        diff_paths(path, &self.cwd).unwrap_or_else(|| path.to_path_buf())
    }
}

fn single_issue(issue: CheckIssue) -> MemoirError {
    MemoirError::ValidationFailed(IssueList(vec![issue]))
}

fn io_error(err: walkdir::Error) -> std::io::Error {
    err.into_io_error()
        .unwrap_or_else(|| std::io::Error::other("walkdir traversal error"))
}

fn absolutize(base: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

fn current_timestamp() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn normalize_title(value: &str) -> Result<String> {
    let title = value.trim();
    if title.is_empty() {
        return Err(MemoirError::EmptyTitle);
    }
    Ok(title.to_string())
}

fn normalize_keywords(keywords: Vec<String>) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for keyword in keywords {
        let trimmed = keyword.trim().to_lowercase();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.clone()) {
            out.push(trimmed);
        }
    }
    if out.is_empty() {
        return Err(MemoirError::EmptyKeywords);
    }
    Ok(out)
}

fn normalize_category(value: Option<String>) -> Result<Option<String>> {
    let Some(value) = value else {
        return Ok(None);
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.starts_with('/') || trimmed.ends_with('/') || trimmed.contains("//") {
        return Err(MemoirError::InvalidCategory {
            value: value.to_string(),
        });
    }
    let segments = trimmed.split('/').collect::<Vec<_>>();
    if segments.is_empty() {
        return Ok(None);
    }
    for segment in &segments {
        validate_category_segment(segment)?;
    }
    Ok(Some(segments.join("/")))
}

fn validate_category_segment(segment: &str) -> Result<()> {
    if segment.is_empty() || matches!(segment, "." | "..") {
        return Err(MemoirError::InvalidCategory {
            value: segment.to_string(),
        });
    }
    if !segment
        .chars()
        .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
    {
        return Err(MemoirError::InvalidCategory {
            value: segment.to_string(),
        });
    }
    Ok(())
}

fn validate_id(id: &str) -> Result<()> {
    if id.len() != SHORT_ID_LEN
        || !id
            .chars()
            .all(|ch| ch.is_ascii_digit() || ('a'..='f').contains(&ch))
    {
        return Err(MemoirError::InvalidId { id: id.to_string() });
    }
    Ok(())
}

fn short_id() -> String {
    Uuid::new_v4()
        .simple()
        .to_string()
        .chars()
        .take(SHORT_ID_LEN)
        .collect()
}

fn sort_documents(documents: &mut [StoredMemory], sort_by: SortBy) {
    match sort_by {
        SortBy::Date => documents.sort_by(|left, right| {
            right
                .date
                .cmp(&left.date)
                .then_with(|| left.display_path.cmp(&right.display_path))
        }),
        SortBy::Title => documents.sort_by(|left, right| {
            left.title
                .to_lowercase()
                .cmp(&right.title.to_lowercase())
                .then_with(|| left.display_path.cmp(&right.display_path))
        }),
        SortBy::Path => documents.sort_by(|left, right| left.display_path.cmp(&right.display_path)),
    }
}

fn category_matches(document_category: Option<&str>, filter: Option<&str>) -> bool {
    match filter {
        None => true,
        Some(filter) => match document_category {
            Some(category) => category == filter || category.starts_with(&format!("{filter}/")),
            None => false,
        },
    }
}

fn display_summary(summary: Option<&str>, body: &str) -> String {
    match summary {
        Some(summary) if !summary.trim().is_empty() => summary.trim().to_string(),
        _ => generate_summary(body),
    }
}

fn score_body(body: &str, keywords: &[String]) -> usize {
    let lowered = body.to_lowercase();
    keywords
        .iter()
        .map(|keyword| lowered.match_indices(keyword).count())
        .sum()
}

fn path_to_string(path: impl AsRef<Path>) -> String {
    path.as_ref().to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;

    fn is_short_id(value: &str) -> bool {
        value.len() == SHORT_ID_LEN
            && value
                .chars()
                .all(|ch| ch.is_ascii_digit() || ('a'..='f').contains(&ch))
    }

    fn init_service(dir: &Path) -> MemoirService {
        let service = MemoirService::from_root_with_cwd(Path::new(".memoir"), dir);
        fs::create_dir_all(service.root()).unwrap();
        service
    }

    #[test]
    fn init_creates_root_directory() {
        let dir = tempdir().unwrap();
        let service = init_service(dir.path());
        assert!(service.root().ends_with(".memoir"));
        assert!(dir.path().join(".memoir").is_dir());
    }

    #[test]
    fn add_creates_uuid_named_file_under_category() {
        let dir = tempdir().unwrap();
        let source = dir.path().join("source.md");
        fs::write(&source, "---\nignored: yes\n---\nbody from source").unwrap();

        let service = init_service(dir.path());
        let entry = service
            .add(AddRequest {
                filepath: source.clone(),
                title: "Memory title".to_string(),
                summary: Some("short summary".to_string()),
                date: Some("2026-04-08 21:00:00".to_string()),
                category: Some("security/binary".to_string()),
            })
            .unwrap();

        assert!(is_short_id(&entry.id));
        assert!(entry.path.starts_with(".memoir/security/binary"));
        let stored = fs::read_to_string(dir.path().join(&entry.path)).unwrap();
        assert!(stored.contains("title: Memory title"));
        assert!(stored.contains("summary: short summary"));
        assert!(stored.contains("body from source"));
        assert!(stored.contains("ignored: yes"));
    }

    #[test]
    fn list_filters_by_category_and_sorts() {
        let dir = tempdir().unwrap();
        let alpha = dir.path().join("alpha.md");
        let beta = dir.path().join("beta.md");
        let gamma = dir.path().join("gamma.md");
        fs::write(&alpha, "alpha body").unwrap();
        fs::write(&beta, "beta body").unwrap();
        fs::write(&gamma, "gamma body").unwrap();

        let service = init_service(dir.path());
        service
            .add(AddRequest {
                filepath: alpha.clone(),
                title: "Zulu".to_string(),
                summary: None,
                date: Some("2026-04-08 21:00:00".to_string()),
                category: Some("cat/a".to_string()),
            })
            .unwrap();
        service
            .add(AddRequest {
                filepath: beta.clone(),
                title: "Alpha".to_string(),
                summary: None,
                date: Some("2026-04-08 22:00:00".to_string()),
                category: Some("cat/a/deep".to_string()),
            })
            .unwrap();
        service
            .add(AddRequest {
                filepath: gamma.clone(),
                title: "Middle".to_string(),
                summary: None,
                date: Some("2026-04-08 20:00:00".to_string()),
                category: Some("cat/b".to_string()),
            })
            .unwrap();

        let by_category = service
            .list(ListOptions {
                limit: 20,
                category: Some("cat/a".to_string()),
                sort_by: SortBy::Date,
            })
            .unwrap();
        assert_eq!(by_category.len(), 2);
        assert_eq!(by_category[0].title, "Alpha");

        let by_title = service
            .list(ListOptions {
                limit: 20,
                category: None,
                sort_by: SortBy::Title,
            })
            .unwrap();
        assert_eq!(by_title[0].title, "Alpha");
        assert_eq!(by_title[1].title, "Middle");
        assert_eq!(by_title[2].title, "Zulu");
    }

    #[test]
    fn search_is_case_insensitive_and_only_looks_at_body() {
        let dir = tempdir().unwrap();
        let one = dir.path().join("one.md");
        let two = dir.path().join("two.md");
        let three = dir.path().join("three.md");
        fs::write(&one, "Borrow checker in BODY").unwrap();
        fs::write(&two, "nothing relevant").unwrap();
        fs::write(&three, "borrow borrow elsewhere").unwrap();

        let service = init_service(dir.path());
        service
            .add(AddRequest {
                filepath: one,
                title: "Title says nothing".to_string(),
                summary: Some("borrow in summary only".to_string()),
                date: Some("2026-04-08 21:00:00".to_string()),
                category: Some("notes".to_string()),
            })
            .unwrap();
        service
            .add(AddRequest {
                filepath: two,
                title: "borrow title".to_string(),
                summary: Some("borrow summary".to_string()),
                date: Some("2026-04-08 21:05:00".to_string()),
                category: Some("notes".to_string()),
            })
            .unwrap();
        service
            .add(AddRequest {
                filepath: three,
                title: "Repeated".to_string(),
                summary: None,
                date: Some("2026-04-08 21:10:00".to_string()),
                category: Some("notes/deep".to_string()),
            })
            .unwrap();

        let hits = service
            .search(SearchOptions {
                keywords: vec!["BoRrOw".to_string(), "checker".to_string()],
                limit: 10,
                category: Some("notes".to_string()),
            })
            .unwrap();
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().any(|hit| hit.entry.title == "Repeated"));
        assert!(hits
            .iter()
            .any(|hit| hit.entry.title == "Title says nothing"));
    }

    #[test]
    fn update_can_change_frontmatter_body_and_category() {
        let dir = tempdir().unwrap();
        let source = dir.path().join("source.md");
        let replacement = dir.path().join("replacement.md");
        fs::write(&source, "old body").unwrap();
        fs::write(&replacement, "new body text").unwrap();

        let service = init_service(dir.path());
        let added = service
            .add(AddRequest {
                filepath: source,
                title: "Original".to_string(),
                summary: Some("original summary".to_string()),
                date: Some("2026-04-08 21:00:00".to_string()),
                category: Some("draft".to_string()),
            })
            .unwrap();

        let updated = service
            .update(
                &added.id,
                UpdateRequest {
                    title: Some("Updated".to_string()),
                    summary: None,
                    clear_summary: true,
                    date: Some("2026-04-08 22:00:00".to_string()),
                    category: Some("published/final".to_string()),
                    clear_category: false,
                    filepath: Some(replacement),
                },
            )
            .unwrap();

        assert_eq!(updated.title, "Updated");
        assert_eq!(updated.date, "2026-04-08 22:00:00");
        assert!(updated.path.starts_with(".memoir/published/final"));
        assert_eq!(updated.summary, "new body text");
    }

    #[test]
    fn remove_deletes_target_file() {
        let dir = tempdir().unwrap();
        let source = dir.path().join("source.md");
        fs::write(&source, "body").unwrap();

        let service = init_service(dir.path());
        let entry = service
            .add(AddRequest {
                filepath: source,
                title: "Title".to_string(),
                summary: None,
                date: Some("2026-04-08 21:00:00".to_string()),
                category: None,
            })
            .unwrap();
        let removed = service.remove(&entry.id).unwrap();
        assert_eq!(removed.id, entry.id);
        assert!(!dir.path().join(&entry.path).exists());
    }

    #[test]
    fn check_reports_invalid_files_and_duplicate_ids() {
        let dir = tempdir().unwrap();
        let service = init_service(dir.path());
        fs::create_dir_all(dir.path().join(".memoir/bad/category")).unwrap();
        fs::write(
            dir.path().join(".memoir/bad/category/not-a-uuid.md"),
            "---\ntitle: Bad\ndate: 2026-04-08 21:00:00\nsource: nope\n---\nbody",
        )
        .unwrap();
        fs::create_dir_all(dir.path().join(".memoir/dup")).unwrap();
        fs::create_dir_all(dir.path().join(".memoir/other")).unwrap();
        let duplicate_id = short_id();
        fs::write(
            dir.path().join(".memoir/dup").join(format!("{duplicate_id}.md")),
            "---\ntitle: One\ndate: 2026-04-08 21:00:00\n---\nbody one",
        )
        .unwrap();
        fs::write(
            dir.path()
                .join(".memoir/other")
                .join(format!("{duplicate_id}.md")),
            "---\ntitle: Two\ndate: 2026-04-08 21:00:00\n---\nbody two",
        )
        .unwrap();

        let report = service.check().unwrap();
        assert_eq!(report.checked_files, 3);
        assert!(report.issues.iter().any(|issue| issue.field == "id"));
        assert!(report
            .issues
            .iter()
            .any(|issue| issue.message.contains("unsupported field")));
    }

    #[test]
    fn long_sequence_add_update_search_remove_and_check() {
        let dir = tempdir().unwrap();
        let first = dir.path().join("first.md");
        let second = dir.path().join("second.md");
        let replacement = dir.path().join("replacement.md");
        fs::write(&first, "thread state baseline").unwrap();
        fs::write(&second, "thread repair sequence").unwrap();
        fs::write(&replacement, "agent repair sequence updated").unwrap();

        let service = init_service(dir.path());

        let first_entry = service
            .add(AddRequest {
                filepath: first,
                title: "First".to_string(),
                summary: None,
                date: Some("2026-04-08 21:00:00".to_string()),
                category: Some("ops".to_string()),
            })
            .unwrap();
        let second_entry = service
            .add(AddRequest {
                filepath: second,
                title: "Second".to_string(),
                summary: None,
                date: Some("2026-04-08 21:05:00".to_string()),
                category: Some("ops".to_string()),
            })
            .unwrap();

        let initial_hits = service
            .search(SearchOptions {
                keywords: vec!["thread".to_string()],
                limit: 10,
                category: Some("ops".to_string()),
            })
            .unwrap();
        assert_eq!(initial_hits.len(), 2);

        service
            .update(
                &first_entry.id,
                UpdateRequest {
                    title: Some("First updated".to_string()),
                    summary: Some("manual".to_string()),
                    clear_summary: false,
                    date: Some("2026-04-08 21:10:00".to_string()),
                    category: Some("ops/fixed".to_string()),
                    clear_category: false,
                    filepath: Some(replacement),
                },
            )
            .unwrap();

        let repaired_hits = service
            .search(SearchOptions {
                keywords: vec!["repair".to_string()],
                limit: 10,
                category: Some("ops".to_string()),
            })
            .unwrap();
        assert_eq!(repaired_hits.len(), 2);
        assert!(repaired_hits
            .iter()
            .any(|hit| hit.entry.title == "First updated"));

        service.remove(&second_entry.id).unwrap();
        let remaining = service
            .list(ListOptions {
                limit: 10,
                category: Some("ops".to_string()),
                sort_by: SortBy::Date,
            })
            .unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].title, "First updated");

        let report = service.check().unwrap();
        assert!(report.issues.is_empty());
    }

    #[test]
    fn update_rejects_conflicting_options() {
        let dir = tempdir().unwrap();
        let source = dir.path().join("source.md");
        fs::write(&source, "body").unwrap();

        let service = init_service(dir.path());
        let entry = service
            .add(AddRequest {
                filepath: source,
                title: "Title".to_string(),
                summary: None,
                date: Some("2026-04-08 21:00:00".to_string()),
                category: None,
            })
            .unwrap();
        let error = service
            .update(
                &entry.id,
                UpdateRequest {
                    title: None,
                    summary: Some("x".to_string()),
                    clear_summary: true,
                    date: None,
                    category: None,
                    clear_category: false,
                    filepath: None,
                },
            )
            .unwrap_err();
        assert!(matches!(error, MemoirError::ConflictingOptions { .. }));
    }
}
