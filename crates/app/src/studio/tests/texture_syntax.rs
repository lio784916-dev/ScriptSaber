use super::super::*;

#[test]
fn normal_texture_highlight_uses_the_full_rgb_range() {
    let deltas = [[-0.03125, 0.0, 0.125], [-0.125, 0.0625, 0.0]];
    let (gain, colors) = texture::highlight_normals(&deltas);
    assert_eq!(gain, 8.0);
    assert!(colors.eq([[96, 128, 255], [0, 191, 128]]));

    let deltas = [[0.0; 3]; 2];
    let (gain, colors) = texture::highlight_normals(&deltas);
    assert_eq!(gain, 0.0);
    assert!(colors.eq([[128; 3]; 2]));
}
