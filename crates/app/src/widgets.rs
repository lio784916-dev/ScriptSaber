use crate::App;
use scriptsaber_model::{
    Dimension, ParameterDefinition, SaberAdjustments,
    catalog::{ADJUSTMENT_FIELDS, AdjustmentKey, AdjustmentScale},
};
use scriptsaber_views::Page;

#[derive(Clone, Copy)]
pub(crate) enum Adjustment {
    Scale(AdjustmentScale),
    Color(usize),
    Parameter(usize),
}

const WIDE_SLIDER_KNEE_PERCENT: f64 = 200.0;
const WIDE_SLIDER_KNEE_AMOUNT: f64 = 0.7;

impl Adjustment {
    pub(crate) fn slider_amount(self, value: f64, [min, max]: [f64; 2]) -> f64 {
        if self.wide_scale() {
            let knee = WIDE_SLIDER_KNEE_PERCENT;
            let amount = WIDE_SLIDER_KNEE_AMOUNT;
            if value <= knee {
                value / knee * amount
            } else {
                amount + (value - knee) / (max - knee) * (1.0 - amount)
            }
        } else if max > min {
            (value - min) / (max - min)
        } else {
            0.0
        }
    }

    pub(crate) fn wide_slider_value(self, amount: f64, [min, max]: [f64; 2]) -> Option<f64> {
        self.wide_scale().then(|| {
            let knee = WIDE_SLIDER_KNEE_PERCENT;
            let split = WIDE_SLIDER_KNEE_AMOUNT;
            let value = if amount <= split {
                amount / split * knee
            } else {
                knee + (amount - split) / (1.0 - split) * (max - knee)
            };
            value.round().clamp(min, max)
        })
    }

    fn wide_scale(self) -> bool {
        matches!(
            self,
            Self::Scale(AdjustmentScale::Thickness | AdjustmentScale::TrailLength)
        )
    }

    fn default_percent(self) -> Option<f64> {
        match self {
            Self::Scale(scale) => Some(percent(scale.value(SaberAdjustments::default()))),
            Self::Color(_) | Self::Parameter(_) => None,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Widget {
    Caption,
    Slider {
        adjustment: Adjustment,
        value: f64,
        default: Option<f64>,
        range: [f64; 2],
        step: f64,
        dimension: Option<Dimension>,
    },
    TrailVisible,
    TrailColor,
    Event(usize),
}

pub(crate) struct Row {
    pub label: String,
    pub widget: Widget,
}

impl Row {
    fn new(label: &str, widget: Widget) -> Self {
        Self {
            label: label.to_owned(),
            widget,
        }
    }
    fn slider(label: &str, adjustment: Adjustment, value: f64, min: f64, max: f64) -> Self {
        Self::new(
            label,
            Widget::Slider {
                adjustment,
                value,
                default: adjustment.default_percent(),
                range: [min, max],
                step: 1.0,
                dimension: None,
            },
        )
    }
    fn parameter(index: usize, parameter: &ParameterDefinition, value: f64) -> Self {
        Self::new(
            &parameter.label,
            Widget::Slider {
                adjustment: Adjustment::Parameter(index),
                value,
                default: Some(parameter.default),
                range: [parameter.min, parameter.max],
                step: parameter.step,
                dimension: Some(parameter.dimension),
            },
        )
    }
}

impl App {
    pub(crate) fn widgets(&self) -> Vec<Row> {
        let lang = self.settings.language;
        let tr = |en, ja| lang.text(en, ja);
        match self.page {
            Page::Sabers | Page::Source | Page::Ai => return Vec::new(),
            Page::Events => {
                let kinds = self.assembly.event_kinds();
                use scriptsaber_model::FrameEvent;
                return FrameEvent::KINDS
                    .into_iter()
                    .enumerate()
                    .filter(|(_, kind)| kinds & kind.kind_mask() != 0)
                    .map(|(index, kind)| {
                        let label = match kind {
                            FrameEvent::NoteCut => tr("Note cut", "成功カット"),
                            FrameEvent::WrongDirection => tr("Wrong direction", "方向違い"),
                            FrameEvent::WrongHand => tr("Wrong hand", "手違い"),
                            FrameEvent::BombCut => tr("Bomb cut", "ボム切断"),
                            FrameEvent::FullCombo => tr("Full combo", "フルコンボ成立"),
                            FrameEvent::None => unreachable!("only recorded events have controls"),
                        };
                        Row::new(label, Widget::Event(index))
                    })
                    .collect();
            }
            Page::Adjustments => {}
        }
        let Some(work) = &self.assembly.work else {
            return Vec::new();
        };
        let values = work.definition.adjustments();
        let mut rows = vec![Row::new(
            tr("Common adjustments", "共通調整"),
            Widget::Caption,
        )];
        for &(_, key) in ADJUSTMENT_FIELDS {
            if let AdjustmentKey::Scale(scale) = key {
                let label = match scale {
                    AdjustmentScale::Thickness => tr("Thickness", "太さ"),
                    AdjustmentScale::Length => tr("Length", "長さ"),
                    AdjustmentScale::TrailLength => tr("Trail length", "残像時間"),
                    AdjustmentScale::TrailOpacity => tr("Trail opacity", "軌跡の不透明度"),
                    AdjustmentScale::TrailEmission => tr("Trail emission", "軌跡の発光"),
                };
                let [min, max] = scale.range();
                rows.push(Row::slider(
                    label,
                    Adjustment::Scale(scale),
                    percent(scale.value(values)),
                    min * 100.0,
                    max * 100.0,
                ));
            }
        }
        rows.extend([
            Row::new(tr("Show trail", "軌跡を表示"), Widget::TrailVisible),
            Row::new(tr("Trail color", "軌跡の色"), Widget::TrailColor),
        ]);
        if let Some(color) = values.trail_color {
            rows.extend(
                [tr("Red", "赤"), tr("Green", "緑"), tr("Blue", "青")]
                    .into_iter()
                    .enumerate()
                    .map(|(channel, label)| {
                        Row::slider(
                            label,
                            Adjustment::Color(channel),
                            f64::from(color[channel]),
                            0.0,
                            255.0,
                        )
                    }),
            );
        }
        let definition = &work.definition;
        if !definition.parameters().is_empty() {
            rows.push(Row::new(
                tr("Author parameters", "作者パラメーター"),
                Widget::Caption,
            ));
            rows.extend(
                definition
                    .parameters()
                    .iter()
                    .zip(definition.parameter_values())
                    .enumerate()
                    .map(|(index, (parameter, &value))| Row::parameter(index, parameter, value)),
            );
        }
        rows
    }
}

fn percent(scale: f32) -> f64 {
    f64::from(scale) * 100.0
}
