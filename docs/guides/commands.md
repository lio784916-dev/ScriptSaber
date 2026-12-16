# 検証コマンド

特記がなければ、リポジトリのルートから Windows の PowerShell で実行する。各コマンドは終了コード 0 で合格とする。

## PowerShell 5.1 の引数の注意

Windows PowerShell 5.1 からネイティブコマンド（`git`、`wsl.exe` など）へ `"` を含む引数を渡すと、`"` が落ちる。たとえば `git grep -E '"start":[1-9]'` は、意図と違うパターンで検索する。

- `"` を含む引数を使うコマンドは、次のどちらかで実行する。
  - Git Bash で実行する。
  - PowerShell の `Select-String` などのコマンドレットで書き換える。
- `powershell -NoProfile -Command "..."` で包まない。バッククォートや `$` も解釈され、引数が変わる。

## Web の準備

Web のビルドは Node.js 20 以降と `wasm32-unknown-unknown` を追加済みの Rust を使う。Windows では、必要なツールを用意した WSL 環境でも実行できる。ブラウザー検証には Chromium の OS 依存パッケージを事前に用意する。[ビルドと Chromium の準備](../../hosts/web/README.md#chromium-での検証)

ブラウザーテスト用の `node_modules` が欠けているかロックファイルが変わった場合は、検証を実行する環境で `npm ci --prefix hosts/web/tests` を実行する。Chromium の実行ファイルが欠けているか Playwright が更新された場合は、同じ環境で `npm exec --prefix hosts/web/tests -- playwright install chromium` を実行する。

## 配布ファイルを作る

Windows PowerShell で `./tools/Release.ps1` を実行する。既定のドライランでは、全対応版の PC Mod と Windows アプリの ZIP を作り、内容と SHA-256 を照合して、チェックサムとリリースノートを `target/release/` に保存する。GitHub には接続せず、公開時のコマンドを表示する。ゲームフォルダーは既定で `target/harness/<ゲーム版>` を使い、版ごとに `-GameDir @{ '1.40.8' = '<検証用ゲームフォルダー>' }` で上書きできる。

公開時は、作業ツリーをクリーンにし、人が `hosts/web/releases.json` の対象版のタグを HEAD に作成して push しておく。認証済みの `gh` が使える環境で `./tools/Release.ps1 -Publish` を実行し、確認プロンプトにタグ名をそのまま入力すると、アセットを添付した通常 Release の Draft が作成される。内容と対象版での動作を確認し、GitHub 上で人が最終公開する。Web 版の Pages 配信は別に行う。[Pages の公開確認](../../hosts/web/README.md#github-pages-で公開する)

各 ZIP のネイティブ DLL は `app-dll` の出力と SHA-256 が一致することを検査する。Windows アプリの ZIP は直下の `ScriptSaber.exe`、`scriptsaber.dll`、`LICENSE`、`OFL-1.1.txt` の4件だけを許可する。

PC Mod の ZIP を単体で作る場合は `./tools/PackMod.ps1 -BeatSaberDir <検証用ゲームフォルダー>` を使う。

## Rust ワークスペース

ローカルと CI で使う Rust のバージョン、コンポーネント、Wasm ターゲットは `rust-toolchain.toml` で固定する。リポジトリのルートで `rustup toolchain install --no-self-update` を実行すると、この設定に従って導入できる。

初回と `Cargo.lock` の依存更新時には、通信できる環境で利用者が `cargo fetch --locked` を実行し、依存をキャッシュする。以下の試験や Desktop・PC Mod のビルドは不足した依存を自動取得しない。

| ID | コマンド |
| --- | --- |
| `rust-test` | `cargo test --workspace --offline --locked` |
| `rust-lint` | `cargo fmt --all --check` と `cargo clippy --workspace --offline --locked --all-targets -- -D warnings` |
| `app-dll` | `cargo build --offline --locked --release --target x86_64-pc-windows-msvc --target-dir target -p scriptsaber` |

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

GitHub Actions は全ブランチへの push と pull request で、ロック済み依存の取得、Rust の整形・Clippy（警告はエラー）・オフラインテスト、`scriptsaber` の WASM リリースビルド、文書リンク、タスクメタデータ（`./tools/Status.ps1 -Check`）、精読予算、版別の接点を検査し、別ジョブで Web の静的ビルドと Chromium 試験を実行する。PR と `main` への push では Windows でも Desktop と DLL をビルドし、ゲーム不要の InteropSmoke を実行する。Web CI と Pages は共通の [検証手順](../../.github/actions/verify-web/action.yml) で配布表・ABI 生成一致・Chromium を照合してから配信対象を確定する。

`./tools/Status.ps1` は `docs/tasks/*.md`・Git 状態・精読予算からプロジェクトの現在地とタスク一覧・次の発番を導出して表示する（`-Check` はタスクのフロントマター・ID 形式・重複を検査し、`-Json` は構造化出力、`-SkipBudget` は精読予算集計を省略する）。

`dotnet msbuild tools/CheckGameSources.proj` はゲーム本体を使わず、PC Mod と TestHarness の `Game/` で全対応版の接点をビルドと同じ規則で選べるか検査する。

`./tools/ReadBudget.ps1` は改行を LF として数え、単位ごとに本体、テスト合計、最大テストファイルのパスとバイト数を表示する。本体は 200,000 バイト以内で、160,000 バイト以上は `warn`、理由付きの例外は 300,000 バイト以内で標準上限を超えると `exception` になる。テストは `src/` 内の `tests.rs` と `tests/` ディレクトリのほか、クレート直下の `tests/` と `benches/` の Rust ファイルを含めて 1 ファイル 30,000 バイト以内とする。上限を超えると `over` になり、CI と同じ `./tools/ReadBudget.ps1 -Strict` では終了コード 1 を返す。`-Strict` を省略すると終了コード 0 で計測結果を確認できる。[精読予算の方針](../../AGENTS.md#変更の単位と精読予算)

生成物の `*.g.cs` と `*.generated.*` は本体とテストの両方から除く。PC Mod は `Sabers/`・`Viewer/`・`Game/` をそれぞれ独立した単位とし、残りを `mod/ScriptSaber` として数える。依存規則への違反は警告し、`-Strict` では終了コード 1 を返す。[PC Mod の構成](pc-mod.md#pc-mod-の構成)

TestHarness はルートと `Execution/`、`Observation/`、`Checks/` 配下の各精読単位を段階別の入口も含めて個別に数える。PC Mod と共通の検査で、許可した単位間の C# 名前空間参照を照合する。TestHarness の未登録フォルダーと配置に合わない名前空間も警告し、`-Strict` では依存違反とともに終了コード 1 の対象とする。[TestHarness の構成](test-harness.md#testharness-の構成)

## デスクトップ（`hosts/desktop`）

`powershell -NoProfile -ExecutionPolicy Bypass -File hosts/desktop/Build.ps1` で `target/desktop/ScriptSaber.exe` と `scriptsaber.dll` をビルドする。ウィンドウのライブ操作と、オフスクリーン GPU 描画による PNG・JSON の出力を同じ exe で検証できる。[起動・操作と検証例](../../hosts/desktop/README.md)

## Web（`hosts/web`）

準備した環境のシェルでリポジトリのルートから実行する。Windows PowerShell から WSL を使う場合は、たとえば `wsl.exe --cd "$PWD" bash -lc '<コマンド>'` で実行できる。

| ID | コマンド |
| --- | --- |
| `web-build` | `node hosts/web/build.mjs --offline` |
| `web-harness` | `node hosts/web/tests/run.mjs`（`web-build` の後に実行） |

`web-harness` は Chromium で静的成果物を配信サブパスから読み込み、描画と操作を計測する。JSON と PNG は `target/web/runs/<runId>/` に出る。[実ブラウザー検証](../../hosts/web/README.md#chromium-での検証)

## C#（PC Mod・TestHarness・InteropSmoke）

[版プロファイル](../../mod/GameVersions.props) の依存条件を満たす BSIPA と BSML を導入し、ゲームフォルダーの絶対パスを `$beatSaberDir` に設定する。`cs-build` は検出したゲーム版の `HarnessStage` を使い、`cs-harness-smoke` は `smoke` を指定する。`smoke` の版で `full` は指定できない。検査段階の選択と検査は TestHarness プロジェクトだけで行う。

| ID | コマンド |
| --- | --- |
| `cs-build` | `dotnet build ScriptSaber.sln -c Release -m:1 --disable-build-servers "-p:BeatSaberDir=$beatSaberDir"` |
| `cs-harness-smoke` | `dotnet build mod/ScriptSaber.TestHarness -c Release -m:1 --disable-build-servers "-p:BeatSaberDir=$beatSaberDir" -p:ScriptSaberHarnessStage=smoke` |
| `mod-inputs` | `app-dll` の後に `dotnet run --project tools/TestHarness/InputChecks -c Release --disable-build-servers "-p:BeatSaberDir=$beatSaberDir"` |
| `interop` | `app-dll` の後に `dotnet run --project mod/InteropSmoke/InteropSmoke.csproj --configuration Release --disable-build-servers` |

`interop` 単独ではゲーム環境は不要。`app-dll` は `CARGO_TARGET_DIR` にかかわらずリポジトリの `target/` を使う。`dotnet run` のビルドで検証用 DLL を毎回コピーするため、`--no-build` は付けない。

Windows のサンドボックス環境（AppContainer・制限トークン）では、MSBuild 並列ワーカーノード（`MSBuild<pid>`）と Roslyn 共有コンパイラサーバー（`VBCSCompiler`）の名前付きパイプ接続が `Access to the path is denied` で拒否され、既定の並列ビルドが 0 エラーのまま終了コード 1（`MSB5021`）で取り消される。`-m:1 --disable-build-servers`（および `Directory.Build.props` の既定 `UseSharedCompilation=false`）により単一プロセスで安定してビルドでき、サーバープロセスも残留しない。`%AppData%\NuGet\NuGet.Config` を読めないサンドボックス内で `project.assets.json` が生成済みの場合は、`cs-build` に `--no-restore` を付ける。

## 実機（Beat Saber FPFC、`device`）

[実機検証の手順](test-harness.md) に沿って検証専用のゲームのコピーを用意し、そのフォルダーのパスを `$harnessDir` に設定して `-BeatSaberDir` に渡す。[実機検証の原則](../../AGENTS.md#pc-版の実機検証と-steamvr)

```powershell
# 全対応版の単発検査
& .\tools\TestHarness\Run.ps1 -BeatSaberDir $harnessDir -Smoke
if ($LASTEXITCODE -ne 0) { return }

# full の版だけで使える単発の描画検査
& .\tools\TestHarness\Run.ps1 -BeatSaberDir $harnessDir -InputPath <入力.scriptsaber> -RequirePixels <blade.名前,grip.名前>
```

- [バンドルと実機テストサービス](test-harness.md#バンドルと実機テストサービス)を使う場合は、`Build.ps1 -BeatSaberDir $harnessDir -BundleDir $bundle` で成果物を作る。管理側が `Service.ps1 -Config $config -QueueDir $queue` を起動したら、別の端末で `& .\tools\TestHarness\Submit.ps1 -QueueDir $queue -BundleDir $bundle -Smoke` を実行する。サービスで保存と復元を検査するときは `-Smoke` を `-MenuCheck Sequence` に替える。
- 常駐による複数ケースの実行は、[同一プロセスでの再読み込み](test-harness.md#同一プロセスでの再読み込み) の中断判定付きの例を使う。
- 期待値は入力 DSL からコアが導く。CLI の期待値の引数は `-RequirePixels` だけである。画素の採取を必須にする部品を `blade.<名前>` か `grip.<名前>` の形で列挙する（省略時は空）。
- 3 ペイン・Solo クイックタブ・Mod の切替・派生版の保存と復元は同じ入力で `-MenuCheck Save`、`Restore`、`Hide`、`Reset` の順に実行する。[ゲーム内の選択と調整値の復元](test-harness.md#ゲーム内の選択と調整値の復元)
- 曲中イベントには専用の単発ケース `-EventCheck Cuts` と `-EventCheck FullCombo -CaseTimeoutSeconds 140` を使う。[通常ソロの曲中イベント](test-harness.md#通常ソロの曲中イベント)

- 実行前に、ゲームが起動していないことを確認する。DLL を変えたら `Stop.ps1` で終了を確かめてから起動し直す（`Run.ps1 -RestartSessionId` でもよい）。
- 判定は出力 JSON の `ok` と `exitCode` で行う。PNG は、定量判定に合格したケースの `runId` のものだけを開く。
- 終了コード 3（`vr-busy`）は SteamVR の稼働検出による中断を示す。再試行や待機をせず実機検証を中断し、状況を記録する。[SteamVR 検出時の手順](test-harness.md#steamvr-稼働を検出した場合)
- 一時的な入力ファイルは `target/harness/` 以下に置く。
- 終了時は、自分が起動したセッションを必ず `Stop.ps1` で止める。

## 文書・概観

| ID | コマンド |
| --- | --- |
| `doc-links` | `powershell -NoProfile -File tools/CheckDocLinks.ps1` |
| `repo-overview` | `powershell -NoProfile -File tools/RepoOverview.ps1 -NoDocs` |

`doc-links` は作業ツリーにある追跡済み Markdown と、無視設定の対象外の未追跡 Markdown のリンク先・アンカーを検査する。`repo-overview` は実装本体を除いたツリー・依存・公開 API・FFI 境界・テスト一覧を `target/repo-overview/` に出力する。`-NoDocs` では同じ出力先を再利用できる。

文書も含める場合は `powershell -NoProfile -File tools/RepoOverview.ps1 -OutDir target/review-01` のように、毎回新しい専用フォルダーを指定する。原本の保護のため、既存の出力先、原本の `docs/` 配下、ジャンクションやシンボリックリンクを経由する出力先は書き込み前に拒否する。

クローンまたは `git worktree` ごとに調査・実装・受け入れ・`--squash` 統合を実行する補助スクリプトは [tools/agents/README.md](../../tools/agents/README.md) にまとめている。

## 全体確認

`full` では `doc-links`、`rust-test`、`rust-lint`、`web-build`、`web-harness`、`app-dll`、`cs-build`、`interop` を順に実行する。対象変更に応じてデスクトップのライブ・バッチ検証と `device` を加える。
