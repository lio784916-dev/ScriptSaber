//! `.onFrame` のコンパイラと評価器が共有する内部バイトコード契約。
//!
//! [`PROGRAM_HEADER`] に続く 7 バイトはメッシュ数、トレイル数、トップレベル命令数、
//! 更新命令数、述語数、エミッター数、バーストの有無の順。
//! 命令列の後に、各述語をパーツのコードと分岐ブロックで
//! 格納する。分岐ブロックは 1 バイトの命令数、命令列、戻り値のオペランドからなる。
//!
//! 命令・オペランドのタグ、件数、インデックスはそれぞれ 1 バイト。`f64` と
//! `u32` はリトルエンディアン。パーツとイベントのコードはそれぞれ
//! [`crate::FramePart`] と [`crate::FrameEvent`] の判別値を使う。更新対象の
//! インデックスは定義内の対応する配列を、パーツイベントのインデックスは
//! 末尾の述語列を指す。
//!
//! 値を返す命令は評価順にレジスターへ格納する。[`HANDLER`] はレジスターの
//! 番号を 0 に戻す。分岐は外側のレジスターを参照でき、分岐内の一時レジスターは
//! 分岐が終わると破棄される。更新命令はレジスターを消費せず、命令順で出力する。

/// マジック 3 バイトとバージョン 1 バイト。
pub const PROGRAM_HEADER: [u8; 4] = *b"SSF\x06";
/// 固定 sRGB 色 `0x00RRGGBB` の最大値。
pub const MAX_RGB: u32 = 0x00FF_FFFF;
/// グラデーション停止色に使うプレイヤー色のコード。
pub const PLAYER_COLOR: u32 = 0x0100_0000;

/// 手の速度を m/s で読む。後続データなし。
pub const SPEED: u8 = 0;
/// レジスター番号と正の有限 `f64` 除数。
pub const DIVIDE: u8 = 1;
/// レジスター番号と有限 `f64` の下限、上限。
pub const CLAMP: u8 = 2;
/// 対象タグ、対象番号、固定 sRGB 色のオペランド。
pub const COLOR: u8 = 3;
/// トレイルの対象タグ、対象番号、停止数。各停止は位置オペランドと色コード `u32`。
pub const GRADIENT: u8 = 4;
/// イベントコード。経過秒を読み、未発生は正の無限大。
pub const EVENT_ELAPSED: u8 = 5;
/// イベントコード。発生回数を読む。
pub const EVENT_COUNT: u8 = 6;
/// 曲共通のコンボ数を読む。後続データなし。
pub const COMBO: u8 = 7;
/// 最新イベントを読む。後続データなし。
pub const LATEST: u8 = 8;
/// 2 色と補間係数のオペランド。
pub const MIX: u8 = 9;
/// イベントのオペランド、アーム数、各アームのパターンコードと分岐ブロック。
pub const MATCH: u8 = 10;
/// パーツのコード。後続の命令をそのパーツに所属させる。
pub const HANDLER: u8 = 11;
/// レジスター番号と正の有限 `f64` 除数。
pub const REMAINDER: u8 = 12;
/// [`crate::Binary`] の比較演算子コードと左右のオペランド。
pub const COMPARE: u8 = 13;
/// 真偽値のオペランド。
pub const NOT: u8 = 14;
/// 真偽値のオペランド、真の分岐ブロック、偽の分岐ブロック。
pub const SELECT: u8 = 15;
/// 同じパーツの述語番号。その最後の発火からの経過秒を読む。
pub const PART_ELAPSED: u8 = 16;
/// 同じパーツの述語番号。その発火回数を読む。
pub const PART_COUNT: u8 = 17;

/// 数値オペランド。有限 `f64` が続く。
pub const NUMBER: u8 = 0;
/// レジスター参照オペランド。レジスター番号が続く。
pub const REGISTER: u8 = 1;
/// 固定 sRGB 色オペランド。`u32` 色コードが続く。
pub const RGB: u8 = 2;
/// イベント値オペランド。イベントコードが続く。
pub const EVENT: u8 = 3;
/// 真偽値オペランド。偽なら 0、真なら 1 が続く。
pub const BOOL: u8 = 4;
/// [`MATCH`] の最終アームで使えるワイルドカードのパターンコード。
pub const WILDCARD: u8 = u8::MAX;

/// メッシュを更新する対象タグ。
pub const MESH: u8 = 0;
/// トレイルを更新する対象タグ。
pub const TRAIL: u8 = 1;
pub const PARTICLE: u8 = 2;
pub const RATE: u8 = 18;
