# REPORT T001

実装の各回の終わりに追記する。

## 第 1 回（2026-12-01、25b7580..8d7ac60）

### やったこと

- S1：`tests/compact_prism.rs` → `tests/box_saber.rs`、`tests/path2_extrusion.rs` → `tests/extrude.rs` を `git mv` で改名した。中身は変えていない。
- S2：`b2-scenarios.mjs` → `stepping-scenarios.mjs`、`b2-drag-scenarios.mjs` → `section-drag-scenarios.mjs`、`b3-sharing-scenarios.mjs` → `sharing-scenarios.mjs` を `git mv` で改名した。識別子・文字列・例外文・import を SPEC の規則どおり置き換えた。着手前に基点コミットの必須ゲート数（75）と必須画像数（46）を数え、PROGRESS.md に記録した。
- S3：`surface-scenarios.mjs`・`preview-controls-scenarios.mjs` のスクリーンショット名とドロップするファイル名を置き換えた。`section2d.test.mjs` の 2 つのテスト名から `B2 ` を除いた。

### ステップの結果

| ステップ | 結果 | コミット |
| --- | --- | --- |
| S1 | 完了 | 25b7580 |
| S2 | 完了 | 3aa2baa |
| S3 | 完了 | 8d7ac60 |

### 最終確認（`full` ＋ `web-harness`）

| チェック | 結果 | 備考（runId、ログの場所） |
| --- | --- | --- |
| `core-test` | 合格 | 13 スイートすべて `test result: ok`。`box_saber` 13 passed、`extrude` 4 passed。ログ `target/core-test.log` |
| `core-lint` | 合格 | `cargo fmt --check` と `cargo clippy -D warnings` が終了コード 0 |
| `studio-test` | 合格 | 終了コード 0（9・41・21・5 passed）。ログ `target/studio-test.log` |
| `studio-lint` | 合格 | `cargo fmt --check` と `cargo clippy -D warnings` が終了コード 0 |
| `web-test` | 合格 | WSL で `npm run typecheck`・`npm test`（49 pass / 0 fail）・`npm run build` が終了コード 0（DECISIONS D2） |
| `cs-build` | 合格 | `core-dll` の後に `dotnet build ScriptSaber.sln -c Release` が終了コード 0。ログ `target/cs-build.log` |
| `interop` | 合格 | `core-dll` の後に `InteropSmoke` が `PASS`、終了コード 0。ログ `target/interop.log` |
| `web-harness` | 合格 | `runId` 25e220e9-8286-47de-ab55-343e455cd1fd、75 ゲート・46 画像、失敗ゲート 0（`target/web-harness/runs/`） |

### 受け入れ条件

| # | 結果 | 根拠 |
| --- | --- | --- |
| A1 | 合格 | `git ls-files tests` に `box_saber.rs` と `extrude.rs` があり、旧名はない。`core-test` の `box_saber` 13 passed、`extrude` 4 passed |
| A2 | 合格 | `git ls-files tools/Studio/web/harness` に `stepping-scenarios.mjs`・`section-drag-scenarios.mjs`・`sharing-scenarios.mjs` があり、旧名はない |
| A3 | 合格 | `git grep -n -E '\b[bB][123]([-A-Z]|\b)' -- tools/Studio/web/harness tools/Studio/web/tests` が 0 行・終了コード 1 |
| A4 | 合格 | `web-harness` の `result.json` が 75 ゲート・46 画像で合格。基点コミットの集計（75・46、PROGRESS.md）と一致 |
| A5 | 合格 | `git diff -M --stat 2d974c0..HEAD` で 5 ファイルすべてが `旧 => 新` で表示される |
| A6 | 合格 | `full` の全項目が合格（上の表） |

### `git diff -M --stat 2d974c0..HEAD`（コードと文書の変更。この REPORT と PROGRESS の更新は含まない）

```text
 tasks/HANDOFF.md                                   |   2 +-
 tasks/active/T001-rename-history-names/ACCEPT.md   |  27 ++++
 tasks/active/T001-rename-history-names/BLOCKED.md  |  14 ++
 .../active/T001-rename-history-names/DECISIONS.md  |  22 ++++
 tasks/active/T001-rename-history-names/PLAN.md     |  31 +++++
 tasks/active/T001-rename-history-names/PROGRESS.md |  26 ++++
 tasks/active/T001-rename-history-names/REPORT.md   |  20 +++
 tasks/active/T001-rename-history-names/SPEC.md     | 144 +++++++++++++++++++++
 tests/{compact_prism.rs => box_saber.rs}           |   0
 tests/{path2_extrusion.rs => extrude.rs}           |   0
 .../web/harness/preview-controls-scenarios.mjs     |  48 +++----
 .../web/harness/preview-export-scenarios.mjs       |  16 +--
 tools/Studio/web/harness/run.mjs                   |  30 ++---
 ...ag-scenarios.mjs => section-drag-scenarios.mjs} |  66 +++++-----
 ...sharing-scenarios.mjs => sharing-scenarios.mjs} | 106 +++++++--------
 .../{b2-scenarios.mjs => stepping-scenarios.mjs}   |  58 ++++-----
 tools/Studio/web/harness/surface-scenarios.mjs     |  14 +-
 tools/Studio/web/tests/section2d.test.mjs          |   4 +-
```

### 変更ファイル

- `tests/box_saber.rs`：旧 `tests/compact_prism.rs`（改名のみ）
- `tests/extrude.rs`：旧 `tests/path2_extrusion.rs`（改名のみ）
- `tools/Studio/web/harness/stepping-scenarios.mjs`：旧 `b2-scenarios.mjs`。識別子と文字列を置換
- `tools/Studio/web/harness/section-drag-scenarios.mjs`：旧 `b2-drag-scenarios.mjs`。import・識別子・文字列・例外文を置換
- `tools/Studio/web/harness/sharing-scenarios.mjs`：旧 `b3-sharing-scenarios.mjs`。import・識別子・文字列を置換
- `tools/Studio/web/harness/preview-export-scenarios.mjs`：import と `b3-` の 3 つの名前を置換
- `tools/Studio/web/harness/surface-scenarios.mjs`：`b1-` のスクリーンショット名を置換
- `tools/Studio/web/harness/preview-controls-scenarios.mjs`：`b1-` のスクリーンショット名とドロップするファイル名を置換
- `tools/Studio/web/harness/run.mjs`：import・スプレッドする識別子・`captureStepping`・`enter` の区切り名を置換
- `tools/Studio/web/tests/section2d.test.mjs`：2 つのテスト名から `B2 ` を除く
- `tasks/active/T001-rename-history-names/PROGRESS.md`・`DECISIONS.md`・`REPORT.md`：記録

### 未完了・BLOCKED

- なし。SPEC の規則表にない `b1-`・`b2-`・`b3-` の名前は見つからず、DECISIONS への追記は不要だった。
