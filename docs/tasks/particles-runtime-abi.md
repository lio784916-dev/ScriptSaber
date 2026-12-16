---
phase: now
order: 2
---

# T162: パーティクルの決定論シミュレーション・ビルボード展開・C ABI・プレビュー統合

## 目的

[描画の再現契約](../spec/rendering-contract.md#6-パーティクル描画と合成契約) と [C ABI 契約](../spec/abi.md) に従い、演奏中ゼロ確保・閉形式決定論シミュレーション・カメラ正対／速度ストレッチビルボード展開・C ABI 生成宣言・Studio プレビュー統合を実装する（前提：T161 完了）。

## 受け入れ条件

- [ ] `crates/geometry` に固定長 256 粒リングバッファ、決定論アキュムレータ＋32 bit ハッシュ PRNG、閉形式軌道評価（重力・指数減衰・`world`/`local` 空間・速度引き継ぎ）、および `additive`/`alpha` 別ビルボード頂点・インデックス展開（`alpha` 距離降順ソート、演奏中ヒープ確保ゼロ）を実装し、単体テスト（決定論性・フレームレート非依存・上限上書き・リセット・負例）を通す
- [ ] `crates/abi` にパーティクル描画用 ABI 型・関数を定義し、`SCRIPTSABER_ABI_BLESS=1` で C・C#・JS 宣言を再生成・検査する
- [ ] `crates/preview`・`crates/app`・`crates/ffi` に `(content_kind, hand)` 分離のパーティクル状態管理、`reset_song`／時刻逆行／作品切替時の初期化、スイング再生・イベント試射との連動を組み込み、`mod/InteropSmoke` で C# 相互運用テストを通す
- [ ] `crates/studio/src/ai/dsl-reference.txt` に `particles` 構文リファレンスを同期する
- [ ] `cargo fmt`・`cargo clippy`・`cargo test --workspace --offline --locked`・`./tools/ReadBudget.ps1 -Strict`・`interop` をすべて通す
