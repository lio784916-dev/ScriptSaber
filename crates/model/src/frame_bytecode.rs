//! コンパイラと評価器が共有する内部バイトコードの識別子。

pub const PROGRAM_HEADER: [u8; 4] = *b"SSF\x05";
pub const MAX_RGB: u32 = 0x00FF_FFFF;
pub const PLAYER_COLOR: u32 = 0x0100_0000;

pub const SPEED: u8 = 0;
pub const DIVIDE: u8 = 1;
pub const CLAMP: u8 = 2;
pub const COLOR: u8 = 3;
pub const GRADIENT: u8 = 4;
pub const EVENT_ELAPSED: u8 = 5;
pub const EVENT_COUNT: u8 = 6;
pub const COMBO: u8 = 7;
pub const LATEST: u8 = 8;
pub const MIX: u8 = 9;
pub const MATCH: u8 = 10;
pub const HANDLER: u8 = 11;
pub const REMAINDER: u8 = 12;
pub const COMPARE: u8 = 13;
pub const NOT: u8 = 14;
pub const SELECT: u8 = 15;
pub const PART_ELAPSED: u8 = 16;
pub const PART_COUNT: u8 = 17;
pub const NUMBER: u8 = 0;
pub const REGISTER: u8 = 1;
pub const RGB: u8 = 2;
pub const EVENT: u8 = 3;
pub const BOOL: u8 = 4;
pub const WILDCARD: u8 = u8::MAX;

pub const MESH: u8 = 0;
pub const TRAIL: u8 = 1;
