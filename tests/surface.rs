use scriptsaber_core::open;

const PREFIX: &str = "let grain = texture.noise(scale = 1.5mm, seed = 7)\n";
const BLADE: &str = "\nblade { let b = box(1mm, 1mm, 1mm) }";
const LIGHT: &str =
    ".light(angle = 0deg, tilt = 90deg, intensity = 1, color = #FFFFFF, width = 12deg)";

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
