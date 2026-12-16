---
phase: now
order: 1
---

# T161: パーティクルのモデル・言語構文・解析・フレーム評価

## 目的

[言語仕様](../spec/language.md#6-パーティクルparticles) に従い、`particles { ... }` ブロック・発生源（`point`・`line`・`sphere`）・属性・`.burst(on, count)`・`.onFrame { self.rate(...) / self.color(...) }` を共通コアの純粋クレート（`model`・`lang`・`analysis`・`frame`）へ実装する。

## 受け入れ条件

- [ ] `crates/model` にパーティクルエミッター定義・形状・空間・バースト・フレーム更新（`rate` / `color`）・上限（エミッター 8 個、同時粒子 256 粒、`rate <= 256`、`burst <= 128`）および共通調整適用規則を追加する
- [ ] `crates/lang` で `particles { ... }`（任意・最大 1 回）・`point`/`line`/`sphere`・全属性・`.burst(on = ..., count = ...)`・`.onFrame`（`self.rate`・`self.color`）・`event`/`let`/`delete` と全エラー診断を実装し、単体テスト（正常系・異常系・上限・共通調整・左手鏡映）を通す
- [ ] `crates/analysis` で `particles` ブロックの構文解析回復・型推論・補完・ステップ位置・診断対応を追加し、テストを通す
- [ ] `crates/frame` でパーティクル用 `.onFrame`（`self.rate` の `0..=256` クランプ、`self.color` 更新）と `.burst` 発火回数の評価を実装し、テストを通す
- [ ] `cargo fmt`・`cargo clippy`・`cargo test --workspace --offline --locked`・`./tools/ReadBudget.ps1 -Strict`・`./tools/CheckDocLinks.ps1` をすべて通す
