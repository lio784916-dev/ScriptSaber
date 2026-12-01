# ACCEPT T003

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

- 判定：合格
- 対象：821042b..da70388

### 受け入れ条件

| # | 結果 | 根拠（コマンド・結果・runId） |
| --- | --- | --- |
| A1 | 合格 | `tasks/COMMANDS.md` の冒頭の段落の直後に「PowerShell 5.1 の引数の注意」がある。`"` が落ちること（`git grep -E '"start":[1-9]'` の例つき）、Git Bash か `Select-String` で回避すること、`powershell -NoProfile -Command "..."` で包まないことの 3 点を書いている |
| A2 | 合格 | `tasks/roles/spec.md` の「SPEC の書き方」に、`"` を含む引数のコマンドは実行シェルを明記する項目があり、`../COMMANDS.md#powershell-51-の引数の注意` へリンクしている |
| A3 | 合格 | `web-test`・`web-harness` の欄が `wsl.exe --cd "$PWD\tools\Studio\web" bash -lc '...'` の形。`bash -lc` の理由（`~/.cargo/env` で `cargo` が PATH に入る）、`--cd` の理由（`'<コマンド>'` に `"` を入れずに済む）、Windows 側で `npm ci`・`npm run` を実行しないことを書いている。見出しも「リポジトリのルートから WSL で実行」に直っている |
| A4 | 合格 | リポジトリのルートの Windows PowerShell 5.1 で、欄のコマンドを一字一句そのまま実行（出力だけ一時フォルダーのログへリダイレクト）。終了コード 0。typecheck 成功、`npm test` 49 pass / 0 fail、`vite build` 成功 |
| A5 | 合格 | A4 の後に欄のコマンドをそのまま実行し、終了コード 0。runId `f6f0e92a-baac-486c-8db5-6298991d08b4`、`passed: true`、75 ゲート、`failedGates` は空。`target/web-harness/runs/f6f0e92a-baac-486c-8db5-6298991d08b4/` に `result.json`・`harness.log`・`done.json` と PNG 一式がある |
| A6 | 合格 | 「実行環境の準備」の節に 4 項目がある：人が事前に用意するもの（`install-deps chromium` が `sudo apt-get` を使うので人のいないセッションで実行できないことを含む。`docs/studio-web.md#準備とビルド` へリンク）、セッションが実行してよいもの（`npm ci`、条件つきの `playwright install chromium`、記録先は実装が DECISIONS・受け入れが ACCEPT）、禁止するもの、前提が欠けたとき（実装は BLOCKED、受け入れは差し戻し、人が実行すべきコマンドを書く） |
| A7 | 合格 | Git Bash の `git grep -n "入っていなければ WSL" -- tasks/COMMANDS.md` が 0 行・終了コード 1。`tasks/roles/implement.md` の禁止事項が「依存の追加。環境の準備は [検証コマンド](../COMMANDS.md) の「実行環境の準備」で許したものだけ行ってよい。」になり、規則は書き写していない |
| A8 | 合格 | `git diff --stat 821042b..HEAD` は `tasks/COMMANDS.md`、`tasks/roles/implement.md`、`tasks/roles/spec.md`、T003 のタスクフォルダー、`tasks/HANDOFF.md`。`tasks/HANDOFF.md` は指示書セッションのコミット（32d1b57）での変更だけ |
| A9 | 合格 | `doc-links`（`all links resolve`）、`core-test`（全テストバイナリで失敗 0）、`core-lint`（fmt・clippy）、`studio-test`（7・9・41・21・5 passed、失敗 0）、`studio-lint`（fmt・clippy）、`web-test`（A4）、`cs-build`（0 個の警告・0 エラー）、`interop`（`core-dll` の後に PASS）、`web-harness`（A5）。すべて終了コード 0 |

### 範囲・禁止事項・整理・記録

- 範囲：実装のコミット（42b1b1e・0c9625b・5ed848f・da70388）が変えたのは `tasks/COMMANDS.md`、`tasks/roles/implement.md`、`tasks/roles/spec.md`、T003 の記録ファイルだけ。SPEC の「変更範囲」に収まる。`docs/`、`tools/`、`tasks/roles/accept.md` などの「触らないもの」に差分はない。
- 禁止事項：コード・テストの差分はない。`Cargo.toml`・`Cargo.lock`・`package.json`・`package-lock.json`・`*.csproj` の差分もない。公開インターフェースの変更、データの削除もない。既存の ID の名前と `full` の構成は変わっていない。
- 整理：旧注記（`wasm32-unknown-unknown` が Windows になければ WSL で実行する、`rustup target add` を行わない）は消え、同じ趣旨の文は「実行環境の準備」と「Studio Web」の節の 1 か所ずつにまとまっている。`docs/studio-web.md` の導入手順は書き写さずリンクしている。`TODO` や余計なファイルはない。`tasks/roles/accept.md` の判定表（前提が欠けた場合を差し戻しとする）と、新しい節の「受け入れセッションは差し戻し」は矛盾しない。
- 記録：DECISIONS の D1（節の置き場所）は SPEC の設計 3 が実装に委ねた範囲内。D2 で環境準備のコマンドを実行していないことを記録している。BLOCKED はなし。PROGRESS の S3 のコミット欄は「このコミット」と書いているが、REPORT には 5ed848f とあり、実態と一致する。

### 環境準備のコマンド

- 実行していない。`node_modules/` はあり、`package-lock.json` に差分はなく、`web-harness` も Chromium の欠落なしで起動した。

### 指摘

- なし。

### 修正指示（差し戻しのとき）

- なし。
