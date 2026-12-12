use scriptsaber_lang::{GeometryChange, geometry_steps};
use scriptsaber_model::TextureValue;

pub(super) fn etched_textures() -> [TextureValue; 4] {
    let source = include_bytes!("../../../lang/tests/fixtures/etched-saber.scriptsaber");
    geometry_steps(source)
        .unwrap()
        .into_iter()
        .filter_map(|step| match step.change {
            GeometryChange::Texture(value) => Some(value),
            _ => None,
        })
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}
