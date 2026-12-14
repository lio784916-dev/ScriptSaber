use scriptsaber_authoring::catalog::Catalog;

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "作例の登録漏れを検出するため、試験でリポジトリ内の実ファイルを列挙する"
)]
fn builtin_catalog_matches_all_example_files_once() {
    let mut files: Vec<_> =
        std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "scriptsaber"))
            .map(|path| format!("builtin/{}", path.file_stem().unwrap().to_str().unwrap()))
            .collect();
    let mut ids: Vec<_> = Catalog::new(str::to_owned)
        .unwrap()
        .entries
        .into_iter()
        .map(|entry| entry.id)
        .collect();
    files.sort();
    ids.sort();
    assert!(!files.is_empty());
    assert_eq!(ids, files);
}

#[test]
fn catalog_lists_file_names_without_the_scriptsaber_extension() {
    let mut catalog = Catalog::new(str::to_owned).unwrap();
    let entries = serde_json::from_str(r#"[{"id":"a","name":"halo.scriptsaber"},{"id":"b","name":"LOUD.ScriptSaber"},{"id":"c","name":"plain"},{"id":"d","name":".scriptsaber"},{"id":"e","name":"halo.scriptsaber"}]"#).unwrap();
    catalog.sync(entries, str::to_owned).unwrap();
    for (id, name) in [
        ("a", "halo"),
        ("b", "LOUD"),
        ("c", "plain"),
        ("d", ".scriptsaber"),
        ("e", "halo"),
    ] {
        let entry = &catalog.entries[catalog.index(id).unwrap()];
        assert_eq!((entry.display_name(), entry.title()), (name, name));
    }
    let index = catalog.index("a").unwrap();
    let entry = &mut catalog.entries[index];
    entry.title = "Halo".into();
    assert_eq!((entry.display_name(), entry.title()), ("halo", "Halo"));
}
