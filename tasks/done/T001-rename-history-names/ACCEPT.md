# ACCEPT <ID>

受け入れセッションが回ごとに追記する。

<!-- 書式
## 第 1 回（<日付>）

- 判定：合格 / 条件付き合格 / 差し戻し
- 対象：<基点コミット>..<HEAD のコミット>

### 受け入れ条件
| # | 結果 | 根拠（コマンド・結果・runId） |
| --- | --- | --- |
| A1 | | |

### 範囲・禁止事項・整理・記録
- 範囲：
- 禁止事項：
- 整理：
- 記録：

### 指摘
- <条件付き合格の軽微な指摘。なければ「なし」>

### 修正指示（差し戻しのとき）
1. 対象：／期待する状態：／確認方法：
-->

## 第 1 回（2026-12-01）

- 判定：条件付き合格
- 対象：2d974c0..196e785

### 受け入れ条件

| # | 結果 | 根拠（コマンド・結果・runId） |
| --- | --- | --- |
| A1 | 合格 | `git ls-files tests` に `tests/box_saber.rs`・`tests/extrude.rs` があり、旧名はない。`cargo test --offline --locked --test box_saber` が `13 passed`、`--test extrude` が `4 passed` |
| A2 | 合格 | `git ls-files tools/Studio/web/harness` に `stepping-scenarios.mjs`・`section-drag-scenarios.mjs`・`sharing-scenarios.mjs` があり、`b2-scenarios.mjs`・`b2-drag-scenarios.mjs`・`b3-sharing-scenarios.mjs` はない |
| A3 | 合格 | `git grep -n -E '\b[bB][123]([-A-Z]|\b)' -- tools/Studio/web/harness tools/Studio/web/tests` が 0 行・終了コード 1 |
| A4 | 合格 | `web-harness`（WSL）の `runId` 4a8017b4-7577-4db9-a9a8-9b34e3b64c2e：`passed: true`、75 ゲート・失敗 0・`actual` の欠落 0、PNG 46 枚。基点 2d974c0 と HEAD のハーネスを一時フォルダーへ取り出して node で数え、どちらも必須ゲート 75・必須画像 46（重複なし）で PROGRESS.md の記録と一致 |
| A5 | 合格 | `git diff -M --stat 2d974c0..HEAD` で 5 ファイルとも `旧 => 新` と表示される（Rust 2 件は R100、ハーネス 3 件は R085・R086・R086） |
| A6 | 合格 | `core-test`（全スイート ok）、`core-lint`（fmt・clippy とも 0）、`studio-test`（全スイート ok）、`studio-lint`（0）、`web-test`（WSL で typecheck 0、`npm test` 49 pass / 0 fail、build 0）、`cs-build`（警告 0・エラー 0）、`interop`（`core-dll` の後に PASS）。すべて終了コード 0 |

### 範囲・禁止事項・整理・記録

- 範囲：コードの変更は `tests/` の 2 件の改名と、SPEC の「関連ファイル」にあるハーネス 7 ファイルと `section2d.test.mjs` だけ。ほかは `tasks/` の記録だけ。
- 禁止事項：基点のハーネス 7 ファイルと `section2d.test.mjs` に、SPEC の識別子表・文字列の規則表・例外文・テスト名の置き換えを機械的に当て、HEAD の内容と完全に一致することを確かめた。ロジック・期待値・ゲートの説明文・順序の変更はない。テストの削除・skip・`ignore` はない。Rust テストは内容 100% 一致の改名だけ。`Cargo.toml`・`Cargo.lock`・`package.json`・`package-lock.json`・`*.csproj` の差分はない。
- 整理：旧ファイル名は消えている。旧名の再エクスポートや別名はない。`tasks/` 以外のリポジトリ全体で、旧ファイル名と旧識別子への参照は 0 件。余計なファイルの追加はない。
- 記録：PROGRESS と REPORT のコミット（25b7580・3aa2baa・8d7ac60）は実態と一致する。BLOCKED はなし。DECISIONS の D2 は COMMANDS.md の注記どおり。D1 はリポジトリ外の WSL 環境の変更で、SPEC と COMMANDS.md には書かれていない（下の指摘）。

### 指摘

- DECISIONS の D1 で、実装セッションが WSL に Playwright 用の OS ライブラリーを `apt-get` で入れた。リポジトリの依存は変えていないが、COMMANDS.md は `rustup target add` を依存の追加として実装セッションに禁じている。OS パッケージの導入を同じように扱うかが決まっていない。`web-harness` の WSL での前提（wasm ターゲットと Chromium の OS ライブラリー）を COMMANDS.md に書くこと。あわせて、実装セッションが環境を準備してよい範囲を決めること。

### 修正指示（差し戻しのとき）

- なし
