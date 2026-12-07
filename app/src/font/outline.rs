use super::opentype::{Index, compact_number};

type Point = [f32; 2];
pub(super) type Outline = Vec<[Point; 2]>;

pub(super) struct Type2<'a> {
    local: Index<'a>,
    global: Index<'a>,
    scale: f32,
    operands: [f32; 48],
    len: usize,
    stems: usize,
    has_width: bool,
    point: Point,
    contour_start: Option<Point>,
    edges: Outline,
}

impl<'a> Type2<'a> {
    pub(super) fn new(local: Index<'a>, global: Index<'a>, scale: f32) -> Self {
        Self {
            local,
            global,
            scale,
            operands: [0.0; 48],
            len: 0,
            stems: 0,
            has_width: false,
            point: [0.0; 2],
            contour_start: None,
            edges: Vec::new(),
        }
    }

    pub(super) fn draw(mut self, bytes: &[u8]) -> Option<Outline> {
        self.run(bytes, 0)?.then_some(())?;
        Some(self.edges)
    }

    fn run(&mut self, mut data: &[u8], depth: u8) -> Option<bool> {
        if depth > 10 {
            return None;
        }

        while let Some((&op, rest)) = data.split_first() {
            data = rest;
            match op {
                28 => {
                    let value = i16::from_be_bytes(data.first_chunk::<2>().copied()?) as f32;
                    self.push(value)?;
                    data = data.get(2..)?;
                }
                32..=246 => self.push(f32::from(op) - 139.0)?,
                247..=254 => {
                    let (&digit, rest) = data.split_first()?;
                    self.push(compact_number(op, digit) as f32)?;
                    data = rest;
                }
                255 => {
                    let value =
                        i32::from_be_bytes(data.first_chunk::<4>().copied()?) as f32 / 65536.0;
                    self.push(value)?;
                    data = data.get(4..)?;
                }
                10 | 29 => {
                    let index = self.subroutine(if op == 10 { self.local } else { self.global })?;
                    if self.run(index, depth + 1)? {
                        return Some(true);
                    }
                }
                11 if depth > 0 => return Some(false),
                14 if self.len == 0 || (self.len == 1 && !self.has_width) => {
                    self.close();
                    self.len = 0;
                    return Some(true);
                }
                1 | 3 | 18..=20 | 23 => {
                    let adds_width = !self.has_width && self.len % 2 == 1;
                    let count = self.len - usize::from(adds_width);
                    if !count.is_multiple_of(2) {
                        return None;
                    }
                    self.stems += count / 2;
                    self.has_width = true;
                    self.len = 0;
                    if matches!(op, 19 | 20) {
                        data = data.get(self.stems.div_ceil(8)..)?;
                    }
                }
                4 | 21 | 22 => self.move_to(op)?,
                5..=8 | 24..=27 | 30 | 31 => {
                    let operands = self.operands;
                    let args = &operands[..std::mem::take(&mut self.len)];
                    self.draw_path(op, args)?;
                }
                12 => {
                    let (&kind, rest) = data.split_first()?;
                    data = rest;
                    let operands = self.operands;
                    let args = &operands[..std::mem::take(&mut self.len)];
                    self.flex(kind, args)?;
                }
                _ => return None,
            }
        }
        None
    }

    fn push(&mut self, value: f32) -> Option<()> {
        *self.operands.get_mut(self.len)? = value;
        self.len += 1;
        Some(())
    }

    fn subroutine(&mut self, index: Index<'a>) -> Option<&'a [u8]> {
        self.len = self.len.checked_sub(1)?;
        let bias = match index.len() {
            0..1240 => 107,
            1240..33900 => 1131,
            _ => 32768,
        };
        index.get(usize::try_from(self.operands[self.len] as i32 + bias).ok()?)
    }

    fn move_to(&mut self, op: u8) -> Option<()> {
        let coordinate_count = if op == 21 { 2 } else { 1 };
        let len = std::mem::take(&mut self.len);
        let first = usize::from(!self.has_width && len == coordinate_count + 1);
        self.has_width = true;
        let args = &self.operands[first..len];
        let delta = match (op, args) {
            (4, &[y]) => [0.0, y],
            (21, &[x, y]) => [x, y],
            (22, &[x]) => [x, 0.0],
            _ => return None,
        };
        self.close();
        self.point = self.offset(self.point, delta);
        self.contour_start = Some(self.point);
        Some(())
    }

    fn draw_path(&mut self, op: u8, args: &[f32]) -> Option<()> {
        self.contour_start?;
        match op {
            5 => {
                let (deltas, rest) = args.as_chunks::<2>();
                if deltas.is_empty() || !rest.is_empty() {
                    return None;
                }
                for &delta in deltas {
                    self.line(delta);
                }
            }
            6 | 7 if !args.is_empty() => {
                let mut horizontal = op == 6;
                for &delta in args {
                    self.line(if horizontal {
                        [delta, 0.0]
                    } else {
                        [0.0, delta]
                    });
                    horizontal = !horizontal;
                }
            }
            8 => self.curves(args)?,
            24 => {
                let (curves, line) = args.split_last_chunk::<2>()?;
                self.curves(curves)?;
                self.line(*line);
            }
            25 => {
                let (lines, curve) = args.split_last_chunk::<6>()?;
                self.draw_path(5, lines)?;
                self.curve_by(*curve);
            }
            26 | 27 => self.axis_curves(op == 27, args)?,
            30 | 31 => self.alternating_curves(op == 31, args)?,
            _ => return None,
        }
        Some(())
    }

    fn curves(&mut self, args: &[f32]) -> Option<()> {
        let (curves, rest) = args.as_chunks::<6>();
        if curves.is_empty() || !rest.is_empty() {
            return None;
        }
        for &curve in curves {
            self.curve_by(curve);
        }
        Some(())
    }

    fn axis_curves(&mut self, horizontal: bool, mut args: &[f32]) -> Option<()> {
        let mut leading = 0.0;
        if args.len() % 4 == 1 {
            let (&value, remaining) = args.split_first()?;
            leading = value;
            args = remaining;
        }
        let (curves, rest) = args.as_chunks::<4>();
        if curves.is_empty() || !rest.is_empty() {
            return None;
        }
        for &[a, b, c, d] in curves {
            let curve = if horizontal {
                [a, leading, b, c, d, 0.0]
            } else {
                [leading, a, b, c, 0.0, d]
            };
            self.curve_by(curve);
            leading = 0.0;
        }
        Some(())
    }

    fn alternating_curves(&mut self, mut horizontal: bool, mut args: &[f32]) -> Option<()> {
        if args.len() < 4 || args.len() % 4 > 1 {
            return None;
        }
        while let Some((&[a, b, c, d], rest)) = args.split_first_chunk::<4>() {
            let extra = if let &[value] = rest { value } else { 0.0 };
            self.curve_by(if horizontal {
                [a, 0.0, b, c, extra, d]
            } else {
                [0.0, a, b, c, d, extra]
            });
            horizontal = !horizontal;
            args = rest;
        }
        Some(())
    }

    fn flex(&mut self, kind: u8, args: &[f32]) -> Option<()> {
        self.contour_start?;
        let [first, second] = match (kind, args) {
            (34, &[a, b, c, d, e, f, g]) => [[a, 0.0, b, c, d, 0.0], [e, 0.0, f, -c, g, 0.0]],
            (35, &[a, b, c, d, e, f, g, h, i, j, k, l, _]) => {
                [[a, b, c, d, e, f], [g, h, i, j, k, l]]
            }
            (36, &[a, b, c, d, e, f, g, h, i]) => {
                [[a, b, c, d, e, 0.0], [f, 0.0, g, h, i, -(b + d + h)]]
            }
            (37, &[a, b, c, d, e, f, g, h, i, j, k]) => {
                let x = a + c + e + g + i;
                let y = b + d + f + h + j;
                let [last_x, last_y] = if x.abs() > y.abs() { [k, -y] } else { [-x, k] };
                [[a, b, c, d, e, f], [g, h, i, j, last_x, last_y]]
            }
            _ => return None,
        };
        self.curve_by(first);
        self.curve_by(second);
        Some(())
    }

    fn offset(&self, [x, y]: Point, [dx, dy]: Point) -> Point {
        [x + dx * self.scale, y - dy * self.scale]
    }

    fn line(&mut self, delta: Point) {
        let next = self.offset(self.point, delta);
        if next != self.point {
            self.edges.push([self.point, next]);
        }
        self.point = next;
    }

    fn curve_by(&mut self, [ax, ay, bx, by, cx, cy]: [f32; 6]) {
        let a = self.offset(self.point, [ax, ay]);
        let b = self.offset(a, [bx, by]);
        let c = self.offset(b, [cx, cy]);
        flatten(&mut self.edges, [self.point, a, b, c], 0);
        self.point = c;
    }

    fn close(&mut self) {
        if let Some(start) = self
            .contour_start
            .take()
            .filter(|&start| start != self.point)
        {
            self.edges.push([self.point, start]);
        }
    }
}

fn mix(a: Point, b: Point, t: f32) -> Point {
    std::array::from_fn(|i| (b[i] - a[i]).mul_add(t, a[i]))
}

fn distance_squared(a: Point, b: Point) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)
}

// Subdivide the cubic until its deviation from a straight segment is below a fraction of a texel.
fn flatten(edges: &mut Outline, [start, a, b, end]: [Point; 4], depth: u8) {
    const TOLERANCE_SQUARED: f32 = 0.15 * 0.15;
    if depth >= 10
        || (distance_squared(a, mix(start, end, 1.0 / 3.0)) <= TOLERANCE_SQUARED
            && distance_squared(b, mix(start, end, 2.0 / 3.0)) <= TOLERANCE_SQUARED)
    {
        if start != end {
            edges.push([start, end]);
        }
        return;
    }
    let sa = mix(start, a, 0.5);
    let ab = mix(a, b, 0.5);
    let be = mix(b, end, 0.5);
    let left = mix(sa, ab, 0.5);
    let right = mix(ab, be, 0.5);
    let middle = mix(left, right, 0.5);
    flatten(edges, [start, sa, left, middle], depth + 1);
    flatten(edges, [middle, right, be, end], depth + 1);
}
