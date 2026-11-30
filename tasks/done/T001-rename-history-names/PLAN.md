# PLAN T001 経緯名のファイルと識別子を改名する

1 ステップ = 1 コミット。進捗は PROGRESS.md に書き、このファイルには書かない。

### S1 Rust の結合テストを改名する

- 依存：なし
- 作業：
  - `git mv tests/compact_prism.rs tests/box_saber.rs`
  - `git mv tests/path2_extrusion.rs tests/extrude.rs`
  - 中身は変えない。
- 完了条件：`core-test`、`core-lint`。`cargo test --offline --locked --test box_saber` が `13 passed`、`cargo test --offline --locked --test extrude` が `4 passed`。

### S2 ステップ実行・断面ドラッグ・共有のハーネスを改名する

- 依存：なし
- 作業：
  - 着手前に、基点コミットでの `run.mjs` の必須ゲート数と必須画像数を数え、PROGRESS.md に記録する（SPEC の A4）。
  - `b2-scenarios.mjs` → `stepping-scenarios.mjs`、`b2-drag-scenarios.mjs` → `section-drag-scenarios.mjs`、`b3-sharing-scenarios.mjs` → `sharing-scenarios.mjs` を `git mv` する。
  - SPEC の「WebHarness の識別子」と、文字列の規則表のうち `stepping-scenarios.mjs`、`section-drag-scenarios.mjs`、`sharing-scenarios.mjs`、`preview-export-scenarios.mjs`、`run.mjs` の行を適用する。import のパスを直す。
- 完了条件：`web-test`、`web-harness`（合格し、必須ゲート数・必須画像数が PROGRESS.md の記録と一致）。`git grep -n -E '\b[bB][23]([-A-Z]|\b)' -- tools/Studio/web/harness` が 0 行。

### S3 表面・プレビュー操作のスクリーンショット名と単体テスト名を直す

- 依存：S2（同じ `web-harness` の実行で両方を確かめるため）
- 作業：
  - SPEC の文字列の規則表のうち `surface-scenarios.mjs`、`preview-controls-scenarios.mjs` の行を適用する。
  - `tools/Studio/web/tests/section2d.test.mjs` の 2 つのテスト名から `B2 ` を除く。
- 完了条件：`web-test`、`web-harness`（合格し、必須ゲート数・必須画像数が PROGRESS.md の記録と一致）。SPEC の「A3 の検索」が 0 行。

最終確認（`full` ＋ `web-harness`）は、実装ルールの「終わり方」で行う。REPORT.md には、A1〜A6 の結果と `git diff -M --stat <基点コミット>..HEAD` の出力を書く。
