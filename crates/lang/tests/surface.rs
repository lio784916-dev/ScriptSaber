use scriptsaber_lang::open;
use scriptsaber_model::{BladeColor, ColorTexture, MeshMaterial, Noise, NormalMap};

const PREFIX: &str = "let grain = texture.noise(scale = 1.5mm, seed = 7)\n";
const BLADE: &str = "\nblade { let b = box(1mm, 1mm, 1mm) }";
#[test]
fn applies_materials_in_source_order_and_lights_them_by_default() {
    let source = br#"
        param finish = 90deg range(0deg, 360deg) step(15deg)
        let ratio = finish / 360deg
        let grain = texture.noise(scale = 2mm, seed = 42)
        let paint = material().color(#102030).emission(2)
            .metallic(0).roughness(ratio * 2).fresnel(0.04)
            .bloom(1).texture(grain.range(0.25, 1))
        let bloomOnly = material().bloom(0)
        let normalOnly = material().normalMap(grain.toNormal(height = 1mm))
        let bounds = material().metallic(1).roughness(0).fresnel(1)
        blade {
            let a = box(1mm, 1mm, 1mm).color(#FFFFFF).emission(8)
                .material(paint).color(#010203).emission(0)
            let b = box(1mm, 1mm, 1mm).material(paint).material(bloomOnly)
            let c = box(1mm, 1mm, 1mm).material(normalOnly)
            let d = box(1mm, 1mm, 1mm).material(bounds)
        }
        grip {}
        trail {}
    "#;
    let definition = open(source).unwrap();
    let [a, b, c, d] = definition.meshes() else {
        panic!("expected four meshes");
    };
    let noise = Noise {
        scale: 0.002,
        seed: 42,
    };
    assert_eq!(
        a.material(),
        MeshMaterial {
            color: BladeColor::FixedSrgb([1, 2, 3]),
            emission: 0.0,
            bloom: 1.0,
            texture: Some(ColorTexture::Noise {
                noise,
                range: [0.25, 1.0]
            }),
            ..MeshMaterial::default()
        }
    );
    assert_eq!(b.material(), MeshMaterial::default());
    assert!(!b.material().unlit);
    assert_eq!(
        c.material(),
        MeshMaterial {
            normal_map: Some(NormalMap {
                noise,
                height: 0.001
            }),
            ..MeshMaterial::default()
        }
    );
    assert_eq!(
        d.material(),
        MeshMaterial {
            metallic: 1.0,
            roughness: 0.0,
            fresnel: 1.0,
            ..MeshMaterial::default()
        }
    );
}

#[test]
fn unlit_preserves_color_texture_emission_and_bloom() {
    let source = format!(
        "{PREFIX}let pattern = material().texture(grain).bloom(0.5)\n\
         let flat = material().unlit().texture(grain).bloom(0.5)\n\
         blade {{\n\
             let a = sphere(1mm).material(flat).color(#010203).emission(2)\n\
             let b = sphere(1mm).material(pattern).unlit().color(#010203).emission(2)\n\
         }}\n\
         grip {{}}\n\
         trail {{}}"
    );
    let definition = open(source.as_bytes()).unwrap();
    let [a, b] = definition.meshes() else {
        panic!("expected two meshes");
    };
    let material = a.material();
    assert_eq!(b.material(), material);
    assert!(material.unlit);
    assert_eq!(material.color, BladeColor::FixedSrgb([1, 2, 3]));
    assert_eq!(material.emission, 2.0);
    assert_eq!(material.bloom, 0.5);
    assert!(matches!(material.texture, Some(ColorTexture::Noise { .. })));
}

#[test]
fn rejects_unlit_with_explicit_optics_in_any_order() {
    for optics in [
        "metallic(0)",
        "roughness(0.5)",
        "fresnel(0.04)",
        "normalMap(grain.toNormal(height = 1mm))",
    ] {
        for (source, conflict) in [
            (
                format!("{PREFIX}let finish = material().unlit().{optics}{BLADE}"),
                optics,
            ),
            (
                format!("{PREFIX}let finish = material().{optics}.unlit(){BLADE}"),
                "unlit()",
            ),
            (
                format!(
                    "{PREFIX}let finish = material().{optics}\nblade {{ let b = sphere(1mm).material(finish).unlit() }}"
                ),
                "unlit()",
            ),
        ] {
            let error = open(source.as_bytes()).unwrap_err();
            assert!(
                error.message.contains("`.unlit()` cannot be combined"),
                "{error}"
            );
            assert_eq!(error.byte_offset, source.rfind(conflict).unwrap());
        }
    }

    for source in [
        format!("let bad = material().unlit(1){BLADE}"),
        "blade { let b = sphere(1mm).unlit(1) }".to_owned(),
    ] {
        let error = open(source.as_bytes()).unwrap_err();
        assert_eq!(
            error.byte_offset,
            source.find("unlit(1)").unwrap() + "unlit(".len()
        );
    }
}

#[test]
fn rejects_invalid_surface_arguments_and_types_at_the_source() {
    for (declaration, target, message) in [
        (
            "let bad = texture.noise(scale = 0mm, seed = 7)",
            "0mm",
            "noise scale must be positive",
        ),
        (
            "let bad = texture.noise(scale = 1mm, seed = 4294967296)",
            "4294967296",
            "unsigned 32-bit integer",
        ),
        (
            "let bad = texture.noise(scale = 1mm, seed = 1.5)",
            "1.5)",
            "unsigned 32-bit integer",
        ),
        ("let bad = grain.range(-0.1, 1)", "-0.1", "between 0 and 1"),
        (
            "let bad = grain.range(0.9, 0.1)",
            "0.1)",
            "maximum must be at least its minimum",
        ),
        ("let bad = grain.range(0, 1.1)", "1.1", "between 0 and 1"),
        (
            "let bad = grain.toNormal(height = -1mm)",
            "-1mm",
            "normal height must be positive",
        ),
        (
            "let bad = texture.stripes(along = w, repeat = 12, colors = (#010203, #040506))",
            "w,",
            "stripe axis",
        ),
        (
            "let bad = texture.stripes(along = v, repeat = 257, colors = (#010203, #040506))",
            "257",
            "stripe repeat must be between 1 and 256",
        ),
        (
            "let bad = texture.stripes(along = v, repeat = 12, colors = (#010203, context.playerColor))",
            "context",
            "must be fixed sRGB",
        ),
        (
            "let bad = material().texture(grain.toNormal(height = 1mm))",
            "grain.toNormal",
            "requires a color pattern",
        ),
        (
            "let bad = material().normalMap(grain)",
            "grain)",
            "requires noise converted with",
        ),
        (
            "let bad = material().texture(future) let future = grain.range(0.8, 1)",
            "future)",
            "unknown texture pattern",
        ),
        (
            "let bad = material().matcap(grain)",
            "matcap(grain)",
            "use `material()` with `.metallic()`, `.roughness()`, and `.fresnel()`",
        ),
        (
            "let bad = material().texture(grain).texture(grain)",
            "texture(grain)\n",
            "duplicate material property `texture`",
        ),
    ] {
        let source = format!("{PREFIX}{declaration}{BLADE}");
        let error = open(source.as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{declaration}: {error}");
        assert_eq!(
            error.byte_offset,
            source.find(target).unwrap(),
            "{declaration}: {error}"
        );
    }
}

#[test]
fn validates_optical_properties_before_rounding_and_reports_removed_matcap() {
    for property in ["metallic", "roughness", "fresnel", "bloom"] {
        let prefix = format!("let bad = material().{property}(");
        for (value, message) in [
            ("1cm / 2", "requires a unitless expression"),
            ("0.75 + 0.250000001", "must be between 0 and 1"),
            ("-0.000000001", "must be between 0 and 1"),
            ("1 / 0", "division by zero"),
        ] {
            let source = format!("{prefix}{value}){BLADE}");
            let error = open(source.as_bytes()).unwrap_err();
            assert!(error.message.contains(message), "{source}: {error}");
            assert_eq!(
                error.byte_offset,
                prefix.len() + value.find('/').filter(|_| value == "1 / 0").unwrap_or(0)
            );
        }
        let duplicate = format!("let bad = material().{property}(0).{property}(1){BLADE}");
        let error = open(duplicate.as_bytes()).unwrap_err();
        assert!(error.message.contains("duplicate material property"));
        assert_eq!(error.byte_offset, duplicate.rfind(property).unwrap());
    }

    let source = format!("let removed = matcap().color(#FFFFFF){BLADE}");
    let error = open(source.as_bytes()).unwrap_err();
    assert!(error.message.contains("use `material()` with"));
    assert_eq!(error.byte_offset, source.find("matcap").unwrap());
}
