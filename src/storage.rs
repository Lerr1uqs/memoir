use std::path::Path;

use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};

use crate::error::{MemoirError, Result};
use crate::model::{Memory, MemorySummary, TagCount};

#[derive(Debug)]
pub struct Repository {
    conn: Connection,
}

impl Repository {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "
            PRAGMA foreign_keys = ON;
            CREATE TABLE IF NOT EXISTS memories (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                content TEXT NOT NULL,
                summary TEXT NOT NULL,
                source TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS tags (
                memory_id TEXT NOT NULL,
                tag TEXT NOT NULL,
                PRIMARY KEY (memory_id, tag),
                FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE
            );
            CREATE INDEX IF NOT EXISTS idx_tags_tag ON tags(tag);
            CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(
                id UNINDEXED,
                title,
                summary,
                content,
                tokenize = 'unicode61'
            );
            ",
        )?;

        Ok(Self { conn })
    }

    pub fn insert_memory(&mut self, memory: &Memory) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO memories (id, title, content, summary, source, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                memory.id,
                memory.title,
                memory.content,
                memory.summary,
                memory.source,
                memory.created_at,
                memory.updated_at
            ],
        )?;
        for tag in &memory.tags {
            tx.execute(
                "INSERT INTO tags (memory_id, tag) VALUES (?1, ?2)",
                params![memory.id, tag],
            )?;
        }
        tx.execute(
            "INSERT INTO memories_fts (id, title, summary, content) VALUES (?1, ?2, ?3, ?4)",
            params![memory.id, memory.title, memory.summary, memory.content],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn update_memory(&mut self, memory: &Memory) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE memories
             SET title = ?2, content = ?3, summary = ?4, source = ?5, created_at = ?6, updated_at = ?7
             WHERE id = ?1",
            params![
                memory.id,
                memory.title,
                memory.content,
                memory.summary,
                memory.source,
                memory.created_at,
                memory.updated_at
            ],
        )?;
        tx.execute("DELETE FROM tags WHERE memory_id = ?1", params![memory.id])?;
        for tag in &memory.tags {
            tx.execute(
                "INSERT INTO tags (memory_id, tag) VALUES (?1, ?2)",
                params![memory.id, tag],
            )?;
        }
        tx.execute("DELETE FROM memories_fts WHERE id = ?1", params![memory.id])?;
        tx.execute(
            "INSERT INTO memories_fts (id, title, summary, content) VALUES (?1, ?2, ?3, ?4)",
            params![memory.id, memory.title, memory.summary, memory.content],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_memory(&mut self, id: &str) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM tags WHERE memory_id = ?1", params![id])?;
        tx.execute("DELETE FROM memories_fts WHERE id = ?1", params![id])?;
        tx.execute("DELETE FROM memories WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn get_memory_by_prefix(&self, prefix: &str) -> Result<Memory> {
        let id = self.resolve_id_prefix(prefix)?;
        self.get_memory_exact(&id)?
            .ok_or_else(|| MemoirError::IdPrefixNotFound {
                prefix: prefix.to_string(),
            })
    }

    pub fn get_memory_exact(&self, id: &str) -> Result<Option<Memory>> {
        let memory = self
            .conn
            .query_row(
                "SELECT id, title, content, summary, source, created_at, updated_at
                 FROM memories
                 WHERE id = ?1",
                params![id],
                |row| {
                    Ok(Memory {
                        id: row.get(0)?,
                        title: row.get(1)?,
                        content: row.get(2)?,
                        summary: row.get(3)?,
                        source: row.get(4)?,
                        created_at: row.get(5)?,
                        updated_at: row.get(6)?,
                        tags: Vec::new(),
                    })
                },
            )
            .optional()?;

        memory
            .map(|mut memory| {
                memory.tags = self.tags_for_memory(&memory.id)?;
                Ok(memory)
            })
            .transpose()
    }

    pub fn list_memories(
        &self,
        tags: &[String],
        limit: usize,
        offset: usize,
    ) -> Result<Vec<MemorySummary>> {
        let mut sql = String::from("SELECT id, title, summary, source, updated_at FROM memories");
        let mut values = Vec::<Value>::new();
        append_tag_filter(&mut sql, &mut values, tags);
        sql.push_str(" ORDER BY updated_at DESC, id ASC LIMIT ? OFFSET ?");
        values.push(Value::Integer(limit as i64));
        values.push(Value::Integer(offset as i64));

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(values), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?;

        let mut out = Vec::new();
        for row in rows {
            let (id, title, summary, source, updated_at) = row?;
            let tags = self.tags_for_memory(&id)?;
            out.push(MemorySummary {
                id,
                title,
                summary,
                source,
                tags,
                updated_at,
            });
        }
        Ok(out)
    }

    pub fn search_memories_fts(
        &self,
        query: &str,
        tags: &[String],
        limit: usize,
    ) -> Result<Vec<(MemorySummary, f64)>> {
        let mut sql = String::from(
            "SELECT m.id, m.title, m.summary, m.source, m.updated_at, bm25(memories_fts)
             FROM memories_fts
             INNER JOIN memories m ON m.id = memories_fts.id
             WHERE memories_fts MATCH ?",
        );

        let mut values = vec![Value::Text(query.to_string())];
        if !tags.is_empty() {
            sql.push_str(
                " AND m.id IN (
                    SELECT memory_id FROM tags
                    WHERE tag IN (",
            );
            sql.push_str(&placeholders(tags.len()));
            sql.push_str(") GROUP BY memory_id HAVING COUNT(DISTINCT tag) = ?)");
            for tag in tags {
                values.push(Value::Text(tag.clone()));
            }
            values.push(Value::Integer(tags.len() as i64));
        }
        sql.push_str(" ORDER BY bm25(memories_fts) ASC, m.id ASC LIMIT ?");
        values.push(Value::Integer(limit as i64));

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(values), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, f64>(5)?,
            ))
        })?;

        let mut out = Vec::new();
        for row in rows {
            let (id, title, summary, source, updated_at, score) = row?;
            let tags = self.tags_for_memory(&id)?;
            out.push((
                MemorySummary {
                    id,
                    title,
                    summary,
                    source,
                    tags,
                    updated_at,
                },
                score,
            ));
        }
        Ok(out)
    }

    pub fn tag_counts(&self) -> Result<Vec<TagCount>> {
        let mut stmt = self.conn.prepare(
            "SELECT tag, COUNT(*) as count
             FROM tags
             GROUP BY tag
             ORDER BY count DESC, tag ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(TagCount {
                tag: row.get(0)?,
                count: row.get::<_, i64>(1)? as usize,
            })
        })?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn memory_count(&self) -> Result<usize> {
        let count = self
            .conn
            .query_row("SELECT COUNT(*) FROM memories", [], |row| {
                row.get::<_, i64>(0)
            })?;
        Ok(count as usize)
    }

    pub fn id_exists(&self, id: &str) -> Result<bool> {
        let exists = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM memories WHERE id = ?1)",
            params![id],
            |row| row.get::<_, i64>(0),
        )?;
        Ok(exists != 0)
    }

    pub fn resolve_id_prefix(&self, prefix: &str) -> Result<String> {
        let escaped = escape_like(prefix);
        let matches = self
            .conn
            .prepare(
                "SELECT id FROM memories WHERE id LIKE ?1 ESCAPE '\\' ORDER BY id ASC LIMIT 2",
            )?
            .query_map(params![format!("{escaped}%")], |row| {
                row.get::<_, String>(0)
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        match matches.as_slice() {
            [] => Err(MemoirError::IdPrefixNotFound {
                prefix: prefix.to_string(),
            }),
            [single] => Ok(single.clone()),
            _ => Err(MemoirError::AmbiguousIdPrefix {
                prefix: prefix.to_string(),
            }),
        }
    }

    fn tags_for_memory(&self, id: &str) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT tag FROM tags WHERE memory_id = ?1 ORDER BY tag ASC")?;
        let rows = stmt.query_map(params![id], |row| row.get::<_, String>(0))?;
        let mut tags = Vec::new();
        for row in rows {
            tags.push(row?);
        }
        Ok(tags)
    }
}

fn append_tag_filter(sql: &mut String, values: &mut Vec<Value>, tags: &[String]) {
    if tags.is_empty() {
        return;
    }

    sql.push_str(
        " WHERE id IN (
            SELECT memory_id FROM tags
            WHERE tag IN (",
    );
    sql.push_str(&placeholders(tags.len()));
    sql.push_str(") GROUP BY memory_id HAVING COUNT(DISTINCT tag) = ?)");
    for tag in tags {
        values.push(Value::Text(tag.clone()));
    }
    values.push(Value::Integer(tags.len() as i64));
}

fn placeholders(count: usize) -> String {
    (0..count).map(|_| "?").collect::<Vec<_>>().join(", ")
}

fn escape_like(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

#[cfg(test)]
mod tests {
    use tempfile::{TempDir, tempdir};

    use super::*;

    fn sample_memory(id: &str, title: &str, tags: &[&str]) -> Memory {
        Memory {
            id: id.to_string(),
            title: title.to_string(),
            content: format!("{title} content"),
            summary: format!("{title} summary"),
            source: format!("/tmp/{title}.md"),
            tags: tags.iter().map(|tag| tag.to_string()).collect(),
            created_at: "2026-04-07 10:00:00".to_string(),
            updated_at: "2026-04-07 10:00:00".to_string(),
        }
    }

    fn repository() -> (TempDir, Repository) {
        let dir = tempdir().unwrap();
        let repo = Repository::open(&dir.path().join("memoir.db")).unwrap();
        (dir, repo)
    }

    #[test]
    fn insert_and_fetch_round_trip() {
        let (_dir, mut repo) = repository();
        repo.insert_memory(&sample_memory("abcd1111", "alpha", &["rust", "note"]))
            .unwrap();

        let memory = repo.get_memory_exact("abcd1111").unwrap().unwrap();
        assert_eq!(memory.title, "alpha");
        assert_eq!(memory.tags, vec!["note".to_string(), "rust".to_string()]);
    }

    #[test]
    fn list_filters_by_tag_intersection() {
        let (_dir, mut repo) = repository();
        repo.insert_memory(&sample_memory("aaaa1111", "alpha", &["rust", "cli"]))
            .unwrap();
        repo.insert_memory(&sample_memory("bbbb2222", "beta", &["rust"]))
            .unwrap();

        let list = repo
            .list_memories(&["rust".to_string(), "cli".to_string()], 10, 0)
            .unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "aaaa1111");
    }

    #[test]
    fn search_uses_fts_and_tag_filter() {
        let (_dir, mut repo) = repository();
        let mut alpha = sample_memory("aaaa1111", "Rust ownership", &["rust", "book"]);
        alpha.content = "ownership borrow checker details".to_string();
        alpha.summary = "ownership summary".to_string();
        repo.insert_memory(&alpha).unwrap();

        let mut beta = sample_memory("bbbb2222", "Python tips", &["python"]);
        beta.content = "ownership is not here".to_string();
        repo.insert_memory(&beta).unwrap();

        let hits = repo
            .search_memories_fts("\"ownership\"", &["rust".to_string()], 10)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0.id, "aaaa1111");
    }

    #[test]
    fn update_replaces_tags_and_fts_content() {
        let (_dir, mut repo) = repository();
        let mut memory = sample_memory("abcd1111", "alpha", &["old"]);
        repo.insert_memory(&memory).unwrap();

        memory.title = "beta".to_string();
        memory.content = "new search term".to_string();
        memory.summary = "new summary".to_string();
        memory.tags = vec!["new".to_string()];
        memory.updated_at = "2026-04-08 11:00:00".to_string();
        repo.update_memory(&memory).unwrap();

        let fetched = repo.get_memory_exact("abcd1111").unwrap().unwrap();
        assert_eq!(fetched.title, "beta");
        assert_eq!(fetched.tags, vec!["new".to_string()]);

        let hits = repo.search_memories_fts("\"term\"", &[], 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0.id, "abcd1111");
    }

    #[test]
    fn delete_removes_memory_and_tags() {
        let (_dir, mut repo) = repository();
        repo.insert_memory(&sample_memory("abcd1111", "alpha", &["rust"]))
            .unwrap();
        repo.delete_memory("abcd1111").unwrap();

        assert!(repo.get_memory_exact("abcd1111").unwrap().is_none());
        assert_eq!(repo.tag_counts().unwrap().len(), 0);
    }

    #[test]
    fn resolve_prefix_errors_for_not_found_and_ambiguous() {
        let (_dir, mut repo) = repository();
        repo.insert_memory(&sample_memory("abcdef01", "alpha", &[]))
            .unwrap();
        repo.insert_memory(&sample_memory("abcdef02", "beta", &[]))
            .unwrap();

        let error = repo.resolve_id_prefix("missing").unwrap_err();
        assert!(matches!(
            error,
            MemoirError::IdPrefixNotFound { prefix } if prefix == "missing"
        ));

        let error = repo.resolve_id_prefix("abcdef").unwrap_err();
        assert!(matches!(
            error,
            MemoirError::AmbiguousIdPrefix { prefix } if prefix == "abcdef"
        ));
    }

    #[test]
    fn tag_counts_and_memory_count_are_reported() {
        let (_dir, mut repo) = repository();
        repo.insert_memory(&sample_memory("aaaa1111", "alpha", &["rust", "cli"]))
            .unwrap();
        repo.insert_memory(&sample_memory("bbbb2222", "beta", &["rust"]))
            .unwrap();

        assert_eq!(repo.memory_count().unwrap(), 2);
        assert_eq!(
            repo.tag_counts().unwrap(),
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
    }

    #[test]
    fn list_applies_offset_and_limit() {
        let (_dir, mut repo) = repository();
        repo.insert_memory(&sample_memory("aaaa1111", "alpha", &[]))
            .unwrap();
        let mut newer = sample_memory("bbbb2222", "beta", &[]);
        newer.updated_at = "2026-04-08 10:00:00".to_string();
        repo.insert_memory(&newer).unwrap();

        let list = repo.list_memories(&[], 1, 1).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "aaaa1111");
    }
}
