use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use uuid::Uuid;

use crate::error::{MemoirError, Result};
use crate::frontmatter::{
    current_timestamp, derive_title, generate_summary, normalize_tags, parse_markdown_file,
};
use crate::model::{
    AddRequest, ImportFailure, ImportReport, ImportRequest, ListOptions, Memory, MemorySummary,
    SearchHit, SearchOptions, Stats, TagCount, UpdateRequest,
};
use crate::retriever::{RetrieveStrategy, Retriever, SearchQuery};
use crate::storage::Repository;

#[derive(Debug)]
pub struct MemoirService {
    root: PathBuf,
    docs_dir: PathBuf,
    repo: Repository,
    retriever: Box<dyn Retriever>,
}

impl MemoirService {
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        Self::open_with_strategy(root, RetrieveStrategy::SqliteFts)
    }

    pub fn open_with_strategy(root: impl AsRef<Path>, strategy: RetrieveStrategy) -> Result<Self> {
        Self::open_with_retriever(root, strategy.build())
    }

    pub fn open_with_retriever(
        root: impl AsRef<Path>,
        retriever: Box<dyn Retriever>,
    ) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        fs::create_dir_all(&root).map_err(|err| MemoirError::io(&root, err))?;
        let docs_dir = root.join("docs");
        fs::create_dir_all(&docs_dir).map_err(|err| MemoirError::io(&docs_dir, err))?;
        let db_path = root.join("memoir.db");
        let repo = Repository::open(&db_path)?;
        Ok(Self {
            root,
            docs_dir,
            repo,
            retriever,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn docs_dir(&self) -> &Path {
        &self.docs_dir
    }

    pub fn add(&mut self, request: AddRequest) -> Result<Memory> {
        let parsed = parse_markdown_file(&request.content_path)?;
        let title = sanitize_non_empty(request.title)
            .or(parsed.title)
            .unwrap_or(derive_title(&parsed.content, Some(&request.content_path))?);
        let summary = sanitize_non_empty(request.summary)
            .or(parsed.summary)
            .unwrap_or_else(|| generate_summary(&parsed.content));
        let tags = normalize_tags(request.tags.into_iter().chain(parsed.tags));
        let source = parsed
            .source
            .unwrap_or_else(|| canonical_path_string(&request.content_path));
        let timestamp = parsed.date.unwrap_or_else(current_timestamp);
        let memory = Memory {
            id: self.generate_unique_id()?,
            title,
            content: parsed.content,
            summary,
            source,
            tags,
            created_at: timestamp.clone(),
            updated_at: timestamp,
        };
        self.repo.insert_memory(&memory)?;
        self.write_memory_document(&memory)?;
        Ok(memory)
    }

    pub fn show(&self, prefix: &str) -> Result<Memory> {
        self.repo.get_memory_by_prefix(prefix)
    }

    pub fn list(&self, options: ListOptions) -> Result<Vec<MemorySummary>> {
        let tags = normalize_tags(options.tags);
        self.repo
            .list_memories(&tags, options.limit, options.offset)
    }

    pub fn search(&self, query: &str, options: SearchOptions) -> Result<Vec<SearchHit>> {
        let query = SearchQuery::parse(query)?;
        let tags = normalize_tags(options.tags);
        let hits = self
            .retriever
            .search(&self.repo, &query, &tags, options.limit)?;
        Ok(hits
            .into_iter()
            .map(|matched| SearchHit {
                snippet: highlight_terms(&matched.memory.summary, query.terms()),
                memory: matched.memory,
                score: matched.score,
            })
            .collect())
    }

    pub fn update(&mut self, prefix: &str, request: UpdateRequest) -> Result<Memory> {
        let mut memory = self.repo.get_memory_by_prefix(prefix)?;
        let parsed = if let Some(path) = request.content_path.as_ref() {
            Some(parse_markdown_file(path)?)
        } else {
            None
        };

        let mut changed = false;

        if let Some(title) = sanitize_non_empty(request.title) {
            memory.title = title;
            changed = true;
        } else if let Some(document) = parsed.as_ref().and_then(|document| document.title.clone()) {
            memory.title = document;
            changed = true;
        }

        let content_changed = if let Some(document) = parsed.as_ref() {
            if memory.content != document.content {
                memory.content = document.content.clone();
                changed = true;
            }
            true
        } else {
            false
        };

        if let Some(summary) = sanitize_non_empty(request.summary) {
            memory.summary = summary;
            changed = true;
        } else if let Some(document) = parsed
            .as_ref()
            .and_then(|document| document.summary.clone())
        {
            memory.summary = document;
            changed = true;
        } else if content_changed {
            let generated = generate_summary(&memory.content);
            if memory.summary != generated {
                memory.summary = generated;
                changed = true;
            }
        }

        if let Some(tags) = request.tags {
            let parsed_tags = parsed
                .as_ref()
                .map(|document| document.tags.clone())
                .unwrap_or_default();
            memory.tags = normalize_tags(tags.into_iter().chain(parsed_tags));
            changed = true;
        } else if let Some(document) = parsed.as_ref() {
            if !document.tags.is_empty() {
                let tags = normalize_tags(document.tags.clone());
                if memory.tags != tags {
                    memory.tags = tags;
                    changed = true;
                }
            }
        }

        if let Some(document) = parsed.as_ref() {
            let source = document.source.clone().unwrap_or_else(|| {
                canonical_path_string(
                    request
                        .content_path
                        .as_ref()
                        .expect("content path exists when parsed"),
                )
            });
            if memory.source != source {
                memory.source = source;
                changed = true;
            }
            let updated_at = document.date.clone().unwrap_or_else(current_timestamp);
            if memory.updated_at != updated_at {
                memory.updated_at = updated_at;
                changed = true;
            }
        } else if changed {
            memory.updated_at = current_timestamp();
        }

        if !changed {
            return Err(MemoirError::EmptyUpdate);
        }

        self.repo.update_memory(&memory)?;
        self.write_memory_document(&memory)?;
        Ok(memory)
    }

    pub fn delete(&mut self, prefix: &str) -> Result<Memory> {
        let memory = self.repo.get_memory_by_prefix(prefix)?;
        self.repo.delete_memory(&memory.id)?;
        let doc_path = self.docs_dir.join(format!("{}.md", memory.id));
        match fs::remove_file(&doc_path) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(MemoirError::io(doc_path, err)),
        }
        Ok(memory)
    }

    pub fn import(&mut self, request: ImportRequest) -> Result<ImportReport> {
        let walker = globwalk::GlobWalkerBuilder::from_patterns(&request.dir, &[&request.pattern])
            .case_insensitive(false)
            .build()
            .map_err(|err| MemoirError::InvalidPattern {
                pattern: request.pattern.clone(),
                message: err.to_string(),
            })?;

        let mut entries = walker
            .into_iter()
            .filter_map(std::result::Result::ok)
            .filter(|entry| entry.file_type().is_file())
            .map(|entry| entry.path().to_path_buf())
            .collect::<Vec<_>>();
        entries.sort();

        let mut report = ImportReport::default();
        for path in entries {
            match self.add(AddRequest {
                title: None,
                summary: None,
                content_path: path.clone(),
                tags: request.tags.clone(),
            }) {
                Ok(memory) => report.imported.push(memory.id),
                Err(err) => report.failed.push(ImportFailure {
                    path,
                    error: err.to_string(),
                }),
            }
        }
        Ok(report)
    }

    pub fn tag_counts(&self) -> Result<Vec<TagCount>> {
        self.repo.tag_counts()
    }

    pub fn stats(&self) -> Result<Stats> {
        let top_tags = self.repo.tag_counts()?;
        Ok(Stats {
            memory_count: self.repo.memory_count()?,
            tag_count: top_tags.len(),
            docs_dir: self.docs_dir.clone(),
            top_tags,
        })
    }

    pub fn render_markdown(&self, memory: &Memory) -> Result<String> {
        let frontmatter = StoredFrontmatter {
            title: &memory.title,
            date: &memory.updated_at,
            summary: &memory.summary,
            tag: &memory.tags,
            source: &memory.source,
        };
        let serialized = serde_yaml::to_string(&frontmatter)?;
        let yaml = serialized
            .strip_prefix("---\n")
            .unwrap_or(serialized.as_str())
            .trim_end()
            .to_string();
        Ok(format!("---\n{yaml}\n---\n\n{}", memory.content))
    }

    fn generate_unique_id(&self) -> Result<String> {
        for _ in 0..8 {
            let candidate = Uuid::new_v4().simple().to_string();
            if !self.repo.id_exists(&candidate)? {
                return Ok(candidate);
            }
        }
        Ok(Uuid::new_v4().simple().to_string())
    }

    fn write_memory_document(&self, memory: &Memory) -> Result<()> {
        let doc_path = self.docs_dir.join(format!("{}.md", memory.id));
        let rendered = self.render_markdown(memory)?;
        fs::write(&doc_path, rendered).map_err(|err| MemoirError::io(doc_path, err))?;
        Ok(())
    }
}

#[derive(Debug, Serialize)]
struct StoredFrontmatter<'a> {
    title: &'a str,
    date: &'a str,
    summary: &'a str,
    tag: &'a [String],
    source: &'a str,
}

pub fn default_root() -> Result<PathBuf> {
    dirs::home_dir()
        .map(|path| path.join(".memoir"))
        .ok_or(MemoirError::HomeDirectoryUnavailable)
}

fn canonical_path_string(path: &Path) -> String {
    path.canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

fn sanitize_non_empty(input: Option<String>) -> Option<String> {
    input.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

fn highlight_terms(summary: &str, terms: &[String]) -> String {
    let mut highlighted = summary.to_string();
    let mut ordered_terms = terms.to_vec();
    ordered_terms.sort_by_key(|term| usize::MAX - term.chars().count());
    ordered_terms.dedup();
    for term in ordered_terms {
        if term.is_empty() {
            continue;
        }
        highlighted = highlighted.replace(&term, &format!("【{term}】"));
    }
    highlighted
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;

    use tempfile::tempdir;

    use super::*;
    use crate::model::{AddRequest, ImportRequest, ListOptions, SearchOptions, UpdateRequest};

    fn write_file(path: &Path, content: &[u8]) {
        fs::write(path, content).unwrap();
    }

    fn service() -> (tempfile::TempDir, MemoirService) {
        let dir = tempdir().unwrap();
        let service = MemoirService::open(dir.path()).unwrap();
        (dir, service)
    }

    #[test]
    fn add_persists_memory_and_document_copy() {
        let (dir, mut service) = service();
        let source = dir.path().join("note.md");
        write_file(&source, b"# Heading\n\ncontent body");

        let memory = service
            .add(AddRequest {
                title: None,
                summary: None,
                content_path: source.clone(),
                tags: vec!["rust".to_string()],
            })
            .unwrap();

        assert_eq!(memory.title, "Heading");
        assert_eq!(memory.tags, vec!["rust".to_string()]);
        let copied =
            fs::read_to_string(dir.path().join("docs").join(format!("{}.md", memory.id))).unwrap();
        assert!(copied.contains("title: Heading"));
        assert!(copied.contains("content body"));
    }

    #[test]
    fn add_merges_frontmatter_and_cli_metadata() {
        let (dir, mut service) = service();
        let source = dir.path().join("frontmatter.md");
        write_file(
            &source,
            b"---\ntitle: FM title\nsummary: FM summary\ntag:\n  - rust\n  - note\n---\nbody",
        );

        let memory = service
            .add(AddRequest {
                title: Some("CLI title".to_string()),
                summary: None,
                content_path: source,
                tags: vec!["cli".to_string(), "note".to_string()],
            })
            .unwrap();

        assert_eq!(memory.title, "CLI title");
        assert_eq!(memory.summary, "FM summary");
        assert_eq!(
            memory.tags,
            vec!["cli".to_string(), "note".to_string(), "rust".to_string()]
        );
    }

    #[test]
    fn show_accepts_unique_short_prefix() {
        let (dir, mut service) = service();
        let source = dir.path().join("note.md");
        write_file(&source, b"body");
        let memory = service
            .add(AddRequest {
                title: Some("short".to_string()),
                summary: None,
                content_path: source,
                tags: Vec::new(),
            })
            .unwrap();

        let fetched = service.show(&memory.id[..8]).unwrap();
        assert_eq!(fetched.id, memory.id);
    }

    #[test]
    fn list_supports_pagination_and_tag_filter() {
        let (dir, mut service) = service();
        let a = dir.path().join("a.md");
        let b = dir.path().join("b.md");
        write_file(&a, b"alpha");
        write_file(&b, b"beta");
        service
            .add(AddRequest {
                title: Some("a".to_string()),
                summary: None,
                content_path: a,
                tags: vec!["rust".to_string(), "cli".to_string()],
            })
            .unwrap();
        service
            .add(AddRequest {
                title: Some("b".to_string()),
                summary: None,
                content_path: b,
                tags: vec!["rust".to_string()],
            })
            .unwrap();

        let filtered = service
            .list(ListOptions {
                tags: vec!["rust".to_string(), "cli".to_string()],
                limit: 10,
                offset: 0,
            })
            .unwrap();
        assert_eq!(filtered.len(), 1);

        let paged = service
            .list(ListOptions {
                tags: Vec::new(),
                limit: 1,
                offset: 1,
            })
            .unwrap();
        assert_eq!(paged.len(), 1);
    }

    #[test]
    fn search_highlights_terms_and_honors_tags() {
        let (dir, mut service) = service();
        let rust = dir.path().join("rust.md");
        let other = dir.path().join("other.md");
        write_file(&rust, b"ownership and borrowing in rust");
        write_file(&other, b"ownership in something else");
        service
            .add(AddRequest {
                title: Some("Rust ownership".to_string()),
                summary: None,
                content_path: rust,
                tags: vec!["rust".to_string()],
            })
            .unwrap();
        service
            .add(AddRequest {
                title: Some("Other".to_string()),
                summary: None,
                content_path: other,
                tags: vec!["other".to_string()],
            })
            .unwrap();

        let hits = service
            .search(
                "ownership",
                SearchOptions {
                    tags: vec!["rust".to_string()],
                    limit: 10,
                },
            )
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].snippet.contains("【ownership】"));
    }

    #[test]
    fn long_sequence_add_search_add_update_delete_keeps_indexes_consistent() {
        let (dir, mut service) = service();
        let first = dir.path().join("first.md");
        let second = dir.path().join("second.md");
        write_file(&first, b"rust ownership basics and borrowing");
        write_file(&second, b"advanced ownership patterns for async rust");

        let first_memory = service
            .add(AddRequest {
                title: Some("First".to_string()),
                summary: None,
                content_path: first,
                tags: vec!["rust".to_string()],
            })
            .unwrap();

        let first_hits = service
            .search(
                "ownership",
                SearchOptions {
                    tags: vec!["rust".to_string()],
                    limit: 10,
                },
            )
            .unwrap();
        assert_eq!(first_hits.len(), 1);
        assert_eq!(first_hits[0].memory.id, first_memory.id);

        let second_memory = service
            .add(AddRequest {
                title: Some("Second".to_string()),
                summary: None,
                content_path: second,
                tags: vec!["rust".to_string()],
            })
            .unwrap();

        let combined_hits = service
            .search(
                "ownership",
                SearchOptions {
                    tags: vec!["rust".to_string()],
                    limit: 10,
                },
            )
            .unwrap();
        let combined_ids = combined_hits
            .iter()
            .map(|hit| hit.memory.id.clone())
            .collect::<BTreeSet<_>>();
        assert_eq!(
            combined_ids,
            BTreeSet::from([first_memory.id.clone(), second_memory.id.clone()])
        );

        let replacement = dir.path().join("replacement.md");
        write_file(
            &replacement,
            b"---\ntitle: First archived\nsummary: archived note\n---\nborrow-checker notes after archive",
        );

        let updated = service
            .update(
                &first_memory.id[..8],
                UpdateRequest {
                    title: None,
                    summary: None,
                    content_path: Some(replacement),
                    tags: Some(vec!["archived".to_string()]),
                },
            )
            .unwrap();
        assert_eq!(updated.title, "First archived");
        assert_eq!(updated.tags, vec!["archived".to_string()]);

        let rust_hits_after_update = service
            .search(
                "ownership",
                SearchOptions {
                    tags: vec!["rust".to_string()],
                    limit: 10,
                },
            )
            .unwrap();
        assert_eq!(rust_hits_after_update.len(), 1);
        assert_eq!(rust_hits_after_update[0].memory.id, second_memory.id);

        let archived_hits = service
            .search(
                "borrow-checker",
                SearchOptions {
                    tags: vec!["archived".to_string()],
                    limit: 10,
                },
            )
            .unwrap();
        assert_eq!(archived_hits.len(), 1);
        assert_eq!(archived_hits[0].memory.id, first_memory.id);

        service.delete(&second_memory.id[..8]).unwrap();

        let ownership_hits_after_delete = service
            .search("ownership", SearchOptions::default())
            .unwrap();
        assert_eq!(ownership_hits_after_delete.len(), 0);

        let list = service.list(ListOptions::default()).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, first_memory.id);

        let stats = service.stats().unwrap();
        assert_eq!(stats.memory_count, 1);
        assert_eq!(stats.tag_count, 1);
        assert_eq!(
            stats.top_tags,
            vec![TagCount {
                tag: "archived".to_string(),
                count: 1
            }]
        );
        assert!(
            !dir.path()
                .join("docs")
                .join(format!("{}.md", second_memory.id))
                .exists()
        );
    }

    #[test]
    fn long_sequence_import_add_delete_and_requery_stays_consistent() {
        let (dir, mut service) = service();
        let import_dir = dir.path().join("import-seq");
        fs::create_dir_all(&import_dir).unwrap();
        write_file(&import_dir.join("a.md"), b"thread message constraints");
        write_file(&import_dir.join("b.md"), b"thread state transitions");

        let report = service
            .import(ImportRequest {
                dir: import_dir,
                pattern: "**/*.md".to_string(),
                tags: vec!["batch".to_string()],
            })
            .unwrap();
        assert_eq!(report.imported.len(), 2);
        assert_eq!(report.failed.len(), 0);

        let imported_hits = service
            .search(
                "thread",
                SearchOptions {
                    tags: vec!["batch".to_string()],
                    limit: 10,
                },
            )
            .unwrap();
        assert_eq!(imported_hits.len(), 2);

        let manual = dir.path().join("manual.md");
        write_file(&manual, b"thread recovery handbook");
        let manual_memory = service
            .add(AddRequest {
                title: Some("Manual".to_string()),
                summary: None,
                content_path: manual,
                tags: vec!["manual".to_string()],
            })
            .unwrap();

        let all_thread_hits = service.search("thread", SearchOptions::default()).unwrap();
        assert_eq!(all_thread_hits.len(), 3);

        let imported_before_delete = service
            .list(ListOptions {
                tags: vec!["batch".to_string()],
                limit: 10,
                offset: 0,
            })
            .unwrap();
        assert_eq!(imported_before_delete.len(), 2);

        service.delete(&imported_before_delete[0].id[..8]).unwrap();

        let batch_hits_after_delete = service
            .search(
                "thread",
                SearchOptions {
                    tags: vec!["batch".to_string()],
                    limit: 10,
                },
            )
            .unwrap();
        assert_eq!(batch_hits_after_delete.len(), 1);

        let all_after_delete = service.search("thread", SearchOptions::default()).unwrap();
        let remaining_ids = all_after_delete
            .iter()
            .map(|hit| hit.memory.id.clone())
            .collect::<BTreeSet<_>>();
        assert_eq!(all_after_delete.len(), 2);
        assert!(remaining_ids.contains(&manual_memory.id));

        let stats = service.stats().unwrap();
        assert_eq!(stats.memory_count, 2);
        assert_eq!(
            service.tag_counts().unwrap(),
            vec![
                TagCount {
                    tag: "batch".to_string(),
                    count: 1
                },
                TagCount {
                    tag: "manual".to_string(),
                    count: 1
                }
            ]
        );
    }

    #[test]
    fn long_sequence_multiple_updates_keep_show_list_and_search_in_sync() {
        let (dir, mut service) = service();
        let original = dir.path().join("original.md");
        write_file(&original, b"alpha beta baseline content");
        let memory = service
            .add(AddRequest {
                title: Some("Baseline".to_string()),
                summary: None,
                content_path: original,
                tags: vec!["draft".to_string()],
            })
            .unwrap();

        let alpha_hits = service.search("alpha", SearchOptions::default()).unwrap();
        assert_eq!(alpha_hits.len(), 1);
        assert_eq!(alpha_hits[0].memory.id, memory.id);

        let revision_one = dir.path().join("revision-one.md");
        write_file(
            &revision_one,
            b"---\ntitle: Revision one\nsummary: summary one\ntag:\n  - review\n---\ngamma delta review body",
        );
        let updated_once = service
            .update(
                &memory.id[..8],
                UpdateRequest {
                    title: None,
                    summary: None,
                    content_path: Some(revision_one),
                    tags: Some(vec!["review".to_string(), "draft".to_string()]),
                },
            )
            .unwrap();
        assert_eq!(updated_once.title, "Revision one");
        assert_eq!(
            updated_once.tags,
            vec!["draft".to_string(), "review".to_string()]
        );

        assert_eq!(
            service
                .search("alpha", SearchOptions::default())
                .unwrap()
                .len(),
            0
        );
        let gamma_hits = service
            .search(
                "gamma",
                SearchOptions {
                    tags: vec!["review".to_string()],
                    limit: 10,
                },
            )
            .unwrap();
        assert_eq!(gamma_hits.len(), 1);
        assert_eq!(gamma_hits[0].memory.id, memory.id);

        let revision_two = dir.path().join("revision-two.md");
        write_file(&revision_two, b"epsilon zeta stable release notes");
        let updated_twice = service
            .update(
                &memory.id[..8],
                UpdateRequest {
                    title: Some("Revision two".to_string()),
                    summary: Some("stable summary".to_string()),
                    content_path: Some(revision_two),
                    tags: Some(vec!["stable".to_string()]),
                },
            )
            .unwrap();
        assert_eq!(updated_twice.title, "Revision two");
        assert_eq!(updated_twice.summary, "stable summary");
        assert_eq!(updated_twice.tags, vec!["stable".to_string()]);

        assert_eq!(
            service
                .search("gamma", SearchOptions::default())
                .unwrap()
                .len(),
            0
        );
        let epsilon_hits = service
            .search(
                "epsilon",
                SearchOptions {
                    tags: vec!["stable".to_string()],
                    limit: 10,
                },
            )
            .unwrap();
        assert_eq!(epsilon_hits.len(), 1);
        assert_eq!(epsilon_hits[0].memory.id, memory.id);

        let shown = service.show(&memory.id[..8]).unwrap();
        assert_eq!(shown.title, "Revision two");
        assert_eq!(shown.summary, "stable summary");
        assert_eq!(shown.tags, vec!["stable".to_string()]);

        let listed = service
            .list(ListOptions {
                tags: vec!["stable".to_string()],
                limit: 10,
                offset: 0,
            })
            .unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].title, "Revision two");
        assert_eq!(service.stats().unwrap().memory_count, 1);
        assert_eq!(
            service.tag_counts().unwrap(),
            vec![TagCount {
                tag: "stable".to_string(),
                count: 1
            }]
        );
    }

    #[test]
    fn long_sequence_delete_then_readd_same_topic_produces_clean_replacement_state() {
        let (dir, mut service) = service();
        let first = dir.path().join("first-replace.md");
        write_file(&first, b"ownership replacement original");
        let old_memory = service
            .add(AddRequest {
                title: Some("Original".to_string()),
                summary: None,
                content_path: first,
                tags: vec!["series".to_string()],
            })
            .unwrap();

        let original_hits = service
            .search(
                "replacement",
                SearchOptions {
                    tags: vec!["series".to_string()],
                    limit: 10,
                },
            )
            .unwrap();
        assert_eq!(original_hits.len(), 1);
        assert_eq!(original_hits[0].memory.id, old_memory.id);

        service.delete(&old_memory.id[..8]).unwrap();
        assert_eq!(
            service
                .search("replacement", SearchOptions::default())
                .unwrap()
                .len(),
            0
        );
        assert!(service.show(&old_memory.id).is_err());
        assert!(
            !dir.path()
                .join("docs")
                .join(format!("{}.md", old_memory.id))
                .exists()
        );

        let second = dir.path().join("second-replace.md");
        write_file(&second, b"ownership replacement recreated");
        let new_memory = service
            .add(AddRequest {
                title: Some("Recreated".to_string()),
                summary: None,
                content_path: second,
                tags: vec!["series".to_string(), "fresh".to_string()],
            })
            .unwrap();
        assert_ne!(new_memory.id, old_memory.id);

        let replacement_hits = service
            .search(
                "replacement",
                SearchOptions {
                    tags: vec!["series".to_string()],
                    limit: 10,
                },
            )
            .unwrap();
        assert_eq!(replacement_hits.len(), 1);
        assert_eq!(replacement_hits[0].memory.id, new_memory.id);
        assert_eq!(replacement_hits[0].memory.title, "Recreated");

        let listed = service
            .list(ListOptions {
                tags: vec!["fresh".to_string()],
                limit: 10,
                offset: 0,
            })
            .unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, new_memory.id);

        assert_eq!(service.stats().unwrap().memory_count, 1);
        assert_eq!(
            service.tag_counts().unwrap(),
            vec![
                TagCount {
                    tag: "fresh".to_string(),
                    count: 1
                },
                TagCount {
                    tag: "series".to_string(),
                    count: 1
                }
            ]
        );
    }

    #[test]
    fn long_sequence_multi_round_import_keeps_failures_isolated_and_counts_correct() {
        let (dir, mut service) = service();
        let first_round = dir.path().join("round-one");
        fs::create_dir_all(&first_round).unwrap();
        write_file(&first_round.join("good-a.md"), b"agent memory first");
        write_file(
            &first_round.join("bad-frontmatter.md"),
            b"---\nunknown: 1\n---\nbody",
        );
        write_file(&first_round.join("bad-utf8.md"), &[0x80, 0x81, 0x82]);

        let round_one = service
            .import(ImportRequest {
                dir: first_round,
                pattern: "**/*.md".to_string(),
                tags: vec!["round1".to_string()],
            })
            .unwrap();
        assert_eq!(round_one.imported.len(), 1);
        assert_eq!(round_one.failed.len(), 2);
        assert_eq!(service.stats().unwrap().memory_count, 1);

        let second_round = dir.path().join("round-two");
        fs::create_dir_all(second_round.join("nested")).unwrap();
        write_file(
            &second_round.join("nested").join("good-b.md"),
            b"agent memory second",
        );
        write_file(&second_round.join("good-c.md"), b"agent memory third");
        write_file(&second_round.join("ignored.txt"), b"skip");

        let round_two = service
            .import(ImportRequest {
                dir: second_round,
                pattern: "**/*.md".to_string(),
                tags: vec!["round2".to_string()],
            })
            .unwrap();
        assert_eq!(round_two.imported.len(), 2);
        assert_eq!(round_two.failed.len(), 0);

        let all_hits = service.search("agent", SearchOptions::default()).unwrap();
        assert_eq!(all_hits.len(), 3);

        let round_one_hits = service
            .search(
                "agent",
                SearchOptions {
                    tags: vec!["round1".to_string()],
                    limit: 10,
                },
            )
            .unwrap();
        assert_eq!(round_one_hits.len(), 1);

        let round_two_hits = service
            .search(
                "agent",
                SearchOptions {
                    tags: vec!["round2".to_string()],
                    limit: 10,
                },
            )
            .unwrap();
        assert_eq!(round_two_hits.len(), 2);

        let round_two_list = service
            .list(ListOptions {
                tags: vec!["round2".to_string()],
                limit: 10,
                offset: 0,
            })
            .unwrap();
        service.delete(&round_two_list[0].id[..8]).unwrap();

        let hits_after_delete = service.search("agent", SearchOptions::default()).unwrap();
        assert_eq!(hits_after_delete.len(), 2);
        let remaining_tags = service.tag_counts().unwrap();
        assert_eq!(
            remaining_tags,
            vec![
                TagCount {
                    tag: "round1".to_string(),
                    count: 1
                },
                TagCount {
                    tag: "round2".to_string(),
                    count: 1
                }
            ]
        );
        let stats_after_delete = service.stats().unwrap();
        assert_eq!(stats_after_delete.memory_count, 2);
        assert_eq!(stats_after_delete.tag_count, 2);
    }

    #[test]
    fn update_applies_content_frontmatter_and_explicit_tags() {
        let (dir, mut service) = service();
        let original = dir.path().join("origin.md");
        write_file(&original, b"plain body");
        let memory = service
            .add(AddRequest {
                title: Some("origin".to_string()),
                summary: None,
                content_path: original,
                tags: vec!["old".to_string()],
            })
            .unwrap();

        let replacement = dir.path().join("replacement.md");
        write_file(
            &replacement,
            b"---\ntitle: replacement\nsummary: repl summary\ntag:\n  - from-file\n---\nnew body",
        );

        let updated = service
            .update(
                &memory.id,
                UpdateRequest {
                    title: None,
                    summary: None,
                    content_path: Some(replacement),
                    tags: Some(vec!["explicit".to_string()]),
                },
            )
            .unwrap();

        assert_eq!(updated.title, "replacement");
        assert_eq!(updated.summary, "repl summary");
        assert_eq!(
            updated.tags,
            vec!["explicit".to_string(), "from-file".to_string()]
        );
        assert_eq!(updated.content, "new body");
    }

    #[test]
    fn update_without_changes_fails() {
        let (dir, mut service) = service();
        let source = dir.path().join("note.md");
        write_file(&source, b"body");
        let memory = service
            .add(AddRequest {
                title: Some("t".to_string()),
                summary: None,
                content_path: source,
                tags: Vec::new(),
            })
            .unwrap();

        let error = service
            .update(&memory.id, UpdateRequest::default())
            .unwrap_err();
        assert!(matches!(error, MemoirError::EmptyUpdate));
    }

    #[test]
    fn update_can_clear_tags_and_regenerate_summary() {
        let (dir, mut service) = service();
        let original = dir.path().join("note.md");
        write_file(&original, b"old body");
        let memory = service
            .add(AddRequest {
                title: Some("t".to_string()),
                summary: Some("manual summary".to_string()),
                content_path: original,
                tags: vec!["rust".to_string()],
            })
            .unwrap();

        let replacement = dir.path().join("replacement.md");
        write_file(
            &replacement,
            b"this replacement body should become the generated summary",
        );

        let updated = service
            .update(
                &memory.id,
                UpdateRequest {
                    title: None,
                    summary: None,
                    content_path: Some(replacement),
                    tags: Some(Vec::new()),
                },
            )
            .unwrap();

        assert!(updated.tags.is_empty());
        assert_eq!(
            updated.summary,
            "this replacement body should become the generated summary"
        );
    }

    #[test]
    fn delete_removes_document_and_memory() {
        let (dir, mut service) = service();
        let source = dir.path().join("note.md");
        write_file(&source, b"body");
        let memory = service
            .add(AddRequest {
                title: Some("t".to_string()),
                summary: None,
                content_path: source,
                tags: Vec::new(),
            })
            .unwrap();

        service.delete(&memory.id[..8]).unwrap();
        assert!(
            !dir.path()
                .join("docs")
                .join(format!("{}.md", memory.id))
                .exists()
        );
        let error = service.show(&memory.id).unwrap_err();
        assert!(matches!(error, MemoirError::IdPrefixNotFound { .. }));
    }

    #[test]
    fn add_reports_invalid_utf8_input() {
        let (dir, mut service) = service();
        let source = dir.path().join("bad.md");
        write_file(&source, &[0x80, 0x81, 0x82]);

        let error = service
            .add(AddRequest {
                title: None,
                summary: None,
                content_path: source,
                tags: Vec::new(),
            })
            .unwrap_err();
        assert!(matches!(error, MemoirError::Io { .. }));
    }

    #[test]
    fn import_collects_failures_for_corrupt_and_unsupported_files() {
        let (dir, mut service) = service();
        let import_dir = dir.path().join("import");
        fs::create_dir_all(&import_dir).unwrap();
        write_file(&import_dir.join("good.md"), b"good body");
        write_file(
            &import_dir.join("bad-frontmatter.md"),
            b"---\nunknown: true\n---\nbody",
        );
        write_file(&import_dir.join("bad-utf8.md"), &[0x80, 0x81, 0x82]);

        let report = service
            .import(ImportRequest {
                dir: import_dir,
                pattern: "**/*.md".to_string(),
                tags: vec!["batch".to_string()],
            })
            .unwrap();

        assert_eq!(report.imported.len(), 1);
        assert_eq!(report.failed.len(), 2);
        assert!(report.failed.iter().any(|failure| {
            failure.path.ends_with("bad-frontmatter.md")
                && failure.error.contains("unsupported frontmatter field")
        }));
        assert!(report.failed.iter().any(|failure| {
            failure.path.ends_with("bad-utf8.md") && failure.error.contains("io error")
        }));
    }

    #[test]
    fn import_rejects_invalid_glob_pattern() {
        let (dir, mut service) = service();
        let import_dir = dir.path().join("import");
        fs::create_dir_all(&import_dir).unwrap();

        let error = service
            .import(ImportRequest {
                dir: import_dir,
                pattern: "[".to_string(),
                tags: Vec::new(),
            })
            .unwrap_err();
        assert!(matches!(error, MemoirError::InvalidPattern { .. }));
    }

    #[test]
    fn import_respects_pattern_and_nested_directories() {
        let (dir, mut service) = service();
        let import_dir = dir.path().join("import");
        fs::create_dir_all(import_dir.join("nested")).unwrap();
        write_file(&import_dir.join("skip.txt"), b"skip");
        write_file(&import_dir.join("nested").join("keep.md"), b"nested body");

        let report = service
            .import(ImportRequest {
                dir: import_dir,
                pattern: "**/*.md".to_string(),
                tags: Vec::new(),
            })
            .unwrap();

        assert_eq!(report.imported.len(), 1);
        assert_eq!(report.failed.len(), 0);
    }

    #[test]
    fn tag_counts_and_stats_reflect_current_state() {
        let (dir, mut service) = service();
        let first = dir.path().join("a.md");
        let second = dir.path().join("b.md");
        write_file(&first, b"one");
        write_file(&second, b"two");
        service
            .add(AddRequest {
                title: Some("a".to_string()),
                summary: None,
                content_path: first,
                tags: vec!["rust".to_string(), "cli".to_string()],
            })
            .unwrap();
        service
            .add(AddRequest {
                title: Some("b".to_string()),
                summary: None,
                content_path: second,
                tags: vec!["rust".to_string()],
            })
            .unwrap();

        assert_eq!(
            service.tag_counts().unwrap(),
            vec![
                TagCount {
                    tag: "rust".to_string(),
                    count: 2
                },
                TagCount {
                    tag: "cli".to_string(),
                    count: 1
                }
            ]
        );

        let stats = service.stats().unwrap();
        assert_eq!(stats.memory_count, 2);
        assert_eq!(stats.tag_count, 2);
        assert_eq!(stats.docs_dir, dir.path().join("docs"));
    }

    #[test]
    fn render_markdown_round_trips_metadata() {
        let (_, service) = service();
        let memory = Memory {
            id: "abcd".to_string(),
            title: "title".to_string(),
            content: "body".to_string(),
            summary: "sum".to_string(),
            source: "/tmp/src.md".to_string(),
            tags: vec!["rust".to_string()],
            created_at: "2026-04-07 10:00:00".to_string(),
            updated_at: "2026-04-07 10:00:00".to_string(),
        };

        let rendered = service.render_markdown(&memory).unwrap();
        assert!(rendered.contains("title: title"));
        assert!(rendered.contains("source: /tmp/src.md"));
        assert!(rendered.ends_with("\n\nbody"));
    }

    #[test]
    fn search_rejects_blank_query() {
        let (_, service) = service();
        let error = service.search("   ", SearchOptions::default()).unwrap_err();
        assert!(matches!(error, MemoirError::EmptyQuery));
    }
}
