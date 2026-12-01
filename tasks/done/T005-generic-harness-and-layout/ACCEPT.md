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
- 対象：1bef8ca..8ab94fa

### 受け入れ条件

| # | 結果 | 根拠（コマンド・結果・runId） |
| --- | --- | --- |
| A1 | 合格 | SPEC の A1 のコマンド（Git Bash）：一致なし、終了コード 1 |
| A2 | 合格 | SPEC の A2 のコマンド（Git Bash）：一致なし、終了コード 1 |
| A3 | 合格 | D1 `89809b81fead428887c5b15a71ccd7b7`、D2 `0c7e70acc34e4ff1ba66d218b7e5ad03`、D3 `52ad2537f2704a99b4b7e625f84dd944`、D4 `4672a5b155764aa69531e583be1fc456`、D7 `c2455f76e7a44521b96b07b671744687`。A3 のスクリプトで、各結果のキーが 22 個で差分 0、`true` でないゲート 0、`outcome` は `passed` |
| A4 | 合格 | D1〜D4 が `ok: true`、`exitCode: 0`（新しい配置とビルド出力。`cs-build` の出力 `target/dotnet/bin/<プロジェクト>/release/` から配置） |
| A5 | 合格 | D4 `4672a5b155764aa69531e583be1fc456`。A5 のスクリプトに合格。6/6 フレームで左右の `body`・`rib` の期待色が異なる。`handle` の縞は全フレーム両手で `applicable`・`matches` が `true`（測定 11 組、うち対比 11 組） |
| A6 | 合格 | D5 `6018f1e588f94374b321a8fa68bd6398`：`exitCode: 2`、`observed.standardFallbackShown = true`、`assertions.expectedDefinitionOpened = false`、`observed.expectedParts = null` |
| A7 | 合格 | D6 `123af951a8c54cf4909a438c8c81484e`：`exitCode: 1`（`RequirePixels names a part this script does not contain: blade.missing`） |
| A8 | 合格 | D7 `c2455f76e7a44521b96b07b671744687`：`Watch.ps1 -RequirePixels blade.body -MaxRuns 1` が `exitCode: 0` |
| A9 | 合格 | `git ls-files src tests \| grep -v '\.rs$'` が空。`git ls-files '*.csproj'` が `mod/` の 3 行 |
| A10 | 合格 | `git diff -M --name-status 1bef8ca HEAD -- ...`：`ScriptSaber.csproj`（R089）と `.gitignore`（D）以外はすべて `R100` |
| A11 | 合格 | SPEC の A11 のコマンド（Git Bash）：一致なし、終了コード 1 |
| A12 | 合格 | 最終確認と実機の後に実行。旧出力・旧プロジェクトのディレクトリなし、`mod` の下に `bin`・`obj` なし、`target\dotnet` と `target\wasm\wasm32-unknown-unknown\release\studio_wasm.wasm` あり、`git status --porcelain` が空 |
| A13 | 合格 | `doc-links`、`core-test`、`core-lint`、`studio-test`、`studio-lint`、`web-test`、`cs-build`、`core-dll`、`interop`、`desktop-test`、`web-harness`（`target/web-harness/runs/0b64880c-3c75-41b3-ad8a-da1aeda62fd8`、75 ゲート、失敗 0）がすべて終了コード 0 |

実機は D1 を単発、D2〜D7 を同じ常駐セッションで実行し、`Stop.ps1` で終了を確かめた（終了コード 0）。実行前にゲームのプロセスがないことを確認した。環境の変更（`npm ci` など）はしていない。

### 範囲・禁止事項・整理・記録

- 範囲：変更ファイルは「関連ファイル」「新規作成してよい」の範囲内。範囲外の `tools/CheckDocLinks.ps1` は DECISIONS D7 に理由がある（SPEC 内のコードブロックのリンク誤検出で `doc-links` が通らない）。妥当。
- 禁止事項：`Cargo.toml`・`Cargo.lock`・`package*.json` の差分なし。`*.csproj` の差分はパスの修正だけで、依存の追加なし。Rust・Studio・Web のテストと WebHarness は無変更。削除したテストは SPEC が置き換えを許した TestHarness の旧ゲートと Etched 専用の判定だけ。公開インターフェースの変更は SPEC の「インターフェース」の範囲内。
- 整理：SPEC の削除・一本化の対象は消えている（旧観測型・旧期待値型・`GripStripeProbe`・`Common.ps1` の旧関数・旧ゲート・旧 CLI 引数・`.gitignore` の行・`src/BeatSaberMod/.gitignore`・`--target-dir target`）。`TODO`・デバッグ出力・コメントアウトは追加されていない。下の「指摘」の 2 件だけが残る。
- 記録：DECISIONS D1〜D8 は SPEC の範囲内。BLOCKED はなし。PROGRESS と REPORT のステップとコミットは `git log` と一致する。

### 指摘

- 基点では追跡ファイルに BOM 付きのものがなかったが、次の 6 ファイルに UTF-8 の BOM が付いた（BOM 以外は ASCII）：`mod/ScriptSaber.TestHarness/MotionCapture.cs`、`StripeProbe.cs`、`SurfaceObservation.cs`、`tools/BuildSurfaceShader.ps1`、`tools/Studio/web/src/surface-shader.ts`、`tools/TestHarness/Run.ps1`。
- パスの区切りが二重のバックスラッシュになっている：`ScriptSaber.sln` 5 行目の `mod\ScriptSaber\ScriptSaber.csproj`（ほかの 2 行は単一）、`tools/BuildSurfaceShader.ps1` 10 行目の `'mod\ScriptSaber\Shaders\Surface.shader'`。動作はするが、ほかの行と表記がそろっていない。
- 参考：入力を開けないとき（D5）、`handSpeedsDiffer` は `true` になる（`FrameProgram` がないため）。SPEC の「部品とトレイルのゲートをすべて `false`」にこのゲートが入るかは明記がなく、`expectedDefinitionOpened = false` で不合格になるため実害はない。
