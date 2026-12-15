---
phase: now
---

# T147: `when` 条件での `.elapsed` 参照禁止と立ち上がり発火契約の統一

## 目的

`event 名前 = when 真偽式` で組み込みイベントの `.elapsed` 参照を禁止し、`when` を通知駆動の離散状態遷移（`count`・`combo`・`latest()`）へ純化する。時間経過による変化は `.onFrame` 側で書く契約に揃えることで、連続時間立ち上がりの取りこぼしと `set_event_mask` の基準時刻ずれを同時に解消する。

## 確定方針（合意済み）

- T156 で構文解析・診断回復・補完が共通の可否判定を使うようになってから着手する。この PR の製品変更は `crates/lang` の共通判定に閉じる。
- **`when` 条件での `.elapsed` 参照を静的エラーとして禁止する**（`saber.speed` や他の作者イベントと同じ扱い）。
- `examples/` の内蔵作例では `when` 内で `.elapsed` を使用していないため作例への影響はない。
- 既存テストで便宜的に `when` 内で `.elapsed` を参照している 4 箇所（[studio_session_io.rs](../../crates/app/src/tests/studio_session_io.rs)、[events.rs](../../crates/app/src/tests/events.rs)、[frame_events.rs](../../crates/lang/tests/frame_events.rs)）は、新契約に沿って書き換える（未発生 `+∞` 算術エラー／短絡評価テストは `.onFrame` 側または別の式で継続検証する）。

## やること・受け入れ条件

- [ ] [言語仕様 §5](../spec/language.md) の `when` 禁止入力へ `.elapsed` を追記する
- [ ] `crates/lang` の共通判定で組み込みイベントの `.elapsed` を `when` 内だけ禁止し、`.count` と `.onFrame` での時刻参照を保つ
- [ ] `when events.noteCut.` の補完は `count` のみ、`.onFrame` 内の `events.noteCut.` は `count` と `elapsed` になることを対で検証する。入力後の診断と、周囲に書きかけの式がある場合の診断回復も同じ規則に従う
- [ ] 既存テスト 4 箇所（`studio_session_io.rs`・`events.rs`・`frame_events.rs`）を更新し、`when` での `.elapsed` 禁止診断テストと複数回通知での立ち上がり検証テストを追加する
- [ ] Rust ワークスペーステスト（`cargo test --workspace --offline --locked`）・Clippy・文書リンク検査を通す
