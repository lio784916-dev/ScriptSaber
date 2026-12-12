use scriptsaber_authoring::catalog::Catalog;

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
