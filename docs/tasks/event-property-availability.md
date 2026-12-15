---
phase: now
order: 11
---

# T156: イベントのプロパティを使える文脈の判定を言語処理と補完で共有する

## 目的

[T147](when-elapsed-semantics.md) の前に、組み込みイベントと作者イベントの `count`・`elapsed` をどの文脈で使えるか、同じ規則で判定できるようにする。ここでは[現行の言語仕様](../spec/language.md) を保ち、禁止規則の変更は T147 で行う。

## 責務境界

[厳密な構文解析](../../crates/lang/src/syntax/frame.rs) と [書きかけの式の回復](../../crates/analysis/src/expression.rs) はそれぞれの解析手順を保つ。[補完](../../crates/analysis/src/completion.rs) は受け手の型だけで候補を出すと、文脈によって禁止したプロパティを提示し続ける。共有するのは、イベントの種類・文脈・プロパティに対する可否判定に絞る。

## やること・受け入れ条件

- [ ] `crates/lang` で判定の公開面を決め、厳密な構文解析から利用する。既存の[プロパティ定義](../../crates/model/src/catalog.rs) を再利用し、名前・型の一覧を増やさない
- [ ] `crates/analysis` の診断回復と補完が同じ判定を使い、個別の禁止リストや構文解析器の統合を必要としないようにする
- [ ] `when` と `.onFrame` のそれぞれで、ドット直後の候補、入力後の診断、書きかけの文書での回復を厳密な解析の可否と照合する。現行の組み込みイベントの扱いと、`when` から作者イベントを参照できない制約を維持する
- [ ] `cargo test --workspace --offline --locked` と `./tools/ReadBudget.ps1 -Strict` を通す
