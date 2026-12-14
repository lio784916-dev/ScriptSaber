use scriptsaber_lang::SceneSection;

use scriptsaber_ui::{
    painter::{Painter, Rect},
    theme::THEME,
};

use scriptsaber_authoring::Session;

#[derive(Clone, Copy)]
pub(super) struct Plane {
    origin: [f32; 2],
    scale: f32,
}

impl Plane {
    pub fn new(rect: Rect, section: &SceneSection) -> Self {
        let mut low = [0.0f32; 2];
        let mut high = [0.0f32; 2];
        for point in section
            .points_m
            .iter()
            .copied()
            .chain(section.handles.iter().map(|h| h.position_m))
        {
            for axis in 0..2 {
                low[axis] = low[axis].min(point[axis]);
                high[axis] = high[axis].max(point[axis]);
            }
        }
        let available = rect.inset(18.0);
        let scale = (available.width() / (high[0] - low[0]).max(0.01))
            .min(available.height() / (high[1] - low[1]).max(0.01))
            .max(1.0);
        Self {
            scale,
            origin: [
                (rect.left() + rect.right() - (low[0] + high[0]) * scale) * 0.5,
                (rect.top() + rect.bottom() + (low[1] + high[1]) * scale) * 0.5,
            ],
        }
    }

    pub(super) fn screen(self, [x, y]: [f32; 2]) -> [f32; 2] {
        [
            self.origin[0] + x * self.scale,
            self.origin[1] - y * self.scale,
        ]
    }

    pub fn handle(
        self,
        section: &SceneSection,
        point: [f32; 2],
    ) -> Option<&scriptsaber_lang::SceneHandle> {
        section
            .handles
            .iter()
            .rev()
            .filter_map(|handle| {
                let p = self.screen(handle.position_m);
                let distance = (p[0] - point[0]).powi(2) + (p[1] - point[1]).powi(2);
                (distance <= 100.0).then_some((distance, handle))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, handle)| handle)
    }

    pub fn draw(self, painter: &mut Painter<'_>, rect: Rect, section: &SceneSection, stale: bool) {
        let clip = painter.clip;
        painter.clip = rect;
        let [x, y] = self.origin;
        painter.line(
            [rect.left(), y],
            [rect.right(), y],
            1.0,
            THEME.palette.button,
        );
        painter.line(
            [x, rect.top()],
            [x, rect.bottom()],
            1.0,
            THEME.palette.button,
        );
        let [horizontal, vertical] = section.plane.axes();
        let size = THEME.text.small;
        let padding = THEME.space.xs;
        for (label, position) in [
            (horizontal, [rect.right() - size - padding, y - padding]),
            (vertical, [x + padding, rect.top() + size + padding]),
        ] {
            painter.text(
                label.encode_utf8(&mut [0; 4]),
                position,
                size,
                THEME.palette.muted,
                rect,
            );
        }
        self.draw_outline(painter, &section.points_m, section.closed);
        for handle in &section.handles {
            let [x, y] = self.screen(handle.position_m);
            let color = match (stale, handle.coordinates.each_ref().map(Option::is_some)) {
                (false, [true, true]) => THEME.palette.text,
                (false, [true, false] | [false, true]) => THEME.palette.section_partial,
                _ => THEME.palette.section_locked,
            };
            painter.fill(Rect::new(x - 4.0, y - 4.0, x + 4.0, y + 4.0), color);
        }
        painter.clip = clip;
    }

    fn draw_outline(self, painter: &mut Painter<'_>, points: &[[f32; 2]], closed: bool) {
        for pair in points.windows(2) {
            painter.line(
                self.screen(pair[0]),
                self.screen(pair[1]),
                2.0,
                THEME.palette.accent,
            );
        }
        if closed && let (Some(&a), Some(&b)) = (points.last(), points.first()) {
            painter.line(self.screen(a), self.screen(b), 2.0, THEME.palette.accent);
        }
    }
}

pub(super) struct Drag {
    pub id: u64,
    pub plane: Plane,
    pub press: [f32; 2],
    pub coordinates: [Option<f32>; 2],
    pub sequence: u64,
}

impl Drag {
    pub fn preview(
        &mut self,
        session: &mut Session,
        point: [f32; 2],
    ) -> scriptsaber_authoring::Result<()> {
        if self.sequence == 0 && self.press == point {
            return Ok(());
        }
        let delta = [
            (point[0] - self.press[0]) / self.plane.scale,
            (self.press[1] - point[1]) / self.plane.scale,
        ];
        let position = std::array::from_fn(|axis| {
            self.coordinates[axis]
                .filter(|_| delta[axis] != 0.0)
                .map(|base| {
                    let mm = (f64::from(base) + f64::from(delta[axis])) * 1000.0;
                    (mm * 1000.0).round() / 1000.0
                })
        });
        session.preview_drag(self.id, self.sequence + 1, position)?;
        self.sequence += 1;
        Ok(())
    }
}
