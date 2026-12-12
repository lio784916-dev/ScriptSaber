# 検証コマンド

特記がなければ、リポジトリのルートから Windows の PowerShell で実行する。各コマンドは終了コード 0 で合格とする。

## PowerShell 5.1 の引数の注意

Windows PowerShell 5.1 からネイティブコマンド（`git`、`wsl.exe` など）へ `"` を含む引数を渡すと、`"` が落ちる。たとえば `git grep -E '"start":[1-9]'` は、意図と違うパターンで検索する。

- `"` を含む引数を使うコマンドは、次のどちらかで実行する。
  - Git Bash で実行する。
  - PowerShell の `Select-String` などのコマンドレットで書き換える。
- `powershell -NoProfile -Command "..."` で包まない。バッククォートや `$` も解釈され、引数が変わる。

## Web の準備

Web のビルドは Node.js 20 以降と `wasm32-unknown-unknown` を追加済みの Rust を使う。リポジトリの開発環境では WSL の Ubuntu で実行する。ブラウザー検証には Chromium の OS 依存パッケージを事前に用意する。[ビルドと Chromium の準備](../hosts/web/README.md#chromium-での検証)

ブラウザーテスト用の `node_modules` が欠けているかロックファイルが変わった場合は、WSL で `npm ci --prefix hosts/web/tests` を実行する。Chromium の実行ファイルが欠けているか Playwright が更新された場合は、同じ環境で `npm exec --prefix hosts/web/tests -- playwright install chromium` を実行する。OS パッケージの追加は環境を準備する人が行う。

## 配布ファイルを作る

PC Mod の ZIP は Windows PowerShell で `./tools/PackMod.ps1 -BeatSaberDir <検証用ゲームフォルダー>` を実行して作る。Unity Editor でシェーダーを生成し、共通 DLL と Mod を Release ビルドする。出力名は `ScriptSaber-<version>-BeatSaber-<gameVersion>-win-x64.zip` で、ゲームフォルダー直下に展開できる。

Windows 版は `target/desktop/` の `ScriptSaber.exe` と `scriptsaber.dll` を同じフォルダーに収めて `ScriptSaber-<version>-Desktop-win-x64.zip` としてまとめる。Web 版は `target/web/dist/` を静的サイトとして配信する。公開時は `hosts/web/releases.json` のタグ・ファイル名と GitHub Releases のアセット名を一致させ、対象版で動作を確認した成果物を承認後に GitHub Releases（通常 Release）と Pages へ公開する。Pages のトップページと導入ガイド（`guide.html`）から直ダウンロード URL で配布し、対応ゲーム版別 Mod と Windows 版のダウンロード数は GitHub Releases 側で集計する。[Windows のビルド](../hosts/desktop/README.md#ビルドと起動) · [Pages の公開確認](../hosts/web/README.md#github-pages-で公開する)

## Rust ワークスペース

ローカルと CI で使う Rust のバージョン、コンポーネント、Wasm ターゲットは `rust-toolchain.toml` で固定する。リポジトリのルートで `rustup toolchain install --no-self-update` を実行すると、この設定に従って導入できる。

| ID | コマンド |
| --- | --- |
| `rust-test` | `cargo test --workspace --offline --locked` |
| `rust-lint` | `cargo fmt --all --check` と `cargo clippy --workspace --offline --locked --all-targets -- -D warnings` |
| `app-dll` | `cargo build --offline --locked --release --target x86_64-pc-windows-msvc -p scriptsaber` |

対象を絞るには `cargo test --offline --locked -p scriptsaber-lang --test trails` 、`cargo test --offline --locked -p scriptsaber-analysis --test author_completion`、`cargo test --offline --locked -p scriptsaber-authoring --test swing`、`cargo test --offline --locked -p scriptsaber-app <名前の一部>` を使う。

### ABI 宣言の生成と検査

`cargo test --offline --locked -p scriptsaber-abi` は C・C#・JS の生成結果と追跡済みファイルを照合する。同じ検査をワークスペーステストと CI でも実行する。ABI を編集したときは、Windows PowerShell から次の手順で再生成する。

```powershell
$env:SCRIPTSABER_ABI_BLESS = '1'
try { cargo test --offline --locked -p scriptsaber-abi }
finally { Remove-Item Env:SCRIPTSABER_ABI_BLESS }
```

POSIX シェルでは `SCRIPTSABER_ABI_BLESS=1 cargo test --offline --locked -p scriptsaber-abi` を使う。再生成後に環境変数なしでテストを実行する。

## Rust CI と精読予算

GitHub Actions は全ブランチへの push と pull request で、ロック済み依存の取得、Rust の整形・Clippy（警告はエラー）・オフラインテスト、`scriptsaber` の WASM リリースビルド、文書リンク、精読予算を検査し、別ジョブで Web の静的ビルドと Chromium 試験を実行する。

`./tools/ReadBudget.ps1` は改行を LF として数え、単位ごとに本体、テスト合計、最大テストファイルのパスとバイト数を表示する。本体は 200,000 バイト以内で、160,000 バイト以上は `warn`、理由付きの例外は 300,000 バイト以内で標準上限を超えると `exception` になる。テストは `src/` 内の `tests.rs` と `tests/` 配下を含めて 1 ファイル 30,000 バイト以内とする。T-137 までの分割待ちは計測値を暫定上限とし、標準上限を超えて暫定上限以内なら `ratchet` と表示する。上限を超えると `over` になり、CI と同じ `./tools/ReadBudget.ps1 -Strict` では終了コード 1 を返す。`-Strict` を省略すると終了コード 0 で計測結果を確認できる。[精読予算の方針](development-roadmap.md#開発中に守る設計方針)

## デスクトップ（`hosts/desktop`）

`powershell -NoProfile -ExecutionPolicy Bypass -File hosts/desktop/Build.ps1` で `target/desktop/ScriptSaber.exe` と `scriptsaber.dll` をビルドする。ウィンドウのライブ操作と、オフスクリーン GPU 描画による PNG・JSON の出力を同じ exe で検証できる。[起動・操作と検証例](../hosts/desktop/README.md)

## Web（`hosts/web`）

WSL のシェルでリポジトリのルートから実行する。Windows PowerShell からは `wsl.exe --cd "$PWD" bash -lc '<コマンド>'` で起動する。

| ID | コマンド |
| --- | --- |
| `web-build` | `node hosts/web/build.mjs --offline` |
| `web-harness` | `node hosts/web/tests/run.mjs`（`web-build` の後に実行） |

`web-harness` は Chromium で静的成果物を配信サブパスから読み込み、描画と操作を計測する。JSON と PNG は `target/web/runs/<runId>/` に出る。[実ブラウザー検証](../hosts/web/README.md#chromium-での検証)

## C#（PC Mod・TestHarness・InteropSmoke）

ビルド参照用の Beat Saber 1.40.8 には BSIPA 4.3.6 と BSML 1.12.5 を導入しておく。

| ID | コマンド |
| --- | --- |
| `cs-build` | `dotnet build ScriptSaber.sln -c Release -m:1 --disable-build-servers "-p:BeatSaberDir=$PWD\target\harness\instance"` |
| `interop` | `app-dll` の後に `dotnet run --project mod/InteropSmoke/InteropSmoke.csproj --configuration Release --no-build` |

Windows のサンドボックス環境（AppContainer・制限トークン）では、MSBuild 並列ワーカーノード（`MSBuild<pid>`）と Roslyn 共有コンパイラサーバー（`VBCSCompiler`）の名前付きパイプ接続が `Access to the path is denied` で拒否され、既定の並列ビルドが 0 エラーのまま終了コード 1（`MSB5021`）で取り消される。`-m:1 --disable-build-servers`（および `Directory.Build.props` の既定 `UseSharedCompilation=false`）により単一プロセスで安定してビルドでき、サーバープロセスも残留しない。`%AppData%\NuGet\NuGet.Config` を読めないサンドボックス内で `project.assets.json` が生成済みの場合は、`cs-build` に `--no-restore` を付ける。

## 実機（Beat Saber FPFC、`device`）

検証用のゲームのコピーは `target/harness/instance`（Git 管理外）にある。手順と引数の詳細は [実機検証の手順](test-harness.md) を参照。原則と VR プレイ保護は [AGENTS.md](../AGENTS.md#pc-版の実機検証と-vr-プレイ保護) に従う。

```powershell
# 単発：ビルド・配置・起動・1 ケース・終了
& .\tools\TestHarness\Run.ps1 -BeatSaberDir .\target\harness\instance -InputPath <入力.scriptsaber> -RequirePixels <blade.名前,grip.名前>

# 常駐：同じプロセスで複数ケース（入力だけを差し替える）
$session = & .\tools\TestHarness\Start.ps1 -BeatSaberDir .\target\harness\instance | ConvertFrom-Json
& .\tools\TestHarness\RunCase.ps1 -SessionId $session.sessionId -InputPath <入力> -RequirePixels <blade.名前,grip.名前>
& .\tools\TestHarness\Stop.ps1 -SessionId $session.sessionId
```

- 期待値は入力 DSL からコアが導く。CLI の期待値の引数は `-RequirePixels` だけである。画素の採取を必須にする部品を `blade.<名前>` か `grip.<名前>` の形で列挙する（省略時は空）。
- 3 ペイン・Solo クイックタブ・Mod の切替・派生版の保存と復元は同じ入力で `-MenuCheck Save`、`Restore`、`Hide`、`Reset` の順に実行する。[ゲーム内の選択と調整値の復元](test-harness.md#ゲーム内の選択と調整値の復元)
- 曲中イベントには専用の単発ケース `-EventCheck Cuts` と `-EventCheck FullCombo -CaseTimeoutSeconds 140` を使う。[通常ソロの曲中イベント](test-harness.md#通常ソロの曲中イベント)

- 実行前に、ゲームが起動していないことを確認する。DLL を変えたら `Stop.ps1` で終了を確かめてから起動し直す（`Run.ps1 -RestartSessionId` でもよい）。
- 判定は出力 JSON の `ok` と `exitCode` で行う。PNG は、定量判定に合格したケースの `runId` のものだけを開く。
- 終了コード 3 は、人が VR で遊んでいる（SteamVR 起動中）ための中断で、失敗ではない。再試行せず、[AGENTS.md](../AGENTS.md#pc-版の実機検証と-vr-プレイ保護) と [VR プレイ中は起動しない](test-harness.md#vr-プレイ中は起動しない) に従って即座に止まり、再開できる状況を残す。
- 一時的な入力ファイルは `target/harness/` 以下に置く。
- 終了時は、自分が起動したセッションを必ず `Stop.ps1` で止める。

## 文書・概観

| ID | コマンド |
| --- | --- |
| `doc-links` | `powershell -NoProfile -File tools/CheckDocLinks.ps1` |
| `repo-overview` | `powershell -NoProfile -File tools/RepoOverview.ps1 -NoDocs` |

`doc-links` は作業ツリーにある追跡済み Markdown と、無視設定の対象外の未追跡 Markdown のリンク先・アンカーを検査する。`repo-overview` は実装本体を除いたツリー・依存・公開 API・FFI 境界・テスト一覧を `target/repo-overview/` に出力する（外部レビュー用に文書一式も含めて別フォルダーへ出すときは `-OutDir <パス>` を `-NoDocs` なしで指定する）。

## 全体確認

`full` では `doc-links`、`rust-test`、`rust-lint`、`web-build`、`web-harness`、`app-dll`、`cs-build`、`interop` を順に実行する。対象変更に応じてデスクトップのライブ・バッチ検証と `device` を加える。
