---
phase: now
owner: pr
---

# T150: `crates/ffi` の出力ポインター検証順序と `write_results` 防御の硬化

## 目的

C ABI の出力バッファ境界で、出力ポインター検証を評価・シリアライズより先に実施して不正引数時の無駄な評価や内部状態更新を防ぎ、`Output::write_results` のイテレータ長不一致に対する安全性を担保する。

## 背景と現状の事実

- [viewer.rs](../../crates/ffi/src/viewer.rs) の `scriptsaber_evaluate_frame_v1`・`scriptsaber_trail_colors_v1` は `app.evaluate` / `app.trail_colors` の実行後に `Output::new` で出力ポインターを検証している。`count` が `NULL` 等の `InvalidArgument` 時でも評価が走り、`Active` 側では内部キャッシュ更新が起きる。
- 同じく `scriptsaber_catalog_list_v1`・`scriptsaber_viewer_state_v1` も引数評価順により `Output::new` 検証の前に `catalog_json()` / `viewer_json()` がシリアライズされる。
- [buffer.rs](../../crates/ffi/src/buffer.rs) の `Output::write_results` は、`ExactSizeIterator` が宣言された `len()` より多い要素を返す場合は切り詰める一方、少ない要素しか返さない場合は未書き込みスロットを残したまま `Ok` と `required` を返す構造になっている。

## やること・受け入れ条件

- [ ] [viewer.rs](../../crates/ffi/src/viewer.rs) の `scriptsaber_evaluate_frame_v1`・`scriptsaber_trail_colors_v1`・`scriptsaber_catalog_list_v1`・`scriptsaber_viewer_state_v1`（および同種の FFI 入口）で、`Output::new` による出力ポインター検証を評価・シリアライズより先に移す
- [ ] [buffer.rs](../../crates/ffi/src/buffer.rs) の `Output::write_results` で、実際に書き込んだ件数が `required` と一致することを検証（`assert_eq!` 等）し、未書き込みスロットのまま成功を返さないようにする
- [ ] `crates/ffi` のテストで、不正出力ポインター時に評価・内部状態が変わらないこと、および `write_results` の契約を確認する
- [ ] Rust ワークスペーステスト（`cargo test --workspace --offline --locked`）を通す
