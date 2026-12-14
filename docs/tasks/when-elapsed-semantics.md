---
phase: now
---

# T147: `when` 条件での `.elapsed` 参照と立ち上がり発火契約の整理

## 目的

`event 名前 = when 真偽式` で組み込みイベントの `.elapsed` を参照できる現行仕様と実装の食い違いを解消し、連続時間依存の立ち上がり判定・イベントマスク切替時の再基準化・関連テストの整合を取る。

## 背景と現状の事実

- [言語仕様 §5](../spec/language.md) は `when` 条件で禁止する入力を `saber.speed` と他の作者イベントに限定しており、`<イベント>.elapsed` を記述できる。
- 一方、[history.rs](../../crates/frame/src/history.rs) の `notify` は通知適用後の真理値だけを前回保存値と比較しており、時間経過で偽へ戻った状態を戻す経路がない。また `evaluate` は真理値を更新しない。
  - 例：`event pulse = when events.noteCut.elapsed == 0ms`（[studio_session_io.rs](../../crates/app/src/tests/studio_session_io.rs) に実在）は 1 回目のカットで真に張り付き、2 回目以降のカットで立ち上がらない。`elapsed < 200ms` 型も同様。
  - 逆に `elapsed > 1s` 型は、真になる時刻に通知がなければ発火せず、後続通知まで遅延するか次のカットで消える。
- `set_event_mask` も最後の通知時刻 `self.song.time()` で真理値を再基準化しているため、`.elapsed` 依存述語では切替時点の時刻とずれる。
- `crates/lang/tests/frame_events.rs` では時間経過をまたぐ `.elapsed` 依存 `when` の立ち上がりが未検証で、`studio_session_io.rs` の `pulse.count > 1` 分岐もカット 1 回のため未到達。

## 着手前に合意する方針

- **案 A（推奨）：`when` 条件での `.elapsed` 参照を禁止する**
  - `when` は通知駆動の離散状態遷移（`count`・`combo`・`latest()`）に限定し、経過時間による変化は `.onFrame` 側で書く契約に揃える。
  - 連続時間での立ち上がり定義の曖昧さが消え、`set_event_mask` の時刻ずれも同時に発生しなくなる。
- **案 B：`when` での `.elapsed` 参照を残し、立ち上がり定義を再設計する**
  - 通知適用直前の時刻での再評価や、連続時間遷移の厳密な扱い・性能コスト・`set_event_mask` への時刻受け渡し契約を仕様化して実装する。

## やること・受け入れ条件

- [ ] 案 A / 案 B の方針を合意する
- [ ] 合意した方針に沿って [言語仕様 §5](../spec/language.md)・`crates/lang`（必要なら静的検査と診断）・`crates/frame` を更新する
- [ ] [studio_session_io.rs](../../crates/app/src/tests/studio_session_io.rs) と `crates/lang/tests/frame_events.rs` に、複数回通知や禁止診断・時間経過を含む検証テストを整備する
- [ ] Rust ワークスペーステスト（`cargo test --workspace --offline --locked`）と文書リンク検査を通す
