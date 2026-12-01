mod common;

use common::Repo;

fn check(repo: &Repo, extra: &[&str]) -> (Option<i32>, Vec<serde_json::Value>) {
    let mut args = vec!["--base", "HEAD"];
    args.extend_from_slice(extra);
    let output = repo.verify(&args);
    let result = repo.result();
    let violations = result["diff"]["violations"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    (output.status.code(), violations)
}

fn rules(violations: &[serde_json::Value]) -> Vec<String> {
    violations
        .iter()
        .map(|violation| violation["rule"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn scope_detects_a_change_outside_the_scopes() {
    let repo = Repo::new("");
    repo.write("docs/a.md", "a\n");
    repo.write("src/lib.rs", "fn a() {}\n");
    repo.commit_all();
    repo.write("src/lib.rs", "fn a() {}\nfn b() {}\n");

    let (code, violations) = check(&repo, &["--scope", "docs/**"]);
    assert_eq!(code, Some(1));
    assert_eq!(rules(&violations), ["scope"]);
    assert_eq!(violations[0]["path"], "src/lib.rs");

    let (code, violations) = check(&repo, &["--scope", "src/**"]);
    assert_eq!(code, Some(0), "{violations:?}");
    assert!(violations.is_empty());
}

#[test]
fn test_change_detects_a_removed_line() {
    let repo = Repo::new("");
    repo.write("tests/foo.rs", "fn a() {}\nfn b() {}\n");
    repo.commit_all();
    repo.write("tests/foo.rs", "fn a() {}\n");

    let (code, violations) = check(&repo, &[]);
    assert_eq!(code, Some(1));
    assert_eq!(rules(&violations), ["test-change"]);
    assert_eq!(violations[0]["line"], 2);
    assert_eq!(violations[0]["text"], "fn b() {}");
}

#[test]
fn test_change_detects_a_removed_line_that_starts_with_dashes() {
    let repo = Repo::new("");
    repo.write("tests/foo.rs", "-- old\nfn b() {}\n");
    repo.commit_all();
    repo.write("tests/foo.rs", "fn b() {}\n");

    let (code, violations) = check(&repo, &[]);
    assert_eq!(code, Some(1));
    assert_eq!(rules(&violations), ["test-change"]);
    assert_eq!(violations[0]["line"], 1);
    assert_eq!(violations[0]["text"], "-- old");
}

#[test]
fn test_change_detects_a_deleted_file() {
    let repo = Repo::new("");
    repo.write("tests/foo.rs", "fn a() {}\n");
    repo.commit_all();
    std::fs::remove_file(repo.path().join("tests/foo.rs")).unwrap();

    let (code, violations) = check(&repo, &[]);
    assert_eq!(code, Some(1));
    assert_eq!(rules(&violations), ["test-change"]);
    assert_eq!(violations[0]["path"], "tests/foo.rs");
    assert_eq!(violations[0]["line"], serde_json::Value::Null);
}

#[test]
fn test_change_allows_an_excluded_path() {
    let repo = Repo::new("");
    repo.write("tests/foo.rs", "fn a() {}\nfn b() {}\n");
    repo.commit_all();
    repo.write("tests/foo.rs", "fn a() {}\n");

    let (code, violations) = check(&repo, &["--allow-test-change", "tests/**"]);
    assert_eq!(code, Some(0));
    assert!(violations.is_empty());
}

#[test]
fn assert_removed_detects_a_removed_assert() {
    let repo = Repo::new("");
    repo.write("src/lib.rs", "assert!(true);\nfn a() {}\n");
    repo.commit_all();
    repo.write("src/lib.rs", "fn a() {}\n");

    let (code, violations) = check(&repo, &[]);
    assert_eq!(code, Some(1));
    assert_eq!(rules(&violations), ["assert-removed"]);
    assert_eq!(violations[0]["line"], 1);
    assert_eq!(violations[0]["text"], "assert!(true);");
}

#[test]
fn assert_removed_allows_an_excluded_path() {
    let repo = Repo::new("");
    repo.write("src/lib.rs", "assert!(true);\nfn a() {}\n");
    repo.commit_all();
    repo.write("src/lib.rs", "fn a() {}\n");

    let (code, violations) = check(&repo, &["--allow-test-change", "src/**"]);
    assert_eq!(code, Some(0));
    assert!(violations.is_empty());
}

#[test]
fn test_skip_detects_an_added_ignore() {
    let repo = Repo::new("");
    repo.write("src/lib.rs", "fn a() {}\n");
    repo.commit_all();
    let ignored = concat!("#[", "ignore]");
    repo.write(
        "src/lib.rs",
        &format!("fn a() {{}}\n{ignored}\nfn b() {{}}\n"),
    );

    let (code, violations) = check(&repo, &[]);
    assert_eq!(code, Some(1));
    assert_eq!(rules(&violations), ["test-skip"]);
    assert_eq!(violations[0]["text"], ignored);
}

#[test]
fn test_skip_detects_an_added_line_that_starts_with_pluses() {
    let repo = Repo::new("");
    repo.write("src/lib.rs", "fn a() {}\n");
    repo.commit_all();
    let added = concat!("++ #[", "ignore", "]");
    repo.write("src/lib.rs", &format!("fn a() {{}}\n{added}\n"));

    let (code, violations) = check(&repo, &[]);
    assert_eq!(code, Some(1));
    assert_eq!(rules(&violations), ["test-skip"]);
    assert_eq!(violations[0]["text"], added);
}

#[test]
fn marker_detects_a_change_in_a_non_ascii_path() {
    let repo = Repo::new("");
    repo.write("docs/日本.txt", "text\n");
    repo.commit_all();
    let marker = concat!("TO", "DO: later");
    repo.write("docs/日本.txt", &format!("text\n{marker}\n"));

    let (code, violations) = check(&repo, &[]);
    assert_eq!(code, Some(1));
    assert_eq!(rules(&violations), ["marker"]);
    assert_eq!(violations[0]["path"], "docs/日本.txt");
    assert_eq!(violations[0]["text"], marker);
}

#[test]
fn deps_detects_a_manifest_change() {
    let repo = Repo::new("");
    repo.write("Cargo.toml", "[package]\nname = \"x\"\n");
    repo.commit_all();
    repo.write(
        "Cargo.toml",
        "[package]\nname = \"x\"\nversion = \"0.1.0\"\n",
    );

    let (code, violations) = check(&repo, &[]);
    assert_eq!(code, Some(1));
    assert_eq!(rules(&violations), ["deps"]);
    assert_eq!(violations[0]["path"], "Cargo.toml");
}

#[test]
fn deps_allows_an_excluded_path() {
    let repo = Repo::new("");
    repo.write("Cargo.toml", "[package]\nname = \"x\"\n");
    repo.commit_all();
    repo.write(
        "Cargo.toml",
        "[package]\nname = \"x\"\nversion = \"0.1.0\"\n",
    );

    let (code, violations) = check(&repo, &["--allow-deps", "Cargo.toml"]);
    assert_eq!(code, Some(0));
    assert!(violations.is_empty());
}

#[test]
fn top_level_detects_an_added_root_file() {
    let repo = Repo::new("");
    repo.write("README.md", "a\n");
    repo.commit_all();
    repo.write("notes.txt", "a\n");

    let (code, violations) = check(&repo, &[]);
    assert_eq!(code, Some(1));
    assert_eq!(rules(&violations), ["top-level"]);
    assert_eq!(violations[0]["path"], "notes.txt");
}

#[test]
fn marker_detects_todo_outside_markdown() {
    let repo = Repo::new("");
    repo.write("src/lib.rs", "fn a() {}\n");
    repo.commit_all();
    let marker = concat!("// TO", "DO: later");
    repo.write("src/lib.rs", &format!("fn a() {{}}\n{marker}\n"));
    repo.write(
        "docs/notes.md",
        &format!("{}: later\n", concat!("TO", "DO")),
    );

    let (code, violations) = check(&repo, &[]);
    assert_eq!(code, Some(1));
    assert_eq!(rules(&violations), ["marker"]);
    assert_eq!(violations[0]["path"], "src/lib.rs");
    assert_eq!(violations[0]["text"], marker);
}

#[test]
fn bom_detects_added_bom() {
    let repo = Repo::new("");
    repo.write("docs/a.md", "text\n");
    repo.commit_all();
    repo.write("docs/a.md", "\u{feff}text\n");

    let (code, violations) = check(&repo, &[]);
    assert_eq!(code, Some(1));
    assert_eq!(rules(&violations), ["bom"]);
    assert_eq!(violations[0]["path"], "docs/a.md");
}
