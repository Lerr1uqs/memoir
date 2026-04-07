use std::fmt::Debug;

use crate::error::{MemoirError, Result};
use crate::model::SearchMatch;
use crate::storage::Repository;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQuery {
    terms: Vec<String>,
}

impl SearchQuery {
    pub fn parse(query: &str) -> Result<Self> {
        let terms = query
            .split_whitespace()
            .map(str::trim)
            .filter(|term| !term.is_empty())
            .map(str::to_string)
            .collect::<Vec<_>>();
        if terms.is_empty() {
            return Err(MemoirError::EmptyQuery);
        }
        Ok(Self { terms })
    }

    pub fn terms(&self) -> &[String] {
        &self.terms
    }
}

pub trait Retriever: Debug + Send + Sync {
    fn name(&self) -> &'static str;
    fn search(
        &self,
        repo: &Repository,
        query: &SearchQuery,
        tags: &[String],
        limit: usize,
    ) -> Result<Vec<SearchMatch>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetrieveStrategy {
    SqliteFts,
    TfIwf,
}

impl RetrieveStrategy {
    pub fn build(self) -> Box<dyn Retriever> {
        match self {
            Self::SqliteFts => Box::new(SqliteFtsRetriever),
            Self::TfIwf => Box::new(TfIwfRetriever),
        }
    }
}

#[derive(Debug, Default)]
pub struct SqliteFtsRetriever;

impl Retriever for SqliteFtsRetriever {
    fn name(&self) -> &'static str {
        "sqlite-fts5"
    }

    fn search(
        &self,
        repo: &Repository,
        query: &SearchQuery,
        tags: &[String],
        limit: usize,
    ) -> Result<Vec<SearchMatch>> {
        let fts_query = query
            .terms()
            .iter()
            .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(" AND ");
        Ok(repo
            .search_memories_fts(&fts_query, tags, limit)?
            .into_iter()
            .map(|(memory, score)| SearchMatch { memory, score })
            .collect())
    }
}

#[derive(Debug, Default)]
pub struct TfIwfRetriever;

impl Retriever for TfIwfRetriever {
    fn name(&self) -> &'static str {
        "tf-iwf"
    }

    fn search(
        &self,
        _repo: &Repository,
        _query: &SearchQuery,
        _tags: &[String],
        _limit: usize,
    ) -> Result<Vec<SearchMatch>> {
        unimplemented!("tf-iwf retriever is not implemented yet")
    }
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;
    use crate::model::Memory;

    fn sample_memory(id: &str, title: &str, tags: &[&str]) -> Memory {
        Memory {
            id: id.to_string(),
            title: title.to_string(),
            content: format!("{title} content with ownership"),
            summary: format!("{title} summary ownership"),
            source: format!("/tmp/{title}.md"),
            tags: tags.iter().map(|tag| tag.to_string()).collect(),
            created_at: "2026-04-07 10:00:00".to_string(),
            updated_at: "2026-04-07 10:00:00".to_string(),
        }
    }

    #[test]
    fn parses_search_query_terms() {
        let query = SearchQuery::parse("  rust   ownership  ").unwrap();
        assert_eq!(
            query.terms(),
            &["rust".to_string(), "ownership".to_string()]
        );
    }

    #[test]
    fn sqlite_fts_retriever_searches_repository() {
        let dir = tempdir().unwrap();
        let mut repo = Repository::open(&dir.path().join("memoir.db")).unwrap();
        repo.insert_memory(&sample_memory("abcd1111", "Rust", &["rust"]))
            .unwrap();

        let retriever = SqliteFtsRetriever;
        let hits = retriever
            .search(
                &repo,
                &SearchQuery::parse("ownership").unwrap(),
                &["rust".to_string()],
                10,
            )
            .unwrap();

        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].memory.id, "abcd1111");
    }
}
