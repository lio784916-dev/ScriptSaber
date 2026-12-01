# SPEC T002 長い docs を削る

- タスクブランチ：`task/T002-trim-long-docs`
- 基点コミット：`ed23e23`
- 元の文書：なし（`tasks/HANDOFF.md` の「次のタスク候補」）

## 目的

`docs/` の Studio 関連文書とロードマップに、特定の作例のバイト位置や停止番号に頼る長い手順がある。完了したマイルストーンの経緯や、README や各文書と重複する現状説明も残っている。読むのに時間がかかるうえ、作例や実装を変えるたびに直す箇所が増える。手順・経緯・重複を削り、使い方と設計方針と契約だけを残す。あわせて、文書間のリンクとアンカーが切れていないかを検査するツールを加える。後続の整理タスク（作例の整理、C# の集約、ビルド出力の一本化）でも、参照の書き換えをこのツールで確かめられるようにする。

## 設計

### 1. リンク検査ツール `tools/CheckDocLinks.ps1`

リポジトリのルートで `powershell -NoProfile -File tools/CheckDocLinks.ps1` として実行する。Windows PowerShell 5.1 で動かす。

- 対象：`git ls-files -- "*.md" ":!:tasks/done/**" ":!:tasks/example/**"` が返す Markdown。
- 本文中の `](<リンク先>)` を全件取り出す。`http:`・`https:`・`mailto:` で始まるものは対象外にする。
- `<パス>#<アンカー>` に分ける。パスが空なら同じファイルを指す。パスはリンク元のファイルのディレクトリを基準に解決する。
  - パスが存在しなければ `missing file` とする。
  - アンカーがあり、リンク先が `.md` なら、リンク先の見出しから GitHub 式のアンカーを作って照合する。見つからなければ `missing anchor` とする。アンカーは URL デコードしてから照合する。
- 見出しは `#`〜`######` で始まる行とし、コードフェンス（```` ``` ```` と `~~~`）の中は除く。アンカーの作り方は次のとおり。
  1. 見出しの文字列を小文字にする。
  2. Unicode の文字・数字・結合文字・空白・`_`・`-` 以外を除く。
  3. 空白を `-` に置き換える。
- 切れたリンクがあれば、`<リンク元の相対パス>: <リンク> (missing file|missing anchor)` を 1 行ずつ出力して終了コード 1 で終わる。なければ `all links resolve` を出力して終了コード 0 で終わる。

指示書セッションで試作し、基点コミットで終了コード 0 になることを確認したものが次である。この内容を基本とし、細部の整え方は実装に委ねる。

```powershell
$ErrorActionPreference = 'Stop'
function Get-Slugs([string]$path) {
    $inFence = $false
    $slugs = @{}
    foreach ($line in [IO.File]::ReadAllLines($path)) {
        if ($line -match '^\s*(```|~~~)') { $inFence = -not $inFence; continue }
        if (-not $inFence -and $line -match '^#{1,6}\s+(.+?)\s*#*\s*$') {
            $slug = ($Matches[1].ToLowerInvariant() -replace '[^\p{L}\p{N}\p{M} _-]', '') -replace ' ', '-'
            $slugs[$slug] = $true
        }
    }
    $slugs
}
$broken = @()
$files = git ls-files -- "*.md" ":!:tasks/done/**" ":!:tasks/example/**" | ForEach-Object { Get-Item -LiteralPath $_ }
foreach ($file in $files) {
    $text = [IO.File]::ReadAllText($file.FullName)
    foreach ($m in [regex]::Matches($text, '\]\(([^)\s]+)\)')) {
        $link = $m.Groups[1].Value
        if ($link -match '^(https?:|mailto:)') { continue }
        $parts = $link -split '#', 2
        $target = if ($parts[0]) { Join-Path $file.DirectoryName $parts[0] } else { $file.FullName }
        if (-not (Test-Path -LiteralPath $target)) { $broken += "$(Resolve-Path -Relative -LiteralPath $file.FullName): $link (missing file)"; continue }
        if ($parts.Count -eq 2 -and $target -like '*.md') {
            $anchor = [Uri]::UnescapeDataString($parts[1])
            if (-not (Get-Slugs (Resolve-Path -LiteralPath $target).Path).ContainsKey($anchor)) { $broken += "$(Resolve-Path -Relative -LiteralPath $file.FullName): $link (missing anchor)" }
        }
    }
}
if ($broken.Count) { $broken; exit 1 } else { 'all links resolve' }
```

`tasks/COMMANDS.md` に新しい節「文書」を設け、ID `doc-links` でこのコマンドを登録する。「全体確認」の `full` の先頭に `doc-links` を加える。

### 2. `docs/studio-cli.md`

作例のバイト位置・停止番号・色の値に頼る長い PowerShell の手順を消す。コマンドの意味・引数・出力の説明と表は残す。

- 次の 4 節を、見出しごと削除する。
  - `### Etched Saber の左右色と TOML 復元を試す`
  - `### PowerShell で AI の出力と一回の Undo を試す`。ただし、節の末尾にある `paste-commands` の短い例（「複数の論理コマンドを渡す場合も…」の段落とその PowerShell ブロック）は、`## AI に状態を渡し、回答を貼り付ける` の末尾へ移す。移すときは、削除した手順の変数 `$work` に頼らず、`## 編集状態を書き出す` で作る `target\studio-session.toml` を `restore` する形に直す。
  - `## Etched Saber で書きかけの式を試す`
  - `### 旧版の表示を別のセッションへ渡す`
- 残す節の中にある短いコマンド例（`steps`・`step`、`render`、制御点の `begin-drag` など、作例名と停止番号だけを使い、バイト位置を使わないもの）は残す。作例ファイルのパス（`examples\design\etched-saber.scriptsaber`）は変えない。
- 削除で切れる他文書からのリンクは、次のとおり直す。
  - `docs/studio-vision.md` の `studio-cli.md#etched-saber-で書きかけの式を試す` → `studio-cli.md#書きかけの本文を診断補完する`
  - `docs/studio-architecture.md` の `studio-cli.md#旧版の表示を別のセッションへ渡す` → `studio-cli.md#形状の呼び出しを一つずつたどる`

### 3. `docs/studio-vision.md`

- `## 現在できることと残っていること` を見出しごと削除する。
- 完成像の各節と `## Etched Saber で確認する制作の流れ` は残す。この節の番号付きの 6 項目は変えない。変えてよいのは、上の 2. で直すリンク 1 か所だけである。

### 4. `docs/studio-architecture.md`

- 冒頭の 2 段落目（「現在の CLI は、範囲置換、制御点編集、貼り付けを同じ履歴で扱う。」で始まる現状説明）を削除する。
- `## 配布とアダプターの構成` の 2 段落目の先頭の文「Web 版の実用機能と公開ワークフローを整備した。」を削除する。同じ段落にある `development-roadmap.md` へのリンクは、5. で改名した見出しのアンカーに直す。
- `## 描画シーンとレンダラー` の「2D と Split」の項目から、作例の停止番号に頼る文「断面を編集中の停止4ではガイドが描かれ、刃の押し出しは停止7で現れる。」を削除する。
- `## Etched Saber で確認する` を見出しごと削除する。ただし、最後の段落（「現行の解析では短い 1 ファイルを毎回全解析する。」で始まる性能目標：解析・評価は数ミリ秒、ドラッグ中は 60 fps、中央値と 95 パーセンタイルの計測）は、`## 共通コアから得る解析・評価結果` の末尾（`### 要素と本文の対応` の前）へ移す。移すときは「Etched Saber の入力」を「公式作例の入力」に直す。

### 5. `docs/development-roadmap.md`

残す節：`## 開発の優先順位`、`## 開発中に守る設計方針`、`## 公開製品と開発・検証用コードの境界`、`## 開発の節目で確認すること`、`## 未実装の言語設計方針`、`## 初回リリース後の将来構想`。最後の 2 節の本文は変えない。

- `## 開発の優先順位` の 3 段落目から、現状の説明「現在の Web 版と CLI は、…共有できる。」の 2 文を削除する。完成条件を述べる 1 文目とリンクは残す。
- `## 公式 Studio の配布と実装順序` を `## 公式 Studio の配布と構成` に改名し、次のように削る。
  - 1 段落目から、経緯と現状の文「Web 版は実用機能と GitHub Pages への公開ワークフローを整備した。公開先での確認は初回デプロイ後に行う。」を削除する。
  - Web 版と Windows ローカル版の 2 項目の箇条書きは残す。
  - AI 連携の機能を列挙する段落（「Web・Windows 版では、現行 DSL の規則、…」）を削除する。同じ内容は `studio-vision.md` の `## 作者と AI が同じ作業を続ける` にある。
  - `studio-engine` を共有する構成の段落（「OS とファイルシステムに依存しない `studio-engine` を…」）は残す。
  - マイルストーン A・B1・B2・B3 の箇条書き、「B3 に続く開発は次の順で進める。」とその番号付きリスト 1〜4 を削除する。
  - レンダラーの段落（「Studio の両レンダラーは Engine が返す構造化されたシーンを使う。」）は残す。
- `## 現在の実装と残っている整理` を見出しごと削除する。中身は次の文書かソースと重複しているので、移さない：構文は `pc-mod.md`、トレイルの描画は `rendering-contract.md`、ABI は `windows-interop.md`、解析は `studio-architecture.md`、Rust API は `src/lib.rs`。トレイル色の `on frame` 更新は `tasks/HANDOFF.md` の候補にある。
- `## 開発の節目で確認すること` は、節目ごとに実装と照合する項目の一覧として残す。
  - 各項目の `[x]`・`[ ]` を外し、通常の箇条書き（`- `）にする。
  - 完了の記録になっている過去形の文を削除する。例：「現行の六つのエクスポートを Rust と C# の定義に照合し、InteropSmoke でメッシュ・材質・フレーム処理と出力バッファを検証した。」は消し、「Mod が使う C ABI の接続文書がその時点の実装と一致する。」と根拠のリンクだけを残す。
  - 「初回デプロイ後、GitHub Pages 上で作例を編集し、ダウンロードできることを確認する。」は項目として残す。
- `## 公開製品と開発・検証用コードの境界` は見出しを変えない（`README.md` からリンクされている）。

### 6. `docs/studio-web.md`

使い方の手順（停止の表、制御点のドラッグ、比較の操作、AI 相談、TOML 共有、GitHub Pages、WebHarness の判定表と照合手順）は残す。

- `## ソース構成と次の段階` を `## ソース構成` に改名する。
- その節の最後の段落（「Windows ローカル版では同じ UI を専用ウィンドウで使い、…」）を削除する。同じ内容は `studio-desktop.md` にあり、`README.md` からリンクされている。

### 共通

- 削った結果、前後の段落がつながらなくなった箇所は、接続のための最小限の言い換えをしてよい。新しい説明や現状の記述は書き足さない。
- リンク先の見出しを改名・削除したら、同じステップで `README.md` と `docs/` のリンクを直し、`doc-links` を合格させる。

## インターフェース

- 新しいコマンド：`tools/CheckDocLinks.ps1`（引数なし。終了コード 0 が合格、1 が切れたリンクあり）。`tasks/COMMANDS.md` の ID `doc-links`。
- 文書のアンカーの変更：`development-roadmap.md#公式-studio-の配布と実装順序` → `#公式-studio-の配布と構成`、`studio-web.md#ソース構成と次の段階` → `#ソース構成`。削除：`studio-cli.md` の 4 節、`studio-vision.md#現在できることと残っていること`、`studio-architecture.md#etched-saber-で確認する`、`development-roadmap.md#現在の実装と残っている整理`。
- それ以外の変更はなし。

## 関連ファイル

| パス | 読む理由・変える内容 |
| --- | --- |
| `docs/studio-cli.md` | 設計 2. の 4 節を削除し、`paste-commands` の例を移す |
| `docs/studio-vision.md` | 設計 3. の節を削除し、CLI へのリンク 1 か所を直す |
| `docs/studio-architecture.md` | 設計 4. の現状説明・停止番号の文・確認節を削除し、性能目標を移す。リンク 2 か所を直す |
| `docs/development-roadmap.md` | 設計 5. の経緯・現状・重複を削除し、見出しを改名し、確認項目の完了印を外す |
| `docs/studio-web.md` | 設計 6. の見出しを改名し、最後の段落を削除する |
| `README.md` | `docs/` へのリンクを読む。アンカーが変わる場合だけ直す（調査時点では変更不要） |
| `docs/studio-desktop.md`、`docs/rendering-contract.md` | 削除・改名する見出しへのリンクがないかを確かめる（調査時点ではない） |
| `tasks/COMMANDS.md` | 「文書」の節と `doc-links` を加え、`full` の先頭に `doc-links` を加える |
| `tools/CheckDocLinks.ps1` | 新規作成。設計 1. のリンク検査 |

## 変更範囲

- 変更してよい：`docs/studio-cli.md`、`docs/studio-vision.md`、`docs/studio-architecture.md`、`docs/development-roadmap.md`、`docs/studio-web.md`、`tasks/COMMANDS.md`。`README.md` と、その他の `docs/*.md` は、切れたリンクを直す場合に限る。
- 新規作成してよい：`tools/CheckDocLinks.ps1`

## 削除・一本化の対象

- `docs/studio-cli.md`：`### Etched Saber の左右色と TOML 復元を試す`、`### PowerShell で AI の出力と一回の Undo を試す`（`paste-commands` の例は移す）、`## Etched Saber で書きかけの式を試す`、`### 旧版の表示を別のセッションへ渡す`
- `docs/studio-vision.md`：`## 現在できることと残っていること`
- `docs/studio-architecture.md`：冒頭の現状説明の段落、「Web 版の実用機能と公開ワークフローを整備した。」、停止 4・7 の文、`## Etched Saber で確認する`（性能目標の段落は移す）
- `docs/development-roadmap.md`：`## 現在の実装と残っている整理`、マイルストーン A・B1〜B3 と「B3 に続く開発」1〜4、AI 連携を列挙する段落、優先順位と配布の節にある現状・経緯の文、確認項目の `[x]`・`[ ]` と過去形の完了記録
- `docs/studio-web.md`：`## ソース構成と次の段階` の最後の段落

## 触らないもの

- `examples/` と、文書中の作例ファイルのパス（`examples/design/` を含む）。作例の整理は別タスク。
- `docs/pc-mod.md`、`docs/test-harness.md`、`docs/windows-interop.md`、`docs/rendering-contract.md`、`docs/studio-desktop.md` の本文（切れたリンクの修正を除く）。
- `studio-vision.md` の完成像の各節と `## Etched Saber で確認する制作の流れ` の 6 項目。
- `development-roadmap.md` の `## 未実装の言語設計方針` と `## 初回リリース後の将来構想` の本文。
- `studio-web.md` のビルド出力の表（`tools/Studio/target` などの出力先）。ビルド出力の一本化は別タスク。WSL での Web 検証の前提も別タスク。
- コード、テスト、ハーネス、`AGENTS.md`、`tasks/` の `COMMANDS.md` 以外のファイル。

## 許可事項（書かれていないものは禁止）

- 公開インターフェースの変更：上の「インターフェース」にある文書アンカーの改名・削除だけ。
- 依存の追加：なし（`tools/CheckDocLinks.ps1` は Windows PowerShell 5.1 と Git だけを使う）
- データの削除：上の「削除・一本化の対象」にある文書の節・段落・文だけ。
- テストの変更（削除・期待値の変更）：なし

## 制約

- `tools/CheckDocLinks.ps1` は、リポジトリのルートで Windows PowerShell 5.1（`powershell -NoProfile -File`）で動くこと。UTF-8（BOM なし）の Markdown を正しく読むこと。
- 文書の日本語の言い回しは、既存の文体に合わせる。

## 受け入れ条件

| # | 条件 | 検証方法 |
| --- | --- | --- |
| A1 | リポジトリ内の Markdown のリンクとアンカーがすべて解決する | `doc-links` が終了コード 0 で `all links resolve` を出力する |
| A2 | `doc-links` が切れたリンクを検出する | 作業ツリーで `docs/studio-cli.md` の見出し `## テスト` を一時的に `## テスト手順` に変えて `doc-links` を実行し、終了コード 1 と `README.md: docs/studio-cli.md#テスト (missing anchor)` を含む出力を確かめる。元に戻してから再実行し、終了コード 0 を確かめる。結果を REPORT.md に書く（変更はコミットしない） |
| A3 | 削除対象の見出しが残っていない | 下の「A3 の検索」が 0 行 |
| A4 | 作例のバイト位置に頼る例が残っていない | 下の「A4 の検索」が 0 行（基点コミットでは 8 行。`studio-architecture.md` の ABI 表にある `"start":0,"end":0` は該当しない） |
| A5 | 確認項目に完了印が残っていない | `git grep -n -E '^- \[[ x]\]' -- docs` が 0 行（基点コミットでは 13 行） |
| A6 | 性能目標が設計文書に残っている | `Select-String -Path docs\studio-architecture.md -Pattern '60 fps' -Encoding UTF8` が 1 件で、その行が `## 共通コアから得る解析・評価結果` の節にある |
| A7 | 残す節が残り、変えない節の本文が変わっていない | 受け入れセッションが `git diff <基点コミット>..HEAD -- docs` を読み、次を確かめる：`development-roadmap.md` の残す 6 節の見出しがある。`## 未実装の言語設計方針`・`## 初回リリース後の将来構想` と、`studio-vision.md` の `## Etched Saber で確認する制作の流れ` の 6 項目に差分がない |
| A8 | 変更が変更範囲に収まる | `git diff --name-only <基点コミット>..HEAD` が、「変更範囲」のファイルと `tasks/active/T002-trim-long-docs/` だけを含む |
| A9 | 全体の検証が合格する | `full`（`doc-links` を含む） |

A3 の検索（リポジトリのルートで、Windows PowerShell で実行する）：

```powershell
$p = '^#+ (Etched Saber の左右色と TOML 復元を試す|PowerShell で AI の出力と一回の Undo を試す|Etched Saber で書きかけの式を試す|旧版の表示を別のセッションへ渡す|Etched Saber で確認する$|現在できることと残っていること|現在の実装と残っている整理|公式 Studio の配布と実装順序|ソース構成と次の段階)'
Select-String -Path docs\*.md -Pattern $p -Encoding UTF8
```

基点コミットでは 9 行が該当する。

A4 の検索：

```powershell
git grep -n -E '"(start|end)":[1-9]|(start|end): [1-9]' -- docs README.md
```

## 検証レベル

- 最終確認：`full`（追加なし）
- 実機（`device`）：不要

## 実装ルール（このタスク固有）

- 日本語を含む検索は、`git grep` ではなく `Select-String -Encoding UTF8` を使う（Windows PowerShell 5.1 からネイティブコマンドへ日本語の引数を渡すと、文字化けすることがある）。
- REPORT.md に、対象の 5 文書の基点コミットと HEAD の行数（`(Get-Content <file> -Encoding UTF8).Count`）を並べて書く。合否には使わない。
