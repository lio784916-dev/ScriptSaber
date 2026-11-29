use scriptsaber_core::{ColorTexture, Noise, NormalMap, Stripes, Surface, TextureAxis, open};

const PREFIX: &str = "let grain = texture.noise(scale = 1.5mm, seed = 7)\n";
const BLADE: &str = "\nblade { let b = box(1mm, 1mm, 1mm) }";
const LIGHT: &str =
    ".light(angle = 0deg, tilt = 90deg, intensity = 1, color = #FFFFFF, width = 12deg)";

#[test]
fn reads_the_evaluated_etched_saber_surfaces() {
    let definition = open(include_bytes!(
        "../examples/design/etched-saber.scriptsaber"
    ))
    .unwrap();
    let [body, rib, handle, collar] = definition.meshes() else {
        panic!("expected four surviving meshes");
    };
    assert_eq!(
        [body.name(), rib.name(), handle.name(), collar.name()],
        ["body", "rib", "handle", "collar"]
    );

    let steel: &Surface = body.surface().unwrap();
    assert_eq!(rib.surface(), Some(steel));
    assert_eq!(collar.surface(), Some(steel));
    let grain = Noise {
        scale: 0.0015,
        seed: 7,
    };
    assert_eq!(
        steel.texture,
        Some(ColorTexture::Noise {
            noise: grain,
            range: [0.82, 1.0],
        })
    );
    assert_eq!(
        steel.normal_map,
        Some(NormalMap {
            noise: grain,
            height: 0.00008,
        })
    );

    let matcap = steel.matcap.as_ref().unwrap();
    assert_eq!(matcap.color, [0x25, 0x30, 0x43]);
    let [first, second] = matcap.lights() else {
        panic!("expected two MatCap lights");
    };
    for (light, direction, cos_width, intensity, color) in [
        (
            first,
            [-0.405580, 0.405580, 0.819152],
            0.978148,
            1.0,
            [255; 3],
        ),
        (
            second,
            [0.526541, -0.627507, 0.573576],
            0.906308,
            0.4,
            [0xA3, 0xCF, 0xFF],
        ),
    ] {
        for (actual, expected) in light.direction.into_iter().zip(direction) {
            assert!((actual - expected).abs() < 1e-6);
        }
        assert!((light.cos_width - cos_width).abs() < 1e-6);
        assert_eq!(light.intensity, intensity);
        assert_eq!(light.color, color);
    }

    assert_eq!(
        handle.surface(),
        Some(&Surface {
            texture: Some(ColorTexture::Stripes(Stripes {
                axis: TextureAxis::V,
                repeat: 12,
                colors: [[255; 3], [128; 3]],
            })),
            normal_map: None,
            matcap: None,
        })
    );
}

#[test]
fn plain_meshes_have_no_surface_effects() {
    let definition = open(
        br#"
        let stripes = texture.stripes(along = u, repeat = 3, colors = (#ABCDEF, #012345))
        let striped = material().texture(stripes)
        let plain = material().color(#654321).emission(2)
        blade {
            let a = box(1mm, 1mm, 1mm).material(striped)
            let b = box(1mm, 1mm, 1mm).material(striped).material(plain)
            let c = box(1mm, 1mm, 1mm)
        }
    "#,
    )
    .unwrap();
    let [striped, replaced, bare] = definition.meshes() else {
        panic!("expected three meshes");
    };
    assert!(matches!(
        striped.surface().unwrap().texture,
        Some(ColorTexture::Stripes(Stripes {
            axis: TextureAxis::U,
            ..
        }))
    ));
    assert!(replaced.surface().is_none());
    assert!(bare.surface().is_none());

    let legacy = open(include_bytes!("../examples/compact-prism-core.scriptsaber")).unwrap();
    assert!(legacy.meshes()[0].surface().is_none());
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
            "grain)",
            "unknown MatCap",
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
fn bounds_matcap_lights_and_reports_bad_angle_intensity_and_width() {
    for (field, value, message) in [
        ("angle", "361deg", "light angle must be between 0 and 360"),
        ("angle", "135rad", "expected angle unit `deg`"),
        ("tilt", "91deg", "light tilt must be between 0 and 90"),
        (
            "intensity",
            "8.1",
            "light intensity must be between 0 and 8",
        ),
        ("color", "context.playerColor", "must be fixed sRGB"),
        ("width", "0deg", "light width must be greater than 0"),
        ("width", "0.000001deg", "too narrow to represent"),
    ] {
        let (before, after) = LIGHT.split_once(&format!("{field} = ")).unwrap();
        let remainder_offset = after.find([',', ')']).unwrap();
        let light = format!("{before}{field} = {value}{}", &after[remainder_offset..]);
        let source = format!("let bad = matcap(){light}{BLADE}");
        let error = open(source.as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{light}: {error}");
        let offset = source
            .find(if value == "135rad" {
                "rad"
            } else if value == "0deg" {
                "0deg)"
            } else {
                value
            })
            .unwrap();
        assert_eq!(error.byte_offset, offset, "{light}: {error}");
    }
    let source = format!("let bad = matcap(){LIGHT}{LIGHT}{LIGHT}{BLADE}");
    let error = open(source.as_bytes()).unwrap_err();
    assert!(error.message.contains("at most 2 lights"));
    assert_eq!(error.byte_offset, source.rfind("light(").unwrap());
}
