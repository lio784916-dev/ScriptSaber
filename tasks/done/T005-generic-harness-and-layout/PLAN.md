# PLAN T005 ハーネスの汎用化と C#・ビルド出力の配置整理

1 ステップ = 1 コミット。進捗は PROGRESS.md に書き、このファイルには書かない。

S1〜S7 はハーネスの汎用化（移動前の `tests/ScriptSaber.TestHarness/` で行う）、S8〜S10 は C# の配置と出力、S11〜S12 は Cargo の出力、S13 は新しい配置での最終の実機検証。S1〜S6 の途中では実機の合格を求めない（SPEC の実装ルール）。

### S1 コアから期待値を組み立てる

- 依存：なし
- 作業：
  - `SaberExpectation.cs` を新設する。試行の入力を `SaberDefinitionBuffer` で開き、部品（名前・種類・`MeshBuffer`・`BladeMaterial`・`MeshSurface?`）、`FrameProgram`、トレイル、`requirePixels` を保持する（SPEC 設計 1）。開けないときは `null`。
  - `HarnessRun.cs` で要求の `requirePixels` を解釈する（文字列の配列。形と重複の検査。コアの部品にない名前は `InvalidDataException`）。既存のトレイルの期待値の取得を `SaberExpectation` に寄せる。
  - 結果 JSON の `observed` に `expectedParts` と `requirePixels` を加える（SPEC 設計 5）。
  - ゲート `expectedDefinitionOpened` を加える。
  - この時点では旧ゲートと旧引数を残してよい（S2〜S6 で置き換える）。
- 完了条件：`cs-build`

### S2 部品の存在・形状・配置を判定する

- 依存：S1
- 作業：
  - `MeshObservation.cs` を `PartObservation.cs` に置き換え、`BladeObservation.cs` を `SaberObservation.cs` に改名する（`git mv`）。手ごとの観測に `parts` を持たせる。
  - ゲート `allFramesReplacementShown`（再定義）、`replacementRendererCounts`（再定義）、`allFramesPartPresence`、`allFramesPartGeometry`、`allFramesPartPlacement` を SPEC 設計 2 のとおりに実装する。
  - 刃・柄・名前付き部品の形状と配置の旧ゲートと、`BladeProfileExpectation.cs`、`CylinderExpectation`、`HandleObservation`、箱・輪郭・円柱の分岐を削除する。
  - `BladePixelRegion.cs` を `PixelRegion.cs` に改名し、全部品で三角形の投影を使う。
- 完了条件：`cs-build`

### S3 材質・`on frame` の色・画素を判定する

- 依存：S2
- 作業：
  - `BladeMaterialExpectation.cs` を `MaterialExpectation.cs` に改名し、コアの `BladeMaterial` と `on frame` の更新色から期待値を組み立てる。`HandleExpectation` を削除する。
  - 各フレーム・各手の実測速度で `FrameProgram.Evaluate` を呼び、部品ごとの `expectedColor`・`expectedEmission`・`expectedMaterialRgba` を記録する。
  - ゲート `allFramesPartMaterial`、`handSpeedsDiffer`、`requiredPartPixelsMeasured` を実装する。右手の位相の条件を「`on frame` の更新が 1 件以上」にする。
  - トレイルの色の期待値を `MaterialExpectation` の計算に一本化し、`SaberVisual.ApplyEmission` を呼ばない。
  - 材質・画素・速度色の旧ゲートと、`EtchedSaberExpectation.cs`（`NamedMeshExpectation`、`NamedMeshObservation` を含む。縞の測定の呼び出しは S5 まで `PartObservation` 側に仮置きしてよい）を削除する。
  - `Run.ps1`、`RunCase.ps1`、`Watch.ps1`、`Resident.ps1` の引数と要求 JSON を SPEC 設計 5 にする（`-RequirePixels` の追加と旧引数の削除）。`Common.ps1` の `New-*Expectation` と `Get-ExpectedReplacementRendererCount` を削除する。
- 完了条件：`cs-build`。Windows PowerShell で次の 5 ファイルの構文解析が通る：`foreach ($f in 'Common','Run','RunCase','Watch','Resident') { $null = [System.Management.Automation.Language.Parser]::ParseFile("$PWD\tools\TestHarness\$f.ps1", [ref]$null, [ref]$errors); if ($errors) { throw $errors[0] } }`

### S4 表面設定を判定する

- 依存：S3
- 作業：
  - `SurfaceObservation.cs` から Etched の定数を除き、`MeshSurface` から SPEC 設計 3 の期待値を計算して照合する。観測値と期待値を結果に記録する。
  - ゲート `allFramesPartSurface` を実装し、`allFramesEtchedSurfaceUniforms` を削除する。
- 完了条件：`cs-build`

### S5 縞の画素を判定する

- 依存：S4
- 作業：
  - `GripStripeProbe.cs` を `StripeProbe.cs` に置き換え、SPEC 設計 4 の標本の選び方・測定・合格条件を実装する。
  - ゲート `allFramesStripeContrast` を実装し、`allFramesGripStripeContrast` を削除する。
- 完了条件：`cs-build`。SPEC の A1 のコマンドを `tests/ScriptSaber.TestHarness tools/TestHarness` に対して実行し、C# 側の一致がない

### S6 PowerShell の結果検査と文書を汎用化する

- 依存：S5
- 作業：
  - `Common.ps1` の結果検査を SPEC 設計 6 にする。「削除・一本化の対象」の `Assert-*`・`Get-EtchedSaber*` 関数を削除する。
  - `docs/test-harness.md` を書き直す：判定の原則（SPEC 設計 1）、期待値の導き方とゲートの一覧、`-RequirePixels`、縞の判定、例のコマンド（リロード・監視の例から旧引数を除く）。旧 3 節を削除する。
  - `tasks/COMMANDS.md` の `device` の「期待値の引数」を `-RequirePixels` の説明に直す。
- 完了条件：`cs-build`、`doc-links`、S3 の構文解析、SPEC の A1・A2 のコマンドの終了コードが 1

### S7 汎用ハーネスを実機で検証する

- 依存：S6
- 作業：
  - SPEC の「検証レベル」の D1〜D7 を実行する（移動前の配置で）。
  - 不合格は結果 JSON の定量値で切り分け、ハーネスの不具合を直す。製品 Mod の不具合は BLOCKED にする（SPEC の実装ルール）。
  - 修正がなければ PROGRESS の更新（`runId` を含む）だけをコミットする。
- 完了条件：D1〜D4・D7 が `exitCode` 0、D5 が 2、D6 が 1。D1〜D4・D7 が SPEC の A3 のスクリプトに、D4 が A5 のスクリプトに合格する

### S8 製品 Mod を `mod/ScriptSaber` にまとめる

- 依存：なし
- 作業：
  - `git mv` で `src/BeatSaberMod/` の追跡ファイル（`.gitignore` を除く）を `mod/ScriptSaber/` に、`src/Interop/ScriptSaberNative.cs` を `mod/ScriptSaber/Interop/`、`src/Unity/UnityMeshAdapter.cs` を `mod/ScriptSaber/Unity/`、`src/Shaders/Surface.shader` を `mod/ScriptSaber/Shaders/` に移す。`src/BeatSaberMod/.gitignore` は削除する。
  - `ScriptSaber.csproj` の `Compile Include` を削除し、シェーダーの入力パスを直す。`ScriptSaber.sln`、`tests/ScriptSaber.TestHarness/ScriptSaber.TestHarness.csproj` の参照、`tests/InteropSmoke/InteropSmoke.csproj` のリンクを直す。
  - `tools/BuildSurfaceShader.ps1`、`tools/Studio/web/src/surface-shader.ts` のコメント、`README.md`（PC 版 Mod の行）、`docs/pc-mod.md`（ビルドコマンド）、`docs/rendering-contract.md` のパスを直す。
  - 追跡外の `src/BeatSaberMod/bin/`・`obj/` と空の `src/Geometry/`・`src/Language/` を消す。
- 完了条件：`cs-build`、`core-dll` の後に `interop`、`doc-links`

### S9 TestHarness と InteropSmoke を `mod/` に移す

- 依存：S8
- 作業：
  - `git mv` で `tests/ScriptSaber.TestHarness/` を `mod/ScriptSaber.TestHarness/`、`tests/InteropSmoke/` を `mod/InteropSmoke/` に移し、csproj の相対パスと `ScriptSaber.sln` を直す。
  - `Common.ps1` の TestHarness DLL の配置元、`README.md`（InteropSmoke と TestHarness の行）、`docs/windows-interop.md`、`tasks/COMMANDS.md` の `interop` のパスを直す。
  - 追跡外の `tests/InteropSmoke/bin/`・`obj/`、`tests/ScriptSaber.TestHarness/bin/`・`obj/` を消す。
- 完了条件：`cs-build`、`interop`、`doc-links`、SPEC の A9 のコマンド

### S10 C# のビルド出力を `target/dotnet` にする

- 依存：S9
- 作業：
  - ルートに `Directory.Build.props` を置き、`UseArtifactsOutput` と `ArtifactsPath`（`target/dotnet`）を設定する。
  - 実際の出力パスを確かめ、`Common.ps1` の Mod DLL・TestHarness DLL の配置元と `docs/pc-mod.md` の表を直す。
  - `.gitignore` から `tests/*/bin`・`obj` の 4 行を消す。`mod/` 以下に残った `bin/`・`obj/` を消す。
- 完了条件：`cs-build`、`interop`、`doc-links`。`cs-build` の後に `Get-ChildItem mod -Recurse -Directory | Where-Object { $_.Name -in 'bin','obj' }` が空で、`target\dotnet` に Mod DLL と TestHarness DLL がある

### S11 Cargo の出力をルートの `target/` にそろえる

- 依存：なし
- 作業：
  - ルートに `.cargo/config.toml`（`[build] target-dir = "target"`）を置く。
  - `tasks/COMMANDS.md` の `studio-test`、`docs/studio-cli.md`、`docs/studio-desktop.md` から `--target-dir target` を外す。`docs/studio-desktop.md` の exe の出力先を `target/x86_64-pc-windows-msvc/release/scriptsaber-studio-desktop.exe` に直す。
  - `.gitignore` から `/tools/Studio/desktop/target/` を消し、追跡外の `tools/Studio/desktop/target/` を消す。
- 完了条件：`core-test`、`studio-test`、`desktop-test`、`doc-links`。`cargo build --locked --release --target x86_64-pc-windows-msvc --manifest-path tools/Studio/desktop/Cargo.toml` の後に `target\x86_64-pc-windows-msvc\release\scriptsaber-studio-desktop.exe` があり、`tools\Studio\desktop\target` が作られていない

### S12 WASM の出力を `target/wasm` にする

- 依存：なし
- 作業：
  - `tools/Studio/web/scripts/build-wasm.mjs` の `--target-dir` を、リポジトリのルートの `target/wasm` にする。
  - `docs/studio-web.md` の WASM の出力先を直す。
  - `.gitignore` から `/tools/Studio/target/` を消し、追跡外の `tools/Studio/target/` を消す。
- 完了条件：`web-test`、`doc-links`。実行後に `target\wasm\wasm32-unknown-unknown\release\studio_wasm.wasm` があり、`tools\Studio\target` がない

### S13 新しい配置で最終の実機検証をする

- 依存：S7、S10、S11
- 作業：
  - SPEC の「検証レベル」の D1〜D7 を、新しい配置とビルド出力で実行する。
  - SPEC の A9〜A12 のコマンドで、残った参照と旧ディレクトリを確かめ、見つかったものを直す。
  - 修正がなければ PROGRESS の更新（`runId` を含む）だけをコミットする。
- 完了条件：S7 と同じ実機の条件。SPEC の A9〜A12 が合格する
