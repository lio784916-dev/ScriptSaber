use super::*;

#[test]
fn millimeter_bounds_distinguish_adjacent_coordinates() {
    let min = 1.0_f32;
    let max = min.next_up();
    let ([[min_mm], [max_mm]], [width_mm]) = millimeters([[min], [max]]);
    assert_eq!((min_mm / 1000.0) as f32, min);
    assert_eq!((max_mm / 1000.0) as f32, max);
    assert!(min_mm < max_mm);
    assert!(width_mm > 0.0);
}
