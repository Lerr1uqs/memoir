use std::io;
use std::path::PathBuf;
use std::string::FromUtf8Error;

use thiserror::Error;

use crate::model::IssueList;

#[derive(Debug, Error)]
pub enum MemoirError {
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("file at {path} is not valid UTF-8")]
    InvalidUtf8 { path: PathBuf },
    #[error("memoir root does not exist: {root}")]
    RootNotFound { root: PathBuf },
    #[error("memoir root is not a directory: {root}")]
    RootNotDirectory { root: PathBuf },
    #[error("memory id was not found: {id}")]
    MemoryNotFound { id: String },
    #[error("memory id is invalid: {id}")]
    InvalidId { id: String },
    #[error("date '{value}' must use format YYYY-MM-DD HH:MM:SS")]
    InvalidDate { value: String },
    #[error("category '{value}' is invalid")]
    InvalidCategory { value: String },
    #[error("title cannot be empty")]
    EmptyTitle,
    #[error("no search keywords were provided")]
    EmptyKeywords,
    #[error("update request does not change any fields")]
    EmptyUpdate,
    #[error("options '{first}' and '{second}' cannot be used together")]
    ConflictingOptions {
        first: &'static str,
        second: &'static str,
    },
    #[error("{0}")]
    ValidationFailed(IssueList),
}

impl MemoirError {
    pub fn io(path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }

    pub fn invalid_utf8(path: impl Into<PathBuf>, _source: FromUtf8Error) -> Self {
        Self::InvalidUtf8 { path: path.into() }
    }
}

pub type Result<T> = std::result::Result<T, MemoirError>;
