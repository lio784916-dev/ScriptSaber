# 検証コマンド

SPEC と PLAN はこの ID で検証を指定する。特記がなければ、リポジトリのルートから Windows の PowerShell で実行する。各コマンドは終了コード 0 で合格とする。ここにないコマンドが必要なら、SPEC にコマンドそのものを書く。

## PowerShell 5.1 の引数の注意

Windows PowerShell 5.1 からネイティブコマンド（`git`、`wsl.exe` など）へ `"` を含む引数を渡すと、`"` が落ちる。たとえば `git grep -E '"start":[1-9]'` は、意図と違うパターンで検索する。

- `"` を含む引数を使うコマンドは、次のどちらかで実行する。
  - Git Bash で実行する。
  - PowerShell の `Select-String` などのコマンドレットで書き換える。
- `powershell -NoProfile -Command "..."` で包まない。バッククォートや `$` も解釈され、引数が変わる。

## Rust コア（`scriptsaber-core`）

| ID | コマンド |
| --- | --- |
| `core-test` | `cargo test --offline --locked` |
| `core-lint` | `cargo fmt --all -- --check` と `cargo clippy --offline --locked --all-targets -- -D warnings` |
| `core-dll` | `cargo build --offline --locked --release --target x86_64-pc-windows-msvc` |

テストを絞るときは `cargo test --offline --locked --test trails` や `cargo test --offline --locked <名前の一部>` を使う。

## Studio（`tools/Studio`）

| ID | コマンド |
| --- | --- |
| `studio-test` | `cargo test --locked --manifest-path tools/Studio/Cargo.toml --target-dir target` |
| `studio-lint` | `cargo fmt --all --manifest-path tools/Studio/Cargo.toml -- --check` と `cargo clippy --locked --manifest-path tools/Studio/Cargo.toml --all-targets -- -D warnings` |
| `desktop-test` | `cargo test --locked --target x86_64-pc-windows-msvc --manifest-path tools/Studio/desktop/Cargo.toml` |

## Studio Web（リポジトリのルートから WSL で実行）

`web-test` と `web-harness` は、常に WSL（Ubuntu）で実行する。理由は次の 2 つ。

- Windows の Rust には `wasm32-unknown-unknown` がない。
- `tools/Studio/web/node_modules/` は WSL（Linux）向けに入っている。

Windows 側では、`tools/Studio/web` で `npm ci` も `npm run` も実行しない。起動はリポジトリのルートの PowerShell から行い、`wsl.exe --cd "$PWD\tools\Studio\web" bash -lc '<コマンド>'` の形にする。

- `bash -lc`（ログインシェル）を使う。`~/.cargo/env` が読み込まれ、`cargo` が PATH に入る。`bash -c` では入らず、`build:wasm` が失敗する。
- 作業ディレクトリは `--cd` で渡す。`'<コマンド>'` の中に `"` を入れずに済み、[PowerShell 5.1 の引数の注意](#powershell-51-の引数の注意)に触れない。

| ID | コマンド |
| --- | --- |
| `web-test` | `wsl.exe --cd "$PWD\tools\Studio\web" bash -lc 'npm run typecheck && npm test && npm run build'` |
| `web-harness` | `wsl.exe --cd "$PWD\tools\Studio\web" bash -lc 'npm run harness'`（`web-test` の後に実行する。`npm run build` の `dist/` を使う。実ブラウザー。成果物は `target/web-harness/runs/<runId>/`） |

- `node_modules/` がない場合や `package-lock.json` が変わった場合だけ、先に `wsl.exe --cd "$PWD\tools\Studio\web" bash -lc 'npm ci'` を実行する。

## C#（PC Mod・TestHarness・InteropSmoke）

| ID | コマンド |
| --- | --- |
| `cs-build` | `dotnet build ScriptSaber.sln -c Release "-p:BeatSaberDir=$PWD\target\harness\instance"` |
| `interop` | `core-dll` の後に `dotnet run --project tests/InteropSmoke/InteropSmoke.csproj --configuration Release` |

## 実機（Beat Saber FPFC、`device`）

検証用のゲームのコピーは `target/harness/instance`（Git 管理外）にある。手順と引数の詳細は [docs/test-harness.md](../docs/test-harness.md) を参照。AGENTS.md の「PC 版の実機検証」に従う。

```powershell
# 単発：ビルド・配置・起動・1 ケース・終了
& .\tools\TestHarness\Run.ps1 -BeatSaberDir .\target\harness\instance -InputPath <入力.scriptsaber> <期待値の引数>

# 常駐：同じプロセスで複数ケース（入力だけを差し替える）
$session = & .\tools\TestHarness\Start.ps1 -BeatSaberDir .\target\harness\instance | ConvertFrom-Json
& .\tools\TestHarness\RunCase.ps1 -SessionId $session.sessionId -InputPath <入力> <期待値の引数>
& .\tools\TestHarness\Stop.ps1 -SessionId $session.sessionId
```

- 実行前に、ゲームが起動していないことを確認する。DLL を変えたら `Stop.ps1` で終了を確かめてから起動し直す（`Run.ps1 -RestartSessionId` でもよい）。
- 判定は出力 JSON の `ok` と `exitCode` で行う。PNG は、定量判定に合格したケースの `runId` のものだけを開く。
- 一時的な入力ファイルは `target/harness/` 以下に置く。
- 終了時は、自分が起動したセッションを必ず `Stop.ps1` で止める。

## 文書

| ID | コマンド |
| --- | --- |
| `doc-links` | `powershell -NoProfile -File tools/CheckDocLinks.ps1` |

リポジトリ内の Markdown のリンク先とアンカーを検査する。`tasks/done/` と `tasks/example/` は対象外。

## 全体確認

`full` は次の順にすべて実行する：`doc-links`、`core-test`、`core-lint`、`studio-test`、`studio-lint`、`web-test`、`cs-build`、`interop`。`desktop-test`、`web-harness`、`device` は SPEC の「検証レベル」で指定されたときだけ加える。
