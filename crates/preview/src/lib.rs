//! Viewer と Studio で共有するプレビューの配置・描画データを扱う。
//!
//! 配置型はセイバー形状と評価済みの入力からシーンを組み立て、カメラ・
//! 境界・投影型は同じ描画矩形を基準にフィットと投影を行う。
//! メッシュとトレイルの出力は ABI の描画型で受け渡す。
//!
//! ポインター位置は呼び出し元がピクセル座標に変換する。
//! ポーズと境界の長さはメートルで扱い、頂点と色の変換順序を保つ。
//! ホスト入力の解釈と評価エラーの処理は呼び出し元が担う。
//! ホスト別のプレビュー配置と画面レイアウトは ABI のホスト種別とペインを共有する。

mod preview;
mod render_data;
mod scene;
#[cfg(test)]
mod tests;

use scriptsaber_authoring::SaberView;
use scriptsaber_model::FrameHand;

pub use preview::{
    Display, Focus, HandSelection, PlacedPreview, Placement, PreviewSurface, focus_points,
};
pub use render_data::{SaberContent, evaluated, material_info, rgb, trail_info};
pub use scene::{
    AxialDrag, Bounds, OrbitFit, PointerPhase, PreviewCamera, PreviewMesh, PreviewTrail,
    ProjectedGrid, build, project_grid, projection,
};
pub use scriptsaber_abi::{HostKind, Pane};
pub use scriptsaber_geometry::particles::{Particles, Sample as ParticleSample};

const fn viewer_rgb(color: u32) -> [u8; 3] {
    let [r, g, b, _] = color.to_le_bytes();
    [r, g, b]
}

pub const VIEWER_PLAYER_COLORS: [[u8; 3]; 2] = [
    viewer_rgb(scriptsaber_abi::VIEWER_LEFT_RGBA),
    viewer_rgb(scriptsaber_abi::VIEWER_RIGHT_RGBA),
];

pub fn viewer_pose(hand: FrameHand) -> SaberView {
    SaberView {
        visible: true,
        speed_mps: 0.0,
        position_m: [0.0, if hand == FrameHand::Left { 0.12 } else { -0.12 }, 0.0],
        rotation_deg: [0.0; 3],
    }
}

pub fn uses_world_preview(host: HostKind) -> bool {
    matches!(host, HostKind::Vr | HostKind::VrSolo)
}
