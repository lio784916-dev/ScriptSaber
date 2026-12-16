//! ScriptSaber の純粋な 3D 形状生成。
//!
//! プリミティブ、輪郭の押し出し、回転体と、セイバーの姿勢履歴からの
//! トレイル断面生成を提供する。ワークスペース外のクレートに依存しない。
//!
//! - `Geometry`、断面型と構築関数、メッシュの拡張トレイトは静的評価で使う。
//! - `build_mesh` などは確定した定義から描画用メッシュを作る。
//! - `particles` は手ごとの固定長履歴を更新し、カメラに正対する粒子を呼び出し側の配列に展開する。
//! - `trail` はトレイルの断面生成と年齢に応じた色のサンプリングを提供する。
//!
//! # 不変条件
//!
//! - 形状の寸法と分割数には呼び出し側で検証した値を渡す。位置はメートル、
//!   角度は度。変換を連ねる間は頂点と法線を `f64` で保持する。
//! - 出力メッシュの位置・法線・UV は頂点ごとに対応する。反転時には
//!   三角形の巻き順も入れ替え、表面の向きを保つ。
//! - トレイル断面は古い順に返す。状態とバッファは呼び出し側が保持し、
//!   生成がエラーを返した場合は内容を変更しない。

mod extrusion;
mod lathe;
mod mesh;
pub mod particles;
pub mod trail;

pub use extrusion::{Extrusion, ExtrusionError, Section, SectionPoint, append_cubic};
pub use lathe::Lathe;
pub use mesh::{
    EvaluatedMeshGeometry, Geometry, MeshDefinitionGeometry, build, build_handle, build_mesh,
    build_sphere, cylinder_ring, mirror_x, sin_cos_degrees,
};
