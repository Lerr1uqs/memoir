use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime};
use serde_yaml::{Mapping, Value};

use crate::error::{MemoirError, Result};
use crate::model::ParsedDocument;

pub fn parse_markdown_file(path: &Path) -> Result<ParsedDocument> {
    let raw = fs::read_to_string(path).map_err(|err| MemoirError::io(path, err))?;
    parse_markdown_document(&raw)
}

pub fn parse_markdown_document(raw: &str) -> Result<ParsedDocument> {
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let (frontmatter, body) = split_frontmatter(raw)?;
    if body.trim().is_empty() {
        return Err(MemoirError::EmptyContent);
    }

    let mut document = ParsedDocument {
        title: None,
        summary: None,
        source: None,
        tags: Vec::new(),
        date: None,
        content: body.to_string(),
    };

    if let Some(frontmatter) = frontmatter {
        populate_frontmatter(frontmatter, &mut document)?;
    }

    Ok(document)
}

pub fn normalize_tags(tags: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut unique = BTreeSet::new();
    for tag in tags {
        for piece in split_tag_string(&tag) {
            if !piece.is_empty() {
                unique.insert(piece);
            }
        }
    }
    unique.into_iter().collect()
}

pub fn generate_summary(content: &str) -> String {
    let collapsed = content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");

    let mut summary = String::new();
    for (index, ch) in collapsed.chars().enumerate() {
        if index == 120 {
            summary.push_str("...");
            break;
        }
        summary.push(ch);
    }

    if summary.is_empty() {
        collapsed
    } else {
        summary
    }
}

pub fn derive_title(content: &str, fallback_path: Option<&Path>) -> Result<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            let heading = trimmed.trim_start_matches('#').trim();
            if !heading.is_empty() {
                return Ok(truncate_chars(heading, 80));
            }
        }
        if !trimmed.is_empty() {
            return Ok(truncate_chars(trimmed, 80));
        }
    }

    if let Some(path) = fallback_path {
        if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
            let stem = stem.trim();
            if !stem.is_empty() {
                return Ok(truncate_chars(stem, 80));
            }
        }
    }

    Err(MemoirError::EmptyTitle)
}

pub fn normalize_datetime(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(MemoirError::InvalidDate {
            value: value.to_string(),
        });
    }

    if let Ok(parsed) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S") {
        return Ok(parsed.format("%Y-%m-%d %H:%M:%S").to_string());
    }

    if let Ok(parsed) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M") {
        return Ok(parsed.format("%Y-%m-%d %H:%M:%S").to_string());
    }

    if let Ok(parsed) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        return Ok(parsed
            .and_hms_opt(0, 0, 0)
            .expect("midnight is always valid")
            .format("%Y-%m-%d %H:%M:%S")
            .to_string());
    }

    if let Ok(parsed) = DateTime::parse_from_rfc3339(trimmed) {
        return Ok(parsed
            .with_timezone(&Local)
            .naive_local()
            .format("%Y-%m-%d %H:%M:%S")
            .to_string());
    }

    Err(MemoirError::InvalidDate {
        value: value.to_string(),
    })
}

pub fn current_timestamp() -> String {
    Local::now()
        .naive_local()
        .format("%Y-%m-%d %H:%M:%S")
        .to_string()
}

fn populate_frontmatter(frontmatter: &str, document: &mut ParsedDocument) -> Result<()> {
    let value: Value = serde_yaml::from_str(frontmatter)?;
    let mapping = match value {
        Value::Null => return Ok(()),
        Value::Mapping(mapping) => mapping,
        _ => return Err(MemoirError::FrontmatterMustBeMapping),
    };

    let unsupported = mapping
        .keys()
        .map(value_to_key)
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .filter(|key| {
            !matches!(
                key.as_str(),
                "title" | "summary" | "source" | "date" | "tag" | "tags"
            )
        })
        .collect::<Vec<_>>();
    if !unsupported.is_empty() {
        return Err(MemoirError::UnsupportedFrontmatterFields(
            unsupported.join(", "),
        ));
    }

    if mapping.contains_key(Value::String("tag".to_string()))
        && mapping.contains_key(Value::String("tags".to_string()))
    {
        return Err(MemoirError::ConflictingTagFields);
    }

    document.title = extract_optional_string(&mapping, "title")?;
    document.summary = extract_optional_string(&mapping, "summary")?;
    document.source = extract_optional_string(&mapping, "source")?;
    document.date = extract_optional_string(&mapping, "date")?
        .map(|value| normalize_datetime(&value))
        .transpose()?;

    let tags = if let Some(value) = mapping.get(Value::String("tag".to_string())) {
        parse_tags_value(value)?
    } else if let Some(value) = mapping.get(Value::String("tags".to_string())) {
        parse_tags_value(value)?
    } else {
        Vec::new()
    };
    document.tags = normalize_tags(tags);

    Ok(())
}

fn split_frontmatter(raw: &str) -> Result<(Option<&str>, &str)> {
    let after_open = if raw.starts_with("---\n") {
        4
    } else if raw.starts_with("---\r\n") {
        5
    } else {
        return Ok((None, raw));
    };

    let mut cursor = after_open;
    while cursor <= raw.len() {
        let line_end = raw[cursor..]
            .find('\n')
            .map(|offset| cursor + offset)
            .unwrap_or(raw.len());
        let mut line = &raw[cursor..line_end];
        if let Some(stripped) = line.strip_suffix('\r') {
            line = stripped;
        }
        if line == "---" {
            let body_start = if line_end < raw.len() {
                line_end + 1
            } else {
                raw.len()
            };
            return Ok((Some(&raw[after_open..cursor]), &raw[body_start..]));
        }
        if line_end == raw.len() {
            break;
        }
        cursor = line_end + 1;
    }

    Err(MemoirError::UnterminatedFrontmatter)
}

fn value_to_key(value: &Value) -> Result<String> {
    match value {
        Value::String(key) => Ok(key.clone()),
        _ => Err(MemoirError::InvalidFrontmatterKey),
    }
}

fn extract_optional_string(mapping: &Mapping, key: &'static str) -> Result<Option<String>> {
    let Some(value) = mapping.get(Value::String(key.to_string())) else {
        return Ok(None);
    };

    match value {
        Value::Null => Ok(None),
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                Ok(Some(trimmed.to_string()))
            }
        }
        _ => Err(MemoirError::InvalidFrontmatterType {
            field: key,
            expected: "string",
        }),
    }
}

fn parse_tags_value(value: &Value) -> Result<Vec<String>> {
    match value {
        Value::Null => Ok(Vec::new()),
        Value::String(text) => Ok(split_tag_string(text)),
        Value::Sequence(items) => items
            .iter()
            .map(|item| match item {
                Value::String(text) => Ok(text.trim().to_string()),
                _ => Err(MemoirError::InvalidFrontmatterType {
                    field: "tag",
                    expected: "string or string list",
                }),
            })
            .collect(),
        _ => Err(MemoirError::InvalidFrontmatterType {
            field: "tag",
            expected: "string or string list",
        }),
    }
}

fn split_tag_string(value: &str) -> Vec<String> {
    value
        .split([',', '，'])
        .flat_map(|piece| piece.split('\n'))
        .map(str::trim)
        .filter(|piece| !piece.is_empty())
        .map(str::to_string)
        .collect()
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (index, ch) in value.chars().enumerate() {
        if index == max_chars {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_markdown_without_frontmatter() {
        let document = parse_markdown_document("# Title\n\nbody").unwrap();
        assert_eq!(document.title, None);
        assert_eq!(document.content, "# Title\n\nbody");
    }

    #[test]
    fn parses_valid_frontmatter_with_list_tags() {
        let raw = "---\ntitle: Example\ndate: 2026-04-07 12:34:56\nsummary: quick note\ntag:\n  - rust\n  - 笔记\nsource: /tmp/x.md\n---\n\ncontent";
        let document = parse_markdown_document(raw).unwrap();
        assert_eq!(document.title.as_deref(), Some("Example"));
        assert_eq!(document.summary.as_deref(), Some("quick note"));
        assert_eq!(document.source.as_deref(), Some("/tmp/x.md"));
        assert_eq!(document.date.as_deref(), Some("2026-04-07 12:34:56"));
        assert_eq!(document.tags, vec!["rust".to_string(), "笔记".to_string()]);
        assert_eq!(document.content, "\ncontent");
    }

    #[test]
    fn parses_tag_string_and_deduplicates() {
        let raw = "---\ntag: rust, 笔记, rust\n---\nbody";
        let document = parse_markdown_document(raw).unwrap();
        assert_eq!(document.tags, vec!["rust".to_string(), "笔记".to_string()]);
    }

    #[test]
    fn rejects_unsupported_frontmatter_field() {
        let raw = "---\nunknown: true\n---\nbody";
        let error = parse_markdown_document(raw).unwrap_err();
        assert!(matches!(
            error,
            MemoirError::UnsupportedFrontmatterFields(fields) if fields == "unknown"
        ));
    }

    #[test]
    fn rejects_conflicting_tag_fields() {
        let raw = "---\ntag: rust\ntags:\n  - note\n---\nbody";
        let error = parse_markdown_document(raw).unwrap_err();
        assert!(matches!(error, MemoirError::ConflictingTagFields));
    }

    #[test]
    fn rejects_invalid_yaml() {
        let raw = "---\ntitle: [oops\n---\nbody";
        let error = parse_markdown_document(raw).unwrap_err();
        assert!(matches!(error, MemoirError::Yaml(_)));
    }

    #[test]
    fn rejects_unterminated_frontmatter() {
        let raw = "---\ntitle: nope\nbody";
        let error = parse_markdown_document(raw).unwrap_err();
        assert!(matches!(error, MemoirError::UnterminatedFrontmatter));
    }

    #[test]
    fn rejects_invalid_title_type() {
        let raw = "---\ntitle:\n  nested: true\n---\nbody";
        let error = parse_markdown_document(raw).unwrap_err();
        assert!(matches!(
            error,
            MemoirError::InvalidFrontmatterType {
                field: "title",
                expected: "string"
            }
        ));
    }

    #[test]
    fn rejects_non_string_frontmatter_key() {
        let raw = "---\n1: nope\n---\nbody";
        let error = parse_markdown_document(raw).unwrap_err();
        assert!(matches!(error, MemoirError::InvalidFrontmatterKey));
    }

    #[test]
    fn rejects_invalid_date() {
        let raw = "---\ndate: yesterday-ish\n---\nbody";
        let error = parse_markdown_document(raw).unwrap_err();
        assert!(matches!(
            error,
            MemoirError::InvalidDate { value } if value == "yesterday-ish"
        ));
    }

    #[test]
    fn rejects_invalid_tag_item_type() {
        let raw = "---\ntag:\n  - rust\n  - 1\n---\nbody";
        let error = parse_markdown_document(raw).unwrap_err();
        assert!(matches!(
            error,
            MemoirError::InvalidFrontmatterType {
                field: "tag",
                expected: "string or string list"
            }
        ));
    }

    #[test]
    fn rejects_empty_body() {
        let raw = "---\ntitle: Empty\n---\n\n";
        let error = parse_markdown_document(raw).unwrap_err();
        assert!(matches!(error, MemoirError::EmptyContent));
    }

    #[test]
    fn parses_windows_line_endings() {
        let raw = "---\r\ntitle: Windows\r\nsummary: sample\r\n---\r\nline1\r\nline2\r\n";
        let document = parse_markdown_document(raw).unwrap();
        assert_eq!(document.title.as_deref(), Some("Windows"));
        assert_eq!(document.content, "line1\r\nline2\r\n");
    }

    #[test]
    fn normalizes_supported_dates() {
        assert_eq!(
            normalize_datetime("2026-04-07").unwrap(),
            "2026-04-07 00:00:00"
        );
        assert_eq!(
            normalize_datetime("2026-04-07 07:08").unwrap(),
            "2026-04-07 07:08:00"
        );
        assert_eq!(
            normalize_datetime("2026-04-07T07:08:09+00:00").unwrap(),
            "2026-04-07 15:08:09"
        );
    }

    #[test]
    fn derives_title_from_heading_or_path() {
        let heading = derive_title("# Hello\nbody", None).unwrap();
        assert_eq!(heading, "Hello");

        let fallback = derive_title("   \n", Some(Path::new("/tmp/example.md"))).unwrap();
        assert_eq!(fallback, "example");
    }

    #[test]
    fn generates_summary_with_truncation() {
        let content = "line one\n\nline two ".repeat(20);
        let summary = generate_summary(&content);
        assert!(summary.starts_with("line one line two"));
        assert!(summary.ends_with("..."));
    }

    #[test]
    fn normalize_tags_splits_and_sorts() {
        let tags = normalize_tags(vec![
            " beta ".to_string(),
            "alpha, beta".to_string(),
            "中文".to_string(),
        ]);
        assert_eq!(
            tags,
            vec!["alpha".to_string(), "beta".to_string(), "中文".to_string()]
        );
    }
}
