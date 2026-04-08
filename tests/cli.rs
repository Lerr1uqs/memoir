use assert_cmd::Command;
use predicates::prelude::predicate;
use tempfile::tempdir;

fn stdout_of(dir: &tempfile::TempDir, args: &[&str]) -> String {
    let output = Command::cargo_bin("memoir")
        .unwrap()
        .current_dir(dir.path())
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

fn first_ranked_id(stdout: &str) -> String {
    stdout
        .lines()
        .find_map(|line| line.trim().strip_prefix("ID: "))
        .unwrap()
        .to_string()
}

fn added_id(stdout: &str) -> String {
    first_ranked_id(stdout)
}

fn is_short_id(value: &str) -> bool {
    value.len() == 8
        && value
            .chars()
            .all(|ch| ch.is_ascii_digit() || ('a'..='f').contains(&ch))
}

#[test]
fn cli_init_add_list_search_and_remove_round_trip() {
    let dir = tempdir().unwrap();
    let note = dir.path().join("note.md");
    std::fs::write(&note, "borrow checker and ownership").unwrap();

    Command::cargo_bin("memoir")
        .unwrap()
        .current_dir(dir.path())
        .arg("init")
        .assert()
        .success()
        .stdout(predicate::str::contains("initialized .memoir"));

    let add_output = Command::cargo_bin("memoir")
        .unwrap()
        .current_dir(dir.path())
        .args([
            "add",
            "--filepath",
            "note.md",
            "--title",
            "Borrow checker note",
            "--date",
            "2026-04-08 21:00:00",
            "--category",
            "rust/core",
        ])
        .output()
        .unwrap();
    assert!(add_output.status.success());
    let add_stdout = String::from_utf8(add_output.stdout).unwrap();
    let id = added_id(&add_stdout);
    assert!(is_short_id(&id));
    assert!(add_stdout.contains("已添加: Borrow checker note"));
    assert!(add_stdout.contains("    ID: "));

    Command::cargo_bin("memoir")
        .unwrap()
        .current_dir(dir.path())
        .arg("list")
        .assert()
        .success()
        .stdout(predicate::str::contains("Borrow checker note"))
        .stdout(predicate::str::contains(".memoir/rust/core/"));

    Command::cargo_bin("memoir")
        .unwrap()
        .current_dir(dir.path())
        .args(["search", "borrow"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Borrow checker note (score:"))
        .stdout(predicate::str::contains("    ID:"))
        .stdout(predicate::str::contains(&id));

    Command::cargo_bin("memoir")
        .unwrap()
        .current_dir(dir.path())
        .args(["remove", "--id", &id])
        .assert()
        .success()
        .stdout(predicate::str::contains("已删除: Borrow checker note"));

    let listed_after = stdout_of(&dir, &["list"]);
    assert!(!listed_after.contains("Borrow checker note"));
}

#[test]
fn cli_init_accepts_project_path_argument() {
    let dir = tempdir().unwrap();

    Command::cargo_bin("memoir")
        .unwrap()
        .current_dir(dir.path())
        .args(["init", "."])
        .assert()
        .success()
        .stdout(predicate::str::contains("initialized .memoir"));

    assert!(dir.path().join(".memoir").is_dir());
}

#[test]
fn cli_update_moves_category_and_replaces_body() {
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("initial.md"), "alpha sequence").unwrap();
    std::fs::write(dir.path().join("replacement.md"), "omega sequence updated").unwrap();

    Command::cargo_bin("memoir")
        .unwrap()
        .current_dir(dir.path())
        .arg("init")
        .assert()
        .success();

    let add_stdout = stdout_of(
        &dir,
        &[
            "add",
            "--filepath",
            "initial.md",
            "--title",
            "Initial",
            "--date",
            "2026-04-08 21:00:00",
            "--category",
            "draft",
        ],
    );
    let id = added_id(&add_stdout);

    Command::cargo_bin("memoir")
        .unwrap()
        .current_dir(dir.path())
        .args([
            "update",
            "--id",
            &id,
            "--title",
            "Updated",
            "--summary",
            "manual summary",
            "--date",
            "2026-04-08 22:00:00",
            "--category",
            "published/final",
            "--filepath",
            "replacement.md",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("已更新: Updated"))
        .stdout(predicate::str::contains("    路径: .memoir/published/final/"));

    let search_stdout = stdout_of(&dir, &["search", "omega"]);
    assert!(search_stdout.contains("Updated"));
    assert!(!search_stdout.contains("Initial"));
}

#[test]
fn cli_list_supports_sorting_and_category_filter() {
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("a.md"), "body a").unwrap();
    std::fs::write(dir.path().join("b.md"), "body b").unwrap();
    std::fs::write(dir.path().join("c.md"), "body c").unwrap();

    stdout_of(&dir, &["init"]);
    stdout_of(
        &dir,
        &[
            "add",
            "--filepath",
            "a.md",
            "--title",
            "Zulu",
            "--date",
            "2026-04-08 21:00:00",
            "--category",
            "cat/a",
        ],
    );
    stdout_of(
        &dir,
        &[
            "add",
            "--filepath",
            "b.md",
            "--title",
            "Alpha",
            "--date",
            "2026-04-08 22:00:00",
            "--category",
            "cat/a/deep",
        ],
    );
    stdout_of(
        &dir,
        &[
            "add",
            "--filepath",
            "c.md",
            "--title",
            "Middle",
            "--date",
            "2026-04-08 20:00:00",
            "--category",
            "cat/b",
        ],
    );

    let filtered = stdout_of(
        &dir,
        &["list", "--category", "cat/a", "--sort-by", "title", "--limit", "10"],
    );
    assert!(filtered.contains("Alpha"));
    assert!(filtered.contains("Zulu"));
    assert!(!filtered.contains("Middle"));
    assert!(filtered.contains("    路径: .memoir/"));
    assert!(filtered.contains("    摘要: "));
    assert!(filtered.contains("    时间: "));
}

#[test]
fn cli_search_accepts_multiple_positional_keywords() {
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("one.md"), "borrow checker flow").unwrap();
    std::fs::write(dir.path().join("two.md"), "ownership transfer only").unwrap();

    stdout_of(&dir, &["init"]);
    stdout_of(
        &dir,
        &[
            "add",
            "--filepath",
            "one.md",
            "--title",
            "One",
            "--date",
            "2026-04-08 21:00:00",
        ],
    );
    stdout_of(
        &dir,
        &[
            "add",
            "--filepath",
            "two.md",
            "--title",
            "Two",
            "--date",
            "2026-04-08 21:05:00",
        ],
    );

    let stdout = stdout_of(&dir, &["search", "borrow", "ownership", "--limit", "1"]);
    assert!(stdout.contains("(score:"));
    assert!(stdout.contains("One") || stdout.contains("Two"));
}

#[test]
fn cli_check_reports_precise_errors() {
    let dir = tempdir().unwrap();
    stdout_of(&dir, &["init"]);
    std::fs::create_dir_all(dir.path().join(".memoir/bad/path")).unwrap();
    std::fs::write(
        dir.path().join(".memoir/bad/path/not-a-uuid.md"),
        "---\ntitle: Broken\nsummary: ok\n---\nbody",
    )
    .unwrap();

    Command::cargo_bin("memoir")
        .unwrap()
        .current_dir(dir.path())
        .arg("check")
        .assert()
        .failure()
        .stderr(predicate::str::contains("ERROR path=.memoir/bad/path/not-a-uuid.md"))
        .stderr(predicate::str::contains("field=id"))
        .stderr(predicate::str::contains("field=date"));
}

#[test]
fn cli_long_sequence_multiple_rounds_stay_consistent() {
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("one.md"), "thread sequence one").unwrap();
    std::fs::write(dir.path().join("two.md"), "thread sequence two").unwrap();
    std::fs::write(dir.path().join("three.md"), "agent repair path").unwrap();

    stdout_of(&dir, &["init"]);

    let first = stdout_of(
        &dir,
        &[
            "add",
            "--filepath",
            "one.md",
            "--title",
            "One",
            "--date",
            "2026-04-08 21:00:00",
            "--category",
            "ops",
        ],
    );
    let first_id = added_id(&first);

    let second = stdout_of(
        &dir,
        &[
            "add",
            "--filepath",
            "two.md",
            "--title",
            "Two",
            "--date",
            "2026-04-08 21:10:00",
            "--category",
            "ops",
        ],
    );
    let second_id = added_id(&second);

    let initial_search = stdout_of(&dir, &["search", "thread", "--category", "ops"]);
    assert!(initial_search.contains("One (score:"));
    assert!(initial_search.contains("Two (score:"));

    stdout_of(
        &dir,
        &[
            "update",
            "--id",
            &first_id,
            "--title",
            "One updated",
            "--category",
            "ops/fixed",
            "--filepath",
            "three.md",
        ],
    );

    let repair_search = stdout_of(&dir, &["search", "repair"]);
    assert!(repair_search.contains("One updated (score:"));
    assert!(!repair_search.contains("Two"));

    stdout_of(&dir, &["remove", "--id", &second_id]);
    let listed = stdout_of(&dir, &["list", "--category", "ops"]);
    assert!(listed.contains("One updated"));
    assert!(!listed.contains("Two"));

    let remaining_id = first_ranked_id(&listed);
    assert_eq!(remaining_id, first_id);

    Command::cargo_bin("memoir")
        .unwrap()
        .current_dir(dir.path())
        .arg("check")
        .assert()
        .success()
        .stdout(predicate::str::contains("ok: 1 files checked"));
}
