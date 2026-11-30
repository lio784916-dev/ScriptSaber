# SPEC T001 経緯名のファイルと識別子を改名する

- タスクブランチ：`task/T001-rename-history-names`
- 基点コミット：`2d974c0`
- 元の文書：なし（`tasks/HANDOFF.md` の「次のタスク候補」）

## 目的

開発の段階名（マイルストーン B1・B2・B3）や最初の作例名（Compact Prism）に由来するファイル名と識別子が、テストとハーネスに残っている。名前から中身がわからず、探すときに経緯を知っている必要がある。中身に合った名前へ改名し、経緯名を残さない。挙動、判定内容、テストの本体は変えない。

## 設計

改名だけを行う。ロジック・期待値・判定の閾値・検証の順序は変えない。

### Rust の結合テスト

| 旧 | 新 | 中身 |
| --- | --- | --- |
| `tests/compact_prism.rs` | `tests/box_saber.rs` | 箱形状の刃と柄、単位と診断、材質、`blade`/`grip` ブロックの規則 |
| `tests/path2_extrusion.rs` | `tests/extrude.rs` | `path2` 断面の確定、`extrude` と `endScale`、その診断 |

`git mv` で改名し、ファイルの中身は変えない。テスト関数名も変えない。`Cargo.toml` に `[[test]]` の個別指定はないので、ファイル名がそのままテストターゲット名になる。

### WebHarness のファイル

| 旧 | 新 |
| --- | --- |
| `tools/Studio/web/harness/b2-scenarios.mjs` | `tools/Studio/web/harness/stepping-scenarios.mjs` |
| `tools/Studio/web/harness/b2-drag-scenarios.mjs` | `tools/Studio/web/harness/section-drag-scenarios.mjs` |
| `tools/Studio/web/harness/b3-sharing-scenarios.mjs` | `tools/Studio/web/harness/sharing-scenarios.mjs` |

`git mv` で改名し、`import` のパスを直す（`run.mjs`、`section-drag-scenarios.mjs`、`sharing-scenarios.mjs`、`preview-export-scenarios.mjs`）。`readStepState`、`selectStop`、`waitForShareNotice` は今の定義場所（改名後のファイル）に置いたままにする。

### WebHarness の識別子

| 旧 | 新 |
| --- | --- |
| `b2Gates`、`b2Screenshots`、`runB2Scenarios` | `steppingGates`、`steppingScreenshots`、`runSteppingScenarios` |
| `b2DragGates`、`b2DragScreenshots`、`runB2DragScenarios` | `sectionDragGates`、`sectionDragScreenshots`、`runSectionDragScenarios` |
| `b3Gates`、`b3Screenshots`、`runB3Scenarios` | `sharingGates`、`sharingScreenshots`、`runSharingScenarios` |
| `run.mjs` の `captureB2` | `captureStepping` |
| `section-drag-scenarios.mjs` の例外文 `` `B2 control scenario failed: ${name}` `` | `` `Section drag scenario failed: ${name}` `` |

`runMobileSharingScenario` など、経緯名を含まない識別子は変えない。

### WebHarness の文字列（ゲート ID・スクリーンショット名・フレーム名・`enter` の区切り名・ドロップするファイル名）

文字列リテラルとテンプレートリテラルの先頭にある `b1-`・`b2-`・`b3-` を、ファイルごとに次の規則で置き換える。上から順に、最初に当てはまる規則を使う。

| ファイル（改名後） | 規則 |
| --- | --- |
| `stepping-scenarios.mjs` | `b2-step-` → `stepping-`（例：`b2-step-views` → `stepping-views`）。それ以外の `b2-` → `stepping-`（例：`b2-split.png` → `stepping-split.png`、フレーム名 `b2-guide` → `stepping-guide`） |
| `section-drag-scenarios.mjs` | `b2-` → `section-drag-`（例：`b2-control-drag` → `section-drag-control-drag`、`b2-guide-4` → `section-drag-guide-4`、`b2-control-draft.png` → `section-drag-control-draft.png`） |
| `sharing-scenarios.mjs` | `b3-mobile-share` → `sharing-mobile`（ゲート ID と `.png` の両方）。それ以外の `b3-` → `sharing-`（例：`b3-ai-prompt.png` → `sharing-ai-prompt.png`、フレーム名 `b3-toml` → `sharing-toml`） |
| `preview-export-scenarios.mjs` | `b3-preview-export.png` → `preview-export.png`、`b3-save-preview-png` → `preview-export-save-png`、`b3-copy-preview-image` → `preview-export-copy-image` |
| `surface-scenarios.mjs` | `b1-surface` → `surface`（`b1-surface.png` → `surface.png`、`b1-surface-no-stripes.png` → `surface-no-stripes.png`）。それ以外の `b1-` → `surface-`（テンプレート `` `b1-matcap-light-${name}.png` `` → `` `surface-matcap-light-${name}.png` ``） |
| `preview-controls-scenarios.mjs` | `b1-short-etched.scriptsaber` → `short-etched.scriptsaber`。それ以外の `b1-` → `preview-`（例：`b1-wheel-zoom.png` → `preview-wheel-zoom.png`） |
| `run.mjs` | `enter("b2-start")` → `enter("stepping-start")`、`enter("b3-start")` → `enter("sharing-start")` |

同じファイル内の定義側（`*Gates`・`*Screenshots` のキー）と使用側（`gate(...)`、`check(...)`、`enter(...)`、`capture(...)`、`saveAs`、`compareTo` などの引数）を必ずそろえる。改名後の名前がハーネス全体の既存のゲート ID・スクリーンショット名と重複しないことを確認する（調査時点で重複はない）。

### Studio Web の単体テストのタイトル

`tools/Studio/web/tests/section2d.test.mjs` のテスト名から `B2 ` を除く。

- `formats B2 step and drag commands cleanly` → `formats step and drag commands cleanly`
- `executes B2 step, 2D control drag, commit, and single-step undo/redo via WASM` → `executes step, 2D control drag, commit, and single-step undo/redo via WASM`

## インターフェース

- WebHarness の結果 JSON に出るゲート ID と、成果物の PNG ファイル名が、上の規則どおりに変わる。これらを読むコード・文書は、調査時点でリポジトリ内にない。
- Rust のテストターゲット名が `compact_prism` → `box_saber`、`path2_extrusion` → `extrude` に変わる。
- それ以外の変更はなし。

## 関連ファイル

| パス | 読む理由・変える内容 |
| --- | --- |
| `tests/compact_prism.rs` | `tests/box_saber.rs` へ `git mv`。中身は変えない |
| `tests/path2_extrusion.rs` | `tests/extrude.rs` へ `git mv`。中身は変えない |
| `tools/Studio/web/harness/b2-scenarios.mjs` | `stepping-scenarios.mjs` へ改名し、識別子と文字列を置き換える |
| `tools/Studio/web/harness/b2-drag-scenarios.mjs` | `section-drag-scenarios.mjs` へ改名し、import・識別子・文字列・例外文を置き換える |
| `tools/Studio/web/harness/b3-sharing-scenarios.mjs` | `sharing-scenarios.mjs` へ改名し、import・識別子・文字列を置き換える |
| `tools/Studio/web/harness/preview-export-scenarios.mjs` | import のパスと `b3-` の 3 つの名前を置き換える |
| `tools/Studio/web/harness/surface-scenarios.mjs` | `b1-` のスクリーンショット名を置き換える |
| `tools/Studio/web/harness/preview-controls-scenarios.mjs` | `b1-` のスクリーンショット名とドロップするファイル名を置き換える |
| `tools/Studio/web/harness/run.mjs` | import、スプレッドする識別子、`captureB2`、`enter` の区切り名を置き換える。ゲートと必須画像の集計の仕組み（`requiredGates`、`requiredImages`）を読む |
| `tools/Studio/web/tests/section2d.test.mjs` | 2 つのテスト名から `B2 ` を除く |

## 変更範囲

- 変更してよい：上の「関連ファイル」にあるファイル（改名後のパスを含む）
- 新規作成してよい：なし（`git mv` による改名先を除く）

## 削除・一本化の対象

- 旧ファイル名 `tests/compact_prism.rs`、`tests/path2_extrusion.rs`、`tools/Studio/web/harness/b2-scenarios.mjs`、`b2-drag-scenarios.mjs`、`b3-sharing-scenarios.mjs`（改名で消える。旧名の再エクスポートや別名は作らない）
- `tools/Studio/web/harness/` と `tools/Studio/web/tests/` に残る `b1`・`b2`・`b3`・`B2`・`B3` の経緯名すべて

## 触らないもの

- `examples/` のファイル名と中身（`compact-prism-core.scriptsaber` など）。作例の整理は別タスク。これに伴い、テストやハーネス内の作例名由来の名前（`SAMPLE`、`compact`、`etchedFile`、`bloom-compact-prism.png`、ゲートの説明文中の「Compact Prism」など）も変えない。
- Rust のテスト関数名と、テストの本体。
- `docs/development-roadmap.md` のマイルストーン B2・B3 の記述（docs の剪定は別タスク）。
- `data-testid` などアプリ側の名前、`tools/Studio/web/src/`、`tools/Studio/desktop/`、`tools/TestHarness/`、`tests/ScriptSaber.TestHarness/`。
- ゲートの説明文（`*Gates` の値）、判定ロジック、閾値、シナリオの順序。

## 許可事項（書かれていないものは禁止）

- 公開インターフェースの変更：WebHarness の結果 JSON のゲート ID と成果物 PNG の名前の変更（上の規則どおり）。Rust テストターゲット名の変更。
- 依存の追加：なし
- データの削除：なし（ファイルの改名を除く）
- テストの変更（削除・期待値の変更）：`tools/Studio/web/tests/section2d.test.mjs` の 2 つのテスト名の変更のみ。期待値と本体は変えない。Rust テストはファイル名の変更のみ。

## 制約

- 改名は `git mv` で行い、Git が改名として追えるようにする（各ファイルの類似度 50% 以上。`git diff -M --stat <基点コミット>..HEAD` で `=>` と表示される）。
- WASM のビルドに `wasm32-unknown-unknown` ターゲットが要る。Windows に入っていなければ、`web-test` と `web-harness` を WSL で実行してよい（COMMANDS.md の注記どおり）。

## 受け入れ条件

| # | 条件 | 検証方法 |
| --- | --- | --- |
| A1 | Rust の 2 ファイルが新しい名前で存在し、旧名がない。テスト数は `box_saber` 13 件、`extrude` 4 件で、すべて合格する | `git ls-files tests` の出力、`cargo test --offline --locked --test box_saber` と `cargo test --offline --locked --test extrude` の結果行（`13 passed`、`4 passed`） |
| A2 | ハーネスの 3 ファイルが新しい名前で存在し、旧名がない | `git ls-files tools/Studio/web/harness` の出力 |
| A3 | ハーネスと Web の単体テストに経緯名が残っていない | 表の下の「A3 の検索」が 0 行で、終了コード 1 になる |
| A4 | WebHarness が合格し、必須ゲート数と必須画像数が基点コミットと同じである（調査時点の計算で 75 ゲート、46 画像） | `web-harness` の結果 JSON。基点コミットの数は、実装前に `run.mjs` の `requiredGates` と `requiredImages` の要素数を数えて PROGRESS.md に記録し、それと比べる |
| A5 | 改名が Git の改名として記録されている | `git diff -M --stat <基点コミット>..HEAD` で 5 ファイルすべてが `旧 => 新` の形で表示される |
| A6 | 全体の検証が合格する | `full` |

A3 の検索（リポジトリのルートで実行。調査時点では 164 行が該当し、すべて今回の置き換え対象だった）：

```powershell
git grep -n -E '\b[bB][123]([-A-Z]|\b)' -- tools/Studio/web/harness tools/Studio/web/tests
```

## 検証レベル

- 最終確認：`full` ＋ `web-harness`
- 実機（`device`）：不要

## 実装ルール（このタスク固有）

- 置き換えは規則表に従う。表にない `b1-`・`b2-`・`b3-` の名前が見つかったら、同じファイルの規則を当てはめ、DECISIONS.md に記録する。
