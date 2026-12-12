use super::super::texture::{Image, pixel};
use super::support::etched_textures;

#[test]
fn etched_texture_pixels_match_shader_reference_values() {
    let [raw, ranged, normal, stripes] = etched_textures();
    // At v=0.125 the footprint straddles the boundary at phase 1.5.
    // The two sRGB literals contribute equal linear-light weights.
    assert_eq!(
        pixel(Image::Slice(stripes), [0.25, 0.125], 1.0 / 96.0),
        Some([205; 3])
    );
    assert_eq!(
        pixel(Image::Slice(stripes), [0.25, 0.1], 1.0 / 96.0),
        Some([255; 3])
    );

    // At (-6.25, 0, 3.75) in lattice coordinates, the reference
    // interpolation gives 0.3134094 and gradient (-0.5601364, 0, 0.1352857).
    let uv = [0.34375, 0.59375];
    assert_eq!(pixel(Image::Slice(raw), uv, 1.0 / 96.0), Some([152; 3]));
    assert_eq!(pixel(Image::Slice(ranged), uv, 1.0 / 96.0), Some([241; 3]));
    assert_eq!(
        pixel(Image::Slice(normal), uv, 1.0 / 96.0),
        Some([131, 0, 127])
    );
}
