use std::io;
use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum MemoirError {
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("frontmatter yaml error: {0}")]
    Yaml(#[from] serde_yaml::Error),
    #[error("frontmatter is missing a closing '---' delimiter")]
    UnterminatedFrontmatter,
    #[error("frontmatter must be a YAML mapping")]
    FrontmatterMustBeMapping,
    #[error("frontmatter keys must be strings")]
    InvalidFrontmatterKey,
    #[error("unsupported frontmatter field(s): {0}")]
    UnsupportedFrontmatterFields(String),
    #[error("frontmatter cannot contain both 'tag' and 'tags'")]
    ConflictingTagFields,
    #[error("frontmatter field '{field}' has unsupported type; expected {expected}")]
    InvalidFrontmatterType {
        field: &'static str,
        expected: &'static str,
    },
    #[error("date '{value}' is not in a supported format")]
    InvalidDate { value: String },
    #[error("memory content is empty")]
    EmptyContent,
    #[error("memory title is empty")]
    EmptyTitle,
    #[error("search query is empty")]
    EmptyQuery,
    #[error("update request does not change any fields")]
    EmptyUpdate,
    #[error("memory id prefix '{prefix}' was not found")]
    IdPrefixNotFound { prefix: String },
    #[error("memory id prefix '{prefix}' is ambiguous")]
    AmbiguousIdPrefix { prefix: String },
    #[error("pattern '{pattern}' is invalid: {message}")]
    InvalidPattern { pattern: String, message: String },
    #[error("home directory is unavailable; pass --root explicitly")]
    HomeDirectoryUnavailable,
}

impl MemoirError {
    pub fn io(path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

pub type Result<T> = std::result::Result<T, MemoirError>;
