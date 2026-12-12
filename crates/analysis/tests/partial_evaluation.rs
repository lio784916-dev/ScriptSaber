#[test]
fn recovers_declarations_after_a_failed_segmented_transform() {
    let source = "blade {
        let body = box(4mm, 8mm, 12mm, segments = 3)
            .scale(x = 2).move(radius = 20mm, angle = 90deg)
            .rotate(z = 90deg, pivot = center)
            .scale(0)
        let later = sphere(8mm, rings = 3)
    } grip {} trail {}";
    let analysis = scriptsaber_analysis::analyze(source);
    assert_eq!(analysis.diagnostics().len(), 1);
    assert!(analysis.declarations().iter().any(|binding| {
        binding.name == "later" && binding.value_type == scriptsaber_model::ValueType::Mesh
    }));
}
