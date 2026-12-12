//! 定数評価とフレーム実行が共有する式の値と演算。

use scriptsaber_model::{Binary, FrameEvent};

/// フレーム式の評価値。色は上位 8 ビットが 0 の `0x00RRGGBB`。
#[derive(Clone, Copy)]
pub enum FrameValue {
    Number(f64),
    Color(u32),
    Event(FrameEvent),
    Bool(bool),
}

impl FrameValue {
    /// 数値を取り出す。
    pub fn number(self) -> Option<f64> {
        match self {
            Self::Number(value) => Some(value),
            _ => None,
        }
    }

    pub(crate) fn color(self) -> Option<u32> {
        match self {
            Self::Color(value) => Some(value),
            _ => None,
        }
    }

    pub(crate) fn boolean(self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(value),
            _ => None,
        }
    }

    pub(crate) fn event(self) -> Option<FrameEvent> {
        match self {
            Self::Event(value) => Some(value),
            _ => None,
        }
    }
}

/// 検証済みの正の有限定数を除数とし、表現できない結果は `None` を返す。
pub fn binary_arithmetic(operator: Binary, left: f64, divisor: f64) -> Option<f64> {
    match operator {
        Binary::Divide if left == f64::INFINITY => Some(left),
        Binary::Divide => {
            let result = left / divisor;
            (result.is_finite() && (left == 0.0 || result != 0.0)).then_some(result)
        }
        Binary::Remainder => left.is_finite().then(|| left % divisor),
        _ => None,
    }
}

/// 同型の数値・真偽値・イベントを比較する。型に対応しない演算は `None` を返す。
pub fn binary_compare(operator: Binary, left: FrameValue, right: FrameValue) -> Option<FrameValue> {
    let result = match (left, right) {
        (FrameValue::Number(left), FrameValue::Number(right)) => match operator {
            Binary::Less => left < right,
            Binary::LessEqual => left <= right,
            Binary::Greater => left > right,
            Binary::GreaterEqual => left >= right,
            Binary::Equal => left == right,
            Binary::NotEqual => left != right,
            _ => return None,
        },
        (FrameValue::Bool(left), FrameValue::Bool(right))
            if matches!(operator, Binary::Equal | Binary::NotEqual) =>
        {
            (left == right) == (operator == Binary::Equal)
        }
        (FrameValue::Event(left), FrameValue::Event(right))
            if matches!(operator, Binary::Equal | Binary::NotEqual) =>
        {
            (left == right) == (operator == Binary::Equal)
        }
        _ => return None,
    };
    Some(FrameValue::Bool(result))
}

/// 検証済みの上下限に数値を収める。
pub fn clamp(value: f64, min: f64, max: f64) -> f64 {
    value.clamp(min, max)
}

/// 真偽値を反転する。
pub fn boolean_not(value: bool) -> bool {
    !value
}
