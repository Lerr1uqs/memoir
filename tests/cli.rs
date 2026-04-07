use assert_cmd::Command;
use predicates::prelude::predicate;
use tempfile::tempdir;

fn stdout_of(dir: &tempfile::TempDir, args: &[&str]) -> String {
    let output = Command::cargo_bin("memoir")
        .unwrap()
        .env("MEMOIR_ROOT", dir.path())
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

fn first_id_from_output(stdout: &str) -> String {
    stdout
        .lines()
        .find_map(|line| line.trim().strip_prefix("ID: "))
        .unwrap()
        .to_string()
}

#[test]
fn cli_add_list_show_round_trip() {
    let dir = tempdir().unwrap();
    let note = dir.path().join("note.md");
    std::fs::write(&note, "# CLI title\n\nbody").unwrap();

    Command::cargo_bin("memoir")
        .unwrap()
        .env("MEMOIR_ROOT", dir.path())
        .args(["add", "--content"])
        .arg(&note)
        .assert()
        .success()
        .stdout(predicate::str::contains("added"));

    Command::cargo_bin("memoir")
        .unwrap()
        .env("MEMOIR_ROOT", dir.path())
        .arg("list")
        .assert()
        .success()
        .stdout(predicate::str::contains("CLI title"));

    let stdout = stdout_of(&dir, &["list"]);
    let id = first_id_from_output(&stdout);

    Command::cargo_bin("memoir")
        .unwrap()
        .env("MEMOIR_ROOT", dir.path())
        .args(["show", &id])
        .assert()
        .success()
        .stdout(predicate::str::contains("title: CLI title"))
        .stdout(predicate::str::contains("body"));
}

#[test]
fn cli_import_and_stats_report_failures() {
    let dir = tempdir().unwrap();
    let import_dir = dir.path().join("import");
    std::fs::create_dir_all(&import_dir).unwrap();
    std::fs::write(import_dir.join("good.md"), "content").unwrap();
    std::fs::write(import_dir.join("bad.md"), "---\nunknown: true\n---\nbody").unwrap();

    Command::cargo_bin("memoir")
        .unwrap()
        .env("MEMOIR_ROOT", dir.path())
        .arg("import")
        .arg(&import_dir)
        .assert()
        .success()
        .stdout(predicate::str::contains("imported: 1"))
        .stderr(predicate::str::contains("unsupported frontmatter field"));

    Command::cargo_bin("memoir")
        .unwrap()
        .env("MEMOIR_ROOT", dir.path())
        .arg("stats")
        .assert()
        .success()
        .stdout(predicate::str::contains("memories: 1"));
}

#[test]
fn cli_long_sequence_add_search_add_delete_search_and_stats() {
    let dir = tempdir().unwrap();
    let first = dir.path().join("first.md");
    let second = dir.path().join("second.md");
    std::fs::write(&first, "ownership rules in rust").unwrap();
    std::fs::write(&second, "ownership across async tasks").unwrap();

    Command::cargo_bin("memoir")
        .unwrap()
        .env("MEMOIR_ROOT", dir.path())
        .args(["add", "--title", "First", "--content"])
        .arg(&first)
        .assert()
        .success()
        .stdout(predicate::str::contains("added"));

    let first_list = stdout_of(&dir, &["list"]);
    let first_id = first_id_from_output(&first_list);

    Command::cargo_bin("memoir")
        .unwrap()
        .env("MEMOIR_ROOT", dir.path())
        .args(["search", "ownership"])
        .assert()
        .success()
        .stdout(predicate::str::contains("First"))
        .stdout(predicate::str::contains("score:"));

    Command::cargo_bin("memoir")
        .unwrap()
        .env("MEMOIR_ROOT", dir.path())
        .args(["add", "--title", "Second", "--content"])
        .arg(&second)
        .assert()
        .success()
        .stdout(predicate::str::contains("added"));

    Command::cargo_bin("memoir")
        .unwrap()
        .env("MEMOIR_ROOT", dir.path())
        .args(["search", "ownership"])
        .assert()
        .success()
        .stdout(predicate::str::contains("First"))
        .stdout(predicate::str::contains("Second"));

    Command::cargo_bin("memoir")
        .unwrap()
        .env("MEMOIR_ROOT", dir.path())
        .args(["delete", &first_id])
        .assert()
        .success()
        .stdout(predicate::str::contains("deleted"));

    let search_after_delete = stdout_of(&dir, &["search", "ownership"]);
    assert!(!search_after_delete.contains("First"));
    assert!(search_after_delete.contains("Second"));

    Command::cargo_bin("memoir")
        .unwrap()
        .env("MEMOIR_ROOT", dir.path())
        .arg("stats")
        .assert()
        .success()
        .stdout(predicate::str::contains("memories: 1"));
}

#[test]
fn cli_long_sequence_update_search_list_and_tags_stays_consistent() {
    let dir = tempdir().unwrap();
    let original = dir.path().join("original.md");
    let updated = dir.path().join("updated.md");
    std::fs::write(&original, "alpha base note").unwrap();
    std::fs::write(
        &updated,
        "---\ntitle: Updated title\nsummary: updated summary\ntag:\n  - rewritten\n---\nomega rewritten body",
    )
    .unwrap();

    Command::cargo_bin("memoir")
        .unwrap()
        .env("MEMOIR_ROOT", dir.path())
        .args(["add", "--title", "Original", "--tags", "draft", "--content"])
        .arg(&original)
        .assert()
        .success();

    let listed_before = stdout_of(&dir, &["list"]);
    let id = first_id_from_output(&listed_before);
    assert!(listed_before.contains("Original"));

    Command::cargo_bin("memoir")
        .unwrap()
        .env("MEMOIR_ROOT", dir.path())
        .args(["update", &id, "--content"])
        .arg(&updated)
        .args(["--tags", "published"])
        .assert()
        .success()
        .stdout(predicate::str::contains("updated"));

    let alpha_search = stdout_of(&dir, &["search", "alpha"]);
    assert!(!alpha_search.contains("Updated title"));

    let omega_search = stdout_of(&dir, &["search", "omega", "--tags", "published"]);
    assert!(omega_search.contains("Updated title"));

    let listed_after = stdout_of(&dir, &["list", "--tags", "published"]);
    assert!(listed_after.contains("Updated title"));
    assert!(listed_after.contains("published"));
    assert!(listed_after.contains("rewritten"));

    let tags_output = stdout_of(&dir, &["tags"]);
    assert!(tags_output.contains("published\t1"));
    assert!(tags_output.contains("rewritten\t1"));
    assert!(!tags_output.contains("draft\t1"));
}
