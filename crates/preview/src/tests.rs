use super::scene::line_side;

#[test]
fn end_on_lines_fall_back_to_up_then_right() {
    let up = [0.0, 1.0, 0.0];
    let forward = [0.0, 0.0, 1.0];
    assert_eq!(line_side(forward, forward), [-1.0, 0.0, 0.0]);
    assert_eq!(line_side(up, up), [1.0, 0.0, 0.0]);
}
