use std::fs;
use std::path::Path;

use chrono::NaiveDateTime;
use serde::Serialize;
use serde_yaml::{Mapping, Value};

use crate::error::{MemoirError, Result};
use crate::model::{CheckIssue, Frontmatter, ParsedMemoryFile};

pub fn read_utf8_file(path: &Path) -> Result<String> {
    let bytes = fs::read(path).map_err(|err| MemoirError::io(path, err))?;
    String::from_utf8(bytes).map_err(|err| MemoirError::invalid_utf8(path, err))
}

pub fn parse_memory_text(
    raw: &str,
    display_path: &str,
) -> std::result::Result<ParsedMemoryFile, CheckIssue> {
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let (frontmatter, body) = split_frontmatter(raw, display_path)?;
    let frontmatter = parse_frontmatter(frontmatter, display_path)?;
    if body.trim().is_empty() {
        return Err(CheckIssue::new(display_path, "content", "memory body is empty"));
    }
    Ok(ParsedMemoryFile {
        frontmatter,
        body: body.to_string(),
    })
}

pub fn render_memory_file(frontmatter: &Frontmatter, body: &str) -> String {
    let serialized = serde_yaml::to_string(&SerializableFrontmatter {
        title: &frontmatter.title,
        date: &frontmatter.date,
        summary: frontmatter.summary.as_deref(),
    })
    .expect("serializing simple frontmatter should not fail");
    let yaml = serialized
        .strip_prefix("---\n")
        .unwrap_or(serialized.as_str())
        .trim_end();
    format!("---\n{yaml}\n---\n\n{body}")
}

pub fn generate_summary(body: &str) -> String {
    let collapsed = body
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");

    if collapsed.chars().count() <= 120 {
        return collapsed;
    }

    let mut summary = String::new();
    for (index, ch) in collapsed.chars().enumerate() {
        if index == 120 {
            break;
        }
        summary.push(ch);
    }
    summary
}

pub fn validate_date(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S").is_err() {
        return Err(MemoirError::InvalidDate {
            value: value.to_string(),
        });
    }
    Ok(trimmed.to_string())
}

fn split_frontmatter<'a>(
    raw: &'a str,
    display_path: &str,
) -> std::result::Result<(&'a str, &'a str), CheckIssue> {
    let after_open = if raw.starts_with("---\n") {
        4
    } else if raw.starts_with("---\r\n") {
        5
    } else {
        return Err(CheckIssue::new(
            display_path,
            "frontmatter",
            "memory file is missing frontmatter",
        ));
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
            return Ok((&raw[after_open..cursor], &raw[body_start..]));
        }
        if line_end == raw.len() {
            break;
        }
        cursor = line_end + 1;
    }

    Err(CheckIssue::new(
        display_path,
        "frontmatter",
        "frontmatter is missing a closing '---' delimiter",
    ))
}

fn parse_frontmatter(
    raw: &str,
    display_path: &str,
) -> std::result::Result<Frontmatter, CheckIssue> {
    let value: Value = serde_yaml::from_str(raw).map_err(|err| yaml_issue(display_path, err))?;
    let mapping = match value {
        Value::Mapping(mapping) => mapping,
        _ => {
            return Err(CheckIssue::new(
                display_path,
                "frontmatter",
                "frontmatter must be a YAML mapping",
            ));
        }
    };

    let keys = mapping
        .keys()
        .map(|value| value_to_key(value, display_path))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let unsupported = keys
        .iter()
        .filter(|key| !matches!(key.as_str(), "title" | "date" | "summary"))
        .cloned()
        .collect::<Vec<_>>();
    if !unsupported.is_empty() {
        return Err(CheckIssue::new(
            display_path,
            "frontmatter",
            format!("unsupported field: {}", unsupported.join(", ")),
        ));
    }

    let title = required_string(&mapping, display_path, "title")?;
    if title.trim().is_empty() {
        return Err(CheckIssue::new(
            display_path,
            "title",
            "title must be a non-empty string",
        ));
    }

    let date = required_string(&mapping, display_path, "date")?;
    validate_date(&date).map_err(|_| {
        CheckIssue::new(
            display_path,
            "date",
            "expected YYYY-MM-DD HH:MM:SS".to_string(),
        )
    })?;

    let summary = optional_string(&mapping, display_path, "summary")?;
    Ok(Frontmatter {
        title,
        date,
        summary,
    })
}

fn value_to_key(value: &Value, display_path: &str) -> std::result::Result<String, CheckIssue> {
    match value {
        Value::String(key) => Ok(key.clone()),
        _ => Err(CheckIssue::new(
            display_path,
            "frontmatter",
            "frontmatter keys must be strings",
        )),
    }
}

fn required_string(
    mapping: &Mapping,
    display_path: &str,
    field: &'static str,
) -> std::result::Result<String, CheckIssue> {
    let Some(value) = mapping.get(Value::String(field.to_string())) else {
        return Err(CheckIssue::new(
            display_path,
            field,
            format!("missing required field: {field}"),
        ));
    };
    match value {
        Value::String(text) => Ok(text.clone()),
        _ => Err(CheckIssue::new(
            display_path,
            field,
            format!("expected string for field: {field}"),
        )),
    }
}

fn optional_string(
    mapping: &Mapping,
    display_path: &str,
    field: &'static str,
) -> std::result::Result<Option<String>, CheckIssue> {
    let Some(value) = mapping.get(Value::String(field.to_string())) else {
        return Ok(None);
    };
    match value {
        Value::String(text) => Ok(Some(text.clone())),
        _ => Err(CheckIssue::new(
            display_path,
            field,
            format!("expected string for field: {field}"),
        )),
    }
}

fn yaml_issue(display_path: &str, err: serde_yaml::Error) -> CheckIssue {
    let location = err.location().map(|loc| (loc.line(), loc.column()));
    CheckIssue::new(display_path, "frontmatter", err.to_string()).with_location(
        location.map(|(line, _)| line),
        location.map(|(_, column)| column),
    )
}

#[derive(Debug, Serialize)]
struct SerializableFrontmatter<'a> {
    title: &'a str,
    date: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<&'a str>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_document_with_optional_summary() {
        let raw = "---\ntitle: Example\ndate: 2026-04-08 21:00:00\nsummary: quick note\n---\n\nbody";
        let parsed = parse_memory_text(raw, ".memoir/example.md").unwrap();
        assert_eq!(parsed.frontmatter.title, "Example");
        assert_eq!(parsed.frontmatter.date, "2026-04-08 21:00:00");
        assert_eq!(parsed.frontmatter.summary.as_deref(), Some("quick note"));
        assert_eq!(parsed.body, "\nbody");
    }

    #[test]
    fn parses_document_without_summary() {
        let raw = "---\ntitle: Example\ndate: 2026-04-08 21:00:00\n---\n\nbody";
        let parsed = parse_memory_text(raw, ".memoir/example.md").unwrap();
        assert_eq!(parsed.frontmatter.summary, None);
    }

    #[test]
    fn rejects_missing_frontmatter() {
        let issue = parse_memory_text("body", ".memoir/example.md").unwrap_err();
        assert_eq!(issue.field, "frontmatter");
        assert!(issue.message.contains("missing frontmatter"));
    }

    #[test]
    fn rejects_unsupported_field() {
        let raw = "---\ntitle: Example\ndate: 2026-04-08 21:00:00\nsource: nope\n---\nbody";
        let issue = parse_memory_text(raw, ".memoir/example.md").unwrap_err();
        assert_eq!(issue.field, "frontmatter");
        assert!(issue.message.contains("unsupported field: source"));
    }

    #[test]
    fn rejects_invalid_yaml_with_location() {
        let raw = "---\ntitle: [oops\ndate: 2026-04-08 21:00:00\n---\nbody";
        let issue = parse_memory_text(raw, ".memoir/example.md").unwrap_err();
        assert_eq!(issue.field, "frontmatter");
        assert!(issue.line.is_some());
        assert!(issue.column.is_some());
    }

    #[test]
    fn rejects_missing_required_fields() {
        let raw = "---\ndate: 2026-04-08 21:00:00\n---\nbody";
        let issue = parse_memory_text(raw, ".memoir/example.md").unwrap_err();
        assert_eq!(issue.field, "title");
    }

    #[test]
    fn rejects_invalid_field_type() {
        let raw = "---\ntitle:\n  nested: true\ndate: 2026-04-08 21:00:00\n---\nbody";
        let issue = parse_memory_text(raw, ".memoir/example.md").unwrap_err();
        assert_eq!(issue.field, "title");
        assert!(issue.message.contains("expected string"));
    }

    #[test]
    fn rejects_invalid_date_format() {
        let raw = "---\ntitle: Example\ndate: yesterday\n---\nbody";
        let issue = parse_memory_text(raw, ".memoir/example.md").unwrap_err();
        assert_eq!(issue.field, "date");
        assert!(issue.message.contains("YYYY-MM-DD HH:MM:SS"));
    }

    #[test]
    fn rejects_empty_body() {
        let raw = "---\ntitle: Example\ndate: 2026-04-08 21:00:00\n---\n\n";
        let issue = parse_memory_text(raw, ".memoir/example.md").unwrap_err();
        assert_eq!(issue.field, "content");
    }

    #[test]
    fn renders_document_and_skips_missing_summary() {
        let rendered = render_memory_file(
            &Frontmatter {
                title: "Example".to_string(),
                date: "2026-04-08 21:00:00".to_string(),
                summary: None,
            },
            "body",
        );
        assert!(rendered.contains("title: Example"));
        assert!(rendered.contains("date: 2026-04-08 21:00:00"));
        assert!(!rendered.contains("summary:"));
    }

    #[test]
    fn generates_summary_with_collapse_and_truncation() {
        let body = " line1 \n\n line2 \n\n".repeat(40);
        let summary = generate_summary(&body);
        assert!(summary.starts_with("line1 line2"));
        assert_eq!(summary.chars().count(), 120);
    }

    #[test]
    fn validates_date_format() {
        assert!(validate_date("2026-04-08 21:00:00").is_ok());
        assert!(validate_date("2026-04-08").is_err());
    }
}
