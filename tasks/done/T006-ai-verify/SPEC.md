# SPEC T006 検証コマンドを実行する `ai verify`

- タスクブランチ：`task/T006-ai-verify`
- 基点コミット：`7ede7e9`
- 元の文書：`.inbox/2026-12-01-ai-worker-cli.md`（原本が履歴に残るコミット：`446c26e`）。このタスクは原本の 4.2 節と 5 節の一部だけを扱う。

## 目的

検証コマンドの実行と差分の機械検査を、モデルを使わない Rust の CLI `ai verify` にまとめる。合格判定をモデルの自己申告ではなく、このコマンドの終了コードと結果 JSON で決められるようにする。

あわせて、検証コマンドの定義を機械が読める `tasks/commands.toml` に移す。コマンドを引数の配列で持つので、PowerShell 5.1 の引数の問題を避けられる。後のタスクで `ai run` と `ai task` を同じクレートに足す。このタスクでは作らない。

## 設計

### 1. クレート

- `tools/ai/` に、独立した Cargo のクレート `scriptsaber-ai` を作る。バイナリ名は `ai`。
  - Studio と同じく、自前の `Cargo.toml` と `Cargo.lock` を持つ。ルートの `Cargo.toml` は変えない。
  - `edition = "2024"`、`rust-version = "1.88"` とする。
- 対象は Windows だけである。テストはゲームがなくても通るようにする。
- 起動のしかたは `cargo run --release --locked --manifest-path tools/ai/Cargo.toml -- verify <引数>` とする。
  - リリース版で起動する理由：`ai-test` がデバッグ版をビルドするとき、実行中の `ai.exe` と衝突しないようにするため。

### 2. コマンドの定義（`tasks/commands.toml`）

```toml
[defaults]
timeout = 1800            # 秒

[commands.core-test]
run = [["cargo", "test", "--offline", "--locked"]]

[commands.web-test]
host = "wsl"              # 省略時は "windows"
cwd = "tools/Studio/web"  # リポジトリのルートからの相対パス。省略時はルート
run = [["bash", "-lc", "npm run typecheck && npm test && npm run build"]]

[commands.interop]
needs = ["core-dll"]
run = [["dotnet", "run", "--project", "mod/InteropSmoke/InteropSmoke.csproj", "--configuration", "Release"]]

[groups]
full = ["doc-links", "core-test", "..."]
```

- `run` には、コマンドを引数の配列で 1 つ以上書く。順に実行し、1 つでも終了コードが 0 でなければ、その ID は不合格になる。シェルを通さず、プロセスを直接起動する。
- `host = "wsl"` の場合は、`wsl.exe --cd <cwd の絶対パス> <引数…>` として起動する。
- `needs` に書いた ID は、先に実行する。同じ呼び出しの中で実行済みのものは、もう一度は実行しない。
- `timeout` は ID ごとに上書きできる。期限を超えたら、子プロセスのツリーごと止めて、その ID を不合格にする。
- 引数の中のプレースホルダー：
  - `{root}`：今のチェックアウト（worktree を含む）のルート
  - `{gameDir}`：元のチェックアウトの `target/harness/instance` の絶対パス。元のチェックアウトは `git rev-parse --git-common-dir` から求める。worktree の中でも、元のチェックアウトのゲームのコピーを指す。
  - `{<名前>}`：`params` に書いた引数（設計 4）
- `[groups]` の名前も、ID と同じように指定できる。中の ID は、書いた順に実行する。
- 今の `tasks/COMMANDS.md` の ID は、すべて同じ内容で移す。
  - `doc-links`、`core-test`、`core-lint`、`core-dll`、`studio-test`、`studio-lint`、`desktop-test`、`web-test`、`web-harness`、`cs-build`、`interop`、`device`
  - `core-lint` と `studio-lint` は、それぞれ fmt と clippy の 2 つのコマンドにする。
  - `cs-build` の BeatSaberDir は `-p:BeatSaberDir={gameDir}` にする。
- 新しい ID を足す：
  - `ai-test`：`cargo test --locked --manifest-path tools/ai/Cargo.toml`
  - `ai-lint`：fmt と clippy（`-D warnings`）を `studio-lint` と同じ形で
- `full` は、今の順のあとに `ai-test`、`ai-lint` を加えたものとする。
- `npm ci` は ID にしない。`tasks/COMMANDS.md` に書いた条件のときに、人かセッションが実行する。

### 3. 差分の検査

`--base <コミット>` を付けたときに、ID の実行より先に行う。比較の対象は `<コミット>` と作業ツリーとの差分で、未追跡のファイル（ignore されていないもの）も含める。未追跡のファイルの各行は、追加された行として扱う。

| 規則 | 不合格になる条件 | 除外するオプション |
| --- | --- | --- |
| `scope` | 変更されたパスが、どの `--scope <glob>` にも合わない（`--scope` がなければ検査しない） | — |
| `test-change` | テストファイルの削除、またはテストファイルから行が削除されている。テストファイルとは、パスに `tests` という段があるか、ファイル名に `.test.` を含むもの | `--allow-test-change <glob>` |
| `assert-removed` | テストファイル以外の `.rs` から、`assert` を含む行が削除されている | `--allow-test-change <glob>` |
| `test-skip` | `.rs`・`.cs`・`.ts`・`.mjs`・`.js` の追加行に、`#[ignore`、`.skip(`、`.only(`、`[Ignore`、`Skip =` のどれかがある | — |
| `deps` | `Cargo.toml`、`Cargo.lock`、`package.json`、`package-lock.json`、`*.csproj`、`Directory.Build.props` の変更 | `--allow-deps <glob>` |
| `top-level` | リポジトリのルート直下にファイルが追加されている | — |
| `marker` | `.md` 以外のファイルの追加行に、`TODO` か `FIXME` がある | — |
| `bom` | 変更・追加されたファイルが UTF-8 の BOM で始まり、基点ではそうでなかった | — |

- glob は `/` 区切りで、リポジトリのルートからの相対パスに合わせる。オプションは繰り返して指定できる。
- バイナリファイルは、`deps`・`scope`・`top-level` だけを検査する。
- 違反ごとに、規則・パス・行番号（追加行は新しい側、削除行は古い側）・その行の文字列（先頭 200 字）を記録する。

### 4. 実機（`device`）

- `device` は `params = ["input", "requirePixels"]` を持つ。値は `--param input=<パス> --param requirePixels=<部品,…>` で渡す。
  - 必須の値が欠けていたら、使い方の誤りにする。
  - `requirePixels` は省略できる。省略したときは `-RequirePixels` を渡さない。
- 起動するのは `tools/TestHarness/Run.ps1`（`-BeatSaberDir {gameDir} -InputPath <input> -RequirePixels <部品…>`）で、終了コードで判定する。
  - `requirePixels` の部品は、`^(blade|grip)\.[A-Za-z0-9_-]+$` に合うものだけを受け付ける。
  - 複数の部品が `Run.ps1` の `string[]` の 1 要素ずつとして届くようにする。`powershell -File` では、`a,b` が 1 要素になる点に注意する。渡し方は実装に委ねる。
- `lock = "device"` を持つ ID は、元のチェックアウトの `target/ai/device.lock` を排他的に作ってから実行し、終了後に消す。
  - ロックファイルには PID を書く。
  - ロックファイルがすでにあり、その PID のプロセスが生きていれば、待たずに不合格にする（規則名は `lock`）。生きていなければ取り直す。

### 5. 出力

- 成果物は、元のチェックアウトの `target/ai/runs/<runId>/` に置く。`runId` は呼び出しごとに一意にする。形式は実装に委ねる。
  - `logs/<ID>.log`：その ID の標準出力と標準エラー出力
  - `result.json`
  - 最後に `done.json`：成果物の一覧。一時ファイルに書いてから名前を変え、アトミックに公開する
- `result.json` の形：

```json
{
  "runId": "...",
  "ok": false,
  "root": "<今のチェックアウトの絶対パス>",
  "diff": { "base": "<コミット>", "ok": false, "violations": [{ "rule": "deps", "path": "Cargo.toml", "line": null, "text": null }] },
  "commands": [{ "id": "core-test", "ok": true, "exitCode": 0, "timedOut": false, "durationMs": 12345, "log": "logs/core-test.log" }]
}
```

- `diff` は、`--base` がなければ `null` にする。
- 標準出力には短い要約を出す：ID ごとの合否と所要時間、違反（最大 20 件と残りの件数）、`result.json` のパス。
- 終了コード：
  - `0`：すべて合格
  - `1`：どれかが不合格（違反、コマンドの失敗、タイムアウト、ロック）
  - `2`：使い方や定義の誤り（未知の ID、TOML の誤り、必須の値の欠落）
- 1 つが不合格になっても、残りの ID は実行し続ける。`--fail-fast` を付けたときだけ、そこで止める。

## インターフェース

- 新しい CLI：`ai verify [ID|グループ…] [--base <コミット>] [--scope <glob>]… [--allow-test-change <glob>]… [--allow-deps <glob>]… [--param <名前>=<値>]… [--fail-fast]`
- 新しいファイル形式：`tasks/commands.toml`（設計 2）、`result.json` と `done.json`（設計 5）
- ID も `--base` もなければ、使い方の誤りにする。

## 関連ファイル

| パス | 読む理由・変える内容 |
| --- | --- |
| `tasks/COMMANDS.md` | 移す ID と、その中身。表のコマンドを `commands.toml` への参照と `ai verify` の使い方に書き換える |
| `tools/Studio/Cargo.toml` | 独立したクレートの書き方と、依存の版の参考 |
| `.cargo/config.toml` | ビルド出力がルートの `target/` に出ること |
| `tools/TestHarness/Run.ps1` | `device` の引数と終了コード |
| `tools/CheckDocLinks.ps1` | `doc-links` の起動のしかた |
| `README.md` | 「開発・検証・ビルド補助ツール」の表に `ai` を加える |

## 変更範囲

- 変更してよい：`tasks/COMMANDS.md`、`README.md`
- 新規作成してよい：
  - `tools/ai/Cargo.toml`、`tools/ai/Cargo.lock`
  - `tools/ai/src/` 以下
  - `tools/ai/tests/` 以下
  - `tasks/commands.toml`

## 削除・一本化の対象

- `tasks/COMMANDS.md` の各表にある、コマンドの文字列と `full` の構成。中身は `tasks/commands.toml` だけに置く。COMMANDS.md には、ID ごとの 1 行の説明と、実行のしかた（`ai verify <ID>`）を残す。

## 触らないもの

- `src/`、`mod/`、`tools/Studio/`、`tools/TestHarness/`、ルートの `Cargo.toml`・`Cargo.lock`
- `tasks/roles/`、`tasks/templates/`、`AGENTS.md`（運用の入れ替えは後のタスクで行う）
- `tasks/COMMANDS.md` の次の節：「PowerShell 5.1 の引数の注意」「実行環境の準備」、実機の常駐セッションの手順（`Start.ps1`・`RunCase.ps1`・`Stop.ps1`）

## 許可事項（書かれていないものは禁止）

- 公開インターフェースの変更：なし（`ai` は新規の内部ツール）
- 依存の追加：`tools/ai` に限り、次のものを許可する。
  - `serde`（`derive`）、`serde_json`、`toml`、`globset`
  - 開発用の依存として `tempfile`
  - ほかは禁止する。Windows の API は `taskkill` や `tasklist` などの標準のコマンドで代用する。
- データの削除：なし
- テストの変更（削除・期待値の変更）：なし（既存のテストには触らない）

## 制約

- 外部のネットワークを使うのは、`tools/ai` の依存を初めて取得するときだけにする。
- `ai verify` は、リポジトリの中のファイルを書き換えない。書き込み先は `target/ai/` 以下だけにする。

## 受け入れ条件

| # | 条件 | 検証方法 |
| --- | --- | --- |
| A1 | `tools/ai` のテストと lint が通る | `ai-test`、`ai-lint` |
| A2 | `ai verify full` が終了コード 0 で終わる。`result.json` と `done.json` が設計 5 の形で出る | `ai verify full` を実行し、成果物を確かめる |
| A3 | 今の COMMANDS.md の全 ID が、同じ中身で `commands.toml` にある | 基点の `tasks/COMMANDS.md` との対照 |
| A4 | 差分の検査の 8 規則それぞれについて、違反を検出するテストと、除外オプションで通るテストがある。除外オプションがない規則は、検出のテストだけでよい | `ai-test`（テスト名に規則名を含める） |
| A5 | タイムアウトで子プロセスのツリーが止まり、`timedOut: true` で不合格になる | `ai-test` |
| A6 | 失敗した ID があると終了コード 1、未知の ID は 2 になる。後続の ID は実行され、`--fail-fast` のときは止まる | `ai-test` |
| A7 | worktree の中で `{gameDir}` が元のチェックアウトのパスに、`{root}` が worktree に解決される | `ai-test`（一時フォルダーの Git リポジトリと worktree で検査する） |
| A8 | `device` のロックが、生きている PID なら不合格、死んだ PID なら取り直しになる | `ai-test` |
| A9 | 実機で、2 つの部品の `requirePixels` を付けた `device` が合格する | `ai verify device --param input=examples/blade-and-grip.scriptsaber --param requirePixels=blade.body,grip.body` |
| A10 | T006 の実装の差分（指示書のコミット `8afefab` より後。受け入れ・補正による `tasks/HANDOFF.md` の更新を含む）に、範囲と依存の指定を付けた差分の検査が合格する | `ai verify --base 8afefab --scope "tools/ai/**" --scope tasks/commands.toml --scope tasks/COMMANDS.md --scope README.md --scope "tasks/active/T006-ai-verify/**" --scope tasks/HANDOFF.md --allow-deps "tools/ai/**"` |
| A11 | 文書のリンクが切れていない | `doc-links` |

## 検証レベル

- 最終確認：`ai verify full` ＋ `device`
- 実機（`device`）：A9 の引数

## 実装ルール（このタスク固有）

- 最終確認と各ステップの完了条件は、S1 以降は `ai verify <ID>` で実行する。S1 より前は、今の COMMANDS.md のコマンドで実行する。
