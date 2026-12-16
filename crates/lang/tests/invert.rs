mod support;

use scriptsaber_frame::FrameProgramExt;
use scriptsaber_lang::open;
use scriptsaber_model::{FrameTarget, FrameUpdate};
use support::reject;

#[test]
fn copy_preserves_static_state_but_handlers_are_independent() {
    let source =
        br#"let bands = texture.stripes(along = v, repeat = 4, colors = (#FFFFFF, #808080))
        let paint = material().texture(bands).color(#123456).emission(2).metallic(0.4)
        blade {
            let body = box(2mm, 3mm, 4mm).move(x = 10mm).invert().material(paint)
                .onFrame { self.color(#ABCDEF) }
            let still = copy(body)
            let other = copy(still).invert().color(#FFFFFF).onFrame { self.color(#000000) }
        } grip {} trail {}"#;
    let definition = open(source).unwrap();
    let [body, still, other] = definition.meshes() else {
        panic!()
    };
    assert_eq!(body.mesh, still.mesh);
    assert_eq!(body.material(), still.material());
    assert!(still.material_has_explicit_optics);
    assert_ne!(body.material(), other.material());
    assert!(body.mesh.parts[0].inverted);
    assert!(!other.mesh.parts[0].inverted);
    let mut updates = [FrameUpdate::default(); 2];
    assert_eq!(
        definition
            .frame_program()
            .unwrap()
            .evaluate(0.0, &mut updates),
        Ok(2)
    );
    assert_eq!(
        updates.map(|u| u.target),
        [FrameTarget::Mesh(0), FrameTarget::Mesh(2)]
    );
}

#[test]
fn outline_example_and_reversed_order_agree() {
    let source = include_str!("../../../examples/invert.scriptsaber");
    let reversed = source.replace(".inflate(2mm).invert()", ".invert().inflate(2mm)");
    let scene = open(source.as_bytes()).unwrap();
    assert_ne!(source, reversed);
    assert_eq!(scene.meshes(), open(reversed.as_bytes()).unwrap().meshes());
    let rim = &scene.meshes()[1];
    assert!(rim.mesh.parts[0].inverted);
    assert!(rim.material().emission > 1.0);
}

#[test]
fn invalid_copies_and_distances_are_rejected() {
    for expr in [
        "copy(a,a)",
        "copy()",
        "copy(unknown)",
        "copy(box(1mm,1mm,1mm))",
        "copy(a).inflate(0mm)",
        "copy(a).inflate(-1mm)",
        "copy(a).inflate(1)",
        "copy(a).inflate(2deg)",
        "copy(a).inflate(1mm / 0)",
        "copy(a).invert(1)",
    ] {
        let source = format!("blade {{ let a = sphere(1mm) let b = {expr} }} grip {{}} trail {{}}");
        assert!(open(source.as_bytes()).is_err(), "{expr}");
    }
    reject(
        "blade { let a = sphere(1mm) } grip { let b = copy(a) } trail {}",
        "unknown live mesh",
    );
    reject(
        "blade { let a = sphere(1mm) delete a let b = copy(a) } grip {} trail {}",
        "unknown live mesh",
    );
    reject(
        "blade { let a = tube(5mm, 2mm, 10mm).inflate(2mm) } grip {} trail {}",
        "unrepresentable",
    );
}

#[test]
fn copy_reserves_both_live_budgets() {
    let mut source = "blade { let a = box(1mm, 2mm, 3mm)".to_owned();
    for i in 1..32 {
        source.push_str(&format!(" let b{i} = copy(a)"));
    }
    open(format!("{source} }} grip {{}} trail {{}}").as_bytes()).unwrap();
    reject(
        &format!("{source} let extra = copy(a) }} grip {{}} trail {{}}"),
        "32 live meshes",
    );
    reject(
        "blade { let a = sphere(1mm).linear(20, x = 3mm) let b = copy(a) } grip {} trail {}",
        "20000 live vertices",
    );
}
