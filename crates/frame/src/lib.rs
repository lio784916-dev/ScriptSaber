//! コンパイル済みの `.onFrame` を実行し、メッシュとトレイルの色更新を返す。
//!
//! [`FrameProgramExt`] は共有モデルのプログラムを直接評価するか、曲の履歴を
//! 初期化する。 [`FrameHistory`] はパーツごとの述語と左右の発火状態を管理し、
//! [`SongEventHistory`] は左右別のカットと曲共通のイベントを記録する。
//! コンパイラは [`ops`] で定数を評価し、[`validate_bytecode`] で生成した
//! バイトコードを実行時と同じデコーダーで検証する。
//!
//! # 不変条件
//!
//! - 評価には検証済みプログラムを渡す。更新順と対象インデックスは定義に従う。
//!   結果は呼び出し側のバッファに書き込み、評価が失敗したときは出力を保つ。
//! - 通知は曲内時刻順に適用する。同時刻の通知は到着順に処理し、述語の
//!   偽から真への遷移を記録する。通知に失敗したときは履歴を保つ。
//! - 通知、評価、出力取得ではヒープを確保しない。依存は共有モデルと Rust 標準
//!   ライブラリのみで、OS やゲームの API には依存しない。

mod evaluate;
mod history;
pub mod ops;

pub use evaluate::{FrameProgramExt, validate_bytecode};
pub use history::{FrameHistory, SongEventHistory};
