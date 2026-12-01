# 検証コマンド

SPEC と PLAN はこの ID で検証を指定する。コマンドの定義は [commands.toml](commands.toml) にだけ置き、このファイルには ID の説明と実行のしかたを書く。

## 実行のしかた

リポジトリのルートで実行する。

```powershell
cargo run --release --locked --manifest-path tools/ai/Cargo.toml -- verify <ID|グループ> [<ID|グループ>...]
```

- リリース版で起動する。`ai-test` がデバッグ版をビルドするとき、実行中の `ai.exe` と衝突しないようにするため。
- 一度ビルドすれば、`target/release/ai.exe verify <ID>` でも実行できる。ビルドは `cargo build --release --locked --manifest-path tools/ai/Cargo.toml` で行う。
- `device` は `target/release/ai.exe` から起動する。`cargo run` で起動すると、`cargo run` が PATH に rustup の toolchain の bin を足し、`Run.ps1` の `Get-Command cargo.exe` が 2 件になってビルドに失敗する。
- ID もグループもない呼び出しは、使い方の誤りになる。
- 成果物は元のチェックアウトの `target/ai/runs/<runId>/` に出る。`result.json` に ID ごとの合否と所要時間、`logs/<ID>.log` にその ID の出力、`done.json` に成果物の一覧がある。
- 終了コードは `0`（すべて合格）、`1`（どれかが不合格）、`2`（使い方か定義の誤り）のどれか。
- 1 つが不合格になっても残りの ID は実行する。`--fail-fast` を付けたときだけ、そこで止める。
- `params` を持つ ID には `--param <名前>=<値>` で値を渡す。必須の値が欠けていると、使い方の誤りになる。

## コマンド

| ID | 説明 |
| --- | --- |
| `doc-links` | リポジトリ内の Markdown のリンク先とアンカーを検査する。`tasks/done/` と `tasks/example/` は対象外。 |
| `core-test` | `scriptsaber-core` のテスト。 |
| `core-lint` | `scriptsaber-core` の fmt と clippy（`-D warnings`）。 |
| `core-dll` | Windows 向け `scriptsaber-core` のリリースビルド。 |
| `studio-test` | Studio のテスト。 |
| `studio-lint` | Studio の fmt と clippy（`-D warnings`）。 |
| `desktop-test` | Studio の Windows ローカル版のテスト。 |
| `web-test` | Studio Web の型検査・テスト・ビルド。 |
| `web-harness` | Studio Web の本番用ビルドを実ブラウザーで検証する（`web-test` の後）。成果物は `target/web-harness/runs/<runId>/`。 |
| `cs-build` | PC Mod・TestHarness・InteropSmoke のビルド。 |
| `interop` | ネイティブ DLL と C# の接続の検証（`core-dll` の後）。 |
| `device` | 実機の Beat Saber を FPFC で起動し、1 ケースを計測する。 |
| `ai-test` | `tools/ai` のテスト。 |
| `ai-lint` | `tools/ai` の fmt と clippy（`-D warnings`）。 |

`full` は、`doc-links`、`core-test`、`core-lint`、`studio-test`、`studio-lint`、`web-test`、`cs-build`、`interop`、`ai-test`、`ai-lint` をこの順に実行する。

`desktop-test`、`web-harness`、`device` は `full` に含めない。SPEC の「検証レベル」で指定されたときだけ、`full` と並べて実行する。

## 差分の検査

`--base <コミット>` を付けると、コマンドの実行前に `<コミット>` と作業ツリーの差分を検査する。未追跡のファイル（ignore されていないもの）も、追加されたファイルとして対象になる。

```powershell
cargo run --release --locked --manifest-path tools/ai/Cargo.toml -- verify --base 7ede7e9 --scope "tools/ai/**" --scope tasks/commands.toml --allow-deps "tools/ai/**"
```

| 規則 | 不合格になる条件 | 除外するオプション |
| --- | --- | --- |
| `scope` | 変更されたパスが、どの `--scope` にも合わない（`--scope` がなければ検査しない） | — |
| `test-change` | テストファイルの削除、またはテストファイルから行が削除されている。テストファイルとは、パスに `tests` という段があるか、ファイル名に `.test.` を含むもの | `--allow-test-change` |
| `assert-removed` | テストファイル以外の `.rs` から、`assert` を含む行が削除されている | `--allow-test-change` |
| `test-skip` | `.rs`・`.cs`・`.ts`・`.mjs`・`.js` の追加行に、`#[ignore`、`.skip(`、`.only(`、`[Ignore`、`Skip =` のどれかがある | — |
| `deps` | `Cargo.toml`、`Cargo.lock`、`package.json`、`package-lock.json`、`*.csproj`、`Directory.Build.props` の変更 | `--allow-deps` |
| `top-level` | リポジトリのルート直下にファイルが追加されている | — |
| `marker` | `.md` 以外のファイルの追加行に、`TODO` か `FIXME` がある | — |
| `bom` | 変更・追加されたファイルが UTF-8 の BOM で始まり、基点ではそうでなかった | — |

- glob は `/` 区切りで、リポジトリのルートからの相対パスに合わせる。オプションは繰り返して指定できる。
- バイナリファイルは、`scope`・`deps`・`top-level` だけを検査する。
- 違反は `result.json` の `diff` に、規則・パス・行番号・その行の文字列（先頭 200 字）で入る。標準出力には最大 20 件と、残りの件数を出す。
- `--base` だけを付けた呼び出しは、コマンドを実行せずに差分だけを検査する。

## PowerShell 5.1 の引数の注意

Windows PowerShell 5.1 からネイティブコマンド（`git`、`wsl.exe` など）へ `"` を含む引数を渡すと、`"` が落ちる。たとえば `git grep -E '"start":[1-9]'` は、意図と違うパターンで検索する。

- `"` を含む引数を使うコマンドは、次のどちらかで実行する。
  - Git Bash で実行する。
  - PowerShell の `Select-String` などのコマンドレットで書き換える。
- `powershell -NoProfile -Command "..."` で包まない。バッククォートや `$` も解釈され、引数が変わる。

`commands.toml` はコマンドを引数の配列で持つため、この問題を避けられる。

## 実行環境の準備

この節は、実装セッションと受け入れセッションの両方が従う。環境の変更は、ここで許したものだけにしてよい。

### 人が事前に用意するもの

実装・受け入れセッションは入れない。

- WSL の Ubuntu
- WSL の Node.js（`tools/Studio/web/package.json` の `engines` を満たす版）と npm
- WSL の Rust と `wasm32-unknown-unknown` ターゲット（`rustup target add wasm32-unknown-unknown`）
- Playwright の Chromium が使う WSL の OS パッケージ（`node_modules/.bin/playwright install-deps chromium`）
  - 内部で `sudo apt-get` を使い、パスワードを求める。そのため、人のいないセッションでは実行できない。
- Windows の Rust（`x86_64-pc-windows-msvc`）、.NET SDK、Git Bash

一般的な導入手順は [Studio Web の準備とビルド](../docs/studio-web.md#準備とビルド) にある。COMMANDS.md には書き写さない。

### 実装・受け入れセッションが実行してよいもの

これ以外の環境の変更は禁止する。

- `npm ci`：[Studio Web](#studio-web) の条件を満たすときに限り、WSL で実行する。
- `node_modules/.bin/playwright install chromium`：WSL で実行する。`sudo` は使わない。対象は次の 2 つの場合に限る。
  - `web-harness` が Chromium の実行ファイルの欠落で起動に失敗した場合
  - Playwright のバージョンが変わった場合

実行したら記録する。実装セッションは DECISIONS に、受け入れセッションは ACCEPT に、コマンドと理由を書く。

### 禁止するもの

- `rustup target add`、`rustup toolchain install`
- `apt-get` など OS パッケージの導入
- `sudo` を使うコマンド
- `npm install`、グローバルなパッケージの導入

### 前提が欠けているとき

- 実装セッションは BLOCKED に記録して終了する。前提に依存しないステップがあれば、先に進める。
- 受け入れセッションは、差し戻しとして記録する。
- どちらも、欠けている前提と、人が実行すべきコマンドを書く。

## Studio Web

`web-test` と `web-harness` は、常に WSL（Ubuntu）で実行する。理由は次の 2 つ。

- Windows の Rust には `wasm32-unknown-unknown` がない。
- `tools/Studio/web/node_modules/` は WSL（Linux）向けに入っている。

`commands.toml` の `host = "wsl"` は、その ID を `wsl.exe --cd <cwd> <引数…>` として起動する。`bash -lc`（ログインシェル）を使うのは、`~/.cargo/env` が読み込まれて `cargo` が PATH に入るようにするためである。

`node_modules/` がない場合や `package-lock.json` が変わった場合だけ、先に WSL で `npm ci` を実行する。`npm ci` は ID にしない。

## C#（PC Mod・TestHarness・InteropSmoke）

`cs-build` は、検証用のゲームのコピーを `BeatSaberDir` に渡す。`ai verify` は、元のチェックアウトの `target/harness/instance` を `{gameDir}` として渡す。

## 実機（Beat Saber FPFC、`device`）

検証用のゲームのコピーは `target/harness/instance`（Git 管理外）にある。手順と引数の詳細は [docs/test-harness.md](../docs/test-harness.md) を参照。AGENTS.md の「PC 版の実機検証」に従う。

```powershell
target\release\ai.exe verify device `
  --param input=examples/blade-and-grip.scriptsaber `
  --param requirePixels=blade.body,grip.body
```

- `input` は必須で、入力の `.scriptsaber` のパスを渡す。
- `requirePixels` は省略できる。画素の採取を必須にする部品を `blade.<名前>` か `grip.<名前>` の形でコンマ区切りにして渡す。
- `device` は元のチェックアウトの `target/ai/device.lock` を使い、同時に 2 つ実行しない。ロックを持っているプロセスが生きていれば、待たずに不合格になる。
- 実行前に、ゲームが起動していないことを確認する。DLL を変えたら `Stop.ps1` で終了を確かめてから起動し直す（`Run.ps1 -RestartSessionId` でもよい）。
- 判定は `result.json` の `ok` と `exitCode` で行う。PNG は、定量判定に合格したケースの `runId` のものだけを開く。
- 一時的な入力ファイルは `target/harness/` 以下に置く。
- 終了時は、自分が起動したセッションを必ず `Stop.ps1` で止める。

同じプロセスで複数ケースを実行するときは、常駐セッションを使う。

```powershell
$session = & .\tools\TestHarness\Start.ps1 -BeatSaberDir .\target\harness\instance | ConvertFrom-Json
& .\tools\TestHarness\RunCase.ps1 -SessionId $session.sessionId -InputPath <入力> -RequirePixels <blade.名前,grip.名前>
& .\tools\TestHarness\Stop.ps1 -SessionId $session.sessionId
```

- 期待値は入力 DSL からコアが導く。`RunCase.ps1` の期待値の引数は `-RequirePixels` だけである。

