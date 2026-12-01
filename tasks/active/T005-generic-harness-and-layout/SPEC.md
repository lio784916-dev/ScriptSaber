# SPEC T005 ハーネスの汎用化と C#・ビルド出力の配置整理

- タスクブランチ：`task/T005-generic-harness-and-layout`
- 基点コミット：`1bef8ca`
- 元の文書：なし（`tasks/HANDOFF.md` の「次のタスク候補」の整理 3 件）

## 目的

リポジトリの整理を 3 件まとめて行う。

1. **TestHarness の期待値を入力から導く。** 今は Etched Saber 専用の定数（部品 4 つの寸法・色、速度で変わる色の式、柄の縞）が C# と PowerShell に直書きされ、ほかの作例は寸法・色・柄の個別スイッチで期待値を渡している。期待値を入力 DSL から共通コアで導き、どの `.scriptsaber` も同じ判定経路で検証できるようにする。
2. **C# を `mod/` にまとめる。** `src/` と `tests/` に Rust と C# が混在している。C# のプロジェクトを `mod/` に集め、`src/` と `tests/` を Rust だけにする。
3. **ビルド出力を `target/` にそろえる。** Cargo の `tools/Studio/target`・`tools/Studio/desktop/target` と、C# の `bin/`・`obj/` を、ルートの `target/` の下に集める。

## 設計

### 1. ハーネスの判定の原則

実機ハーネスは「製品 Mod が、コアの定義どおりにゲーム内で描くか」を検証する。コア自体の正しさ（寸法、押し出し、`mix` の計算など）は Rust のテストが担う。この原則を `docs/test-harness.md` に書く。

ハーネスは、検証する入力のバイト列（試行の `input.scriptsaber`）を `SaberDefinitionBuffer` で開き、次のものを期待値にする。トレイルはすでにこの方式であり、部品も同じ方式にそろえる。

| 期待値 | 取得元 |
| --- | --- |
| 部品の名前・種類（`blade`/`grip`）・順序 | `BuildMeshes()` の並び |
| 部品のメッシュ（頂点の位置・法線・UV、インデックス） | `BuildMeshes()` の `MeshBuffer` |
| 部品の基本材質（色の取得元、sRGB、`emission`） | `BuildMeshes()` の `BladeMaterial` |
| 部品の表面設定 | `BuildMeshes()` の `MeshSurface?` |
| `on frame` の更新色 | `ReadFrameProgram()` の `Evaluate(speed, …)`。各フレーム・各手で、その手の実測速度 `saber.bladeSpeed` を渡す |
| トレイル | `ReadTrails()`（変更なし） |

- 入力を開けない（診断が返る）か部品が 0 個のときは、期待値を `null` とし、部品とトレイルのゲートをすべて `false` にする（不正入力のケースは終了コード 2 のまま）。
- 期待値の計算に製品 Mod の変換関数（`SaberVisual.ApplyEmission`、`SaberSurfaceShader.Configure` など）を呼ばない。ハーネス側で独立に計算する。部品とトレイルの色の期待値は、同じ 1 つの計算（現在の `BladeMaterialExpectation.GetStoredMaterialColor` の規則）に一本化する。
- `on frame` が更新した部品は、更新色の sRGB を固定色として扱う（Bloom 用アルファは 0、`emission` は部品の値）。更新がない部品は基本材質のまま。

### 2. 判定（ゲート）

結果 JSON の `assertions` には、次の 22 個のゲートを、入力によらず常に Boolean で入れる。該当する部品がない判定（縞のある部品がないなど）は `true` とする。

| ゲート | 内容 |
| --- | --- |
| `inputMatchesRequest` | 変更なし |
| `noGameErrors` | 変更なし |
| `expectedDefinitionOpened` | 入力をコアで開け、部品が 1 個以上ある |
| `motionFrames`、`motionTimingRecorded`、`motionViews`、`motionPhasesMatched`、`gameBladeTracking`、`motionTrajectory` | 変更なし |
| `allFramesReplacementShown` | 全フレームの両手で、期待する全部品のレンダラーが表示され、標準のレンダラーが隠れている |
| `replacementRendererCounts` | シーン全体の置き換えレンダラーが部品数の 2 倍で、各手が部品数と一致する |
| `allFramesPartPresence` | 全フレームの両手で、部品の名前・種類・順序がコアの並びと一致する |
| `allFramesPartGeometry` | 各部品の Unity メッシュがコアのメッシュと一致する（頂点数・インデックス数が等しい。位置・法線・UV の各成分の差が 1e-6 以下。インデックスの並びが同一。すべて有限）。同じ部品は両手・全フレームで同じメッシュのインスタンスを使い、部品ごとにメッシュが異なる |
| `allFramesPartPlacement` | 全フレームの両手の各部品で、投影した全頂点がビューポート内にある。部品のローカル原点とゲーム内の刃元の距離が 1 mm 以下。ローカル +Z とゲーム内の刃の向きの角度が 0.1° 以下。`lossyScale` の各成分と 1 の差が 1e-4 以下 |
| `allFramesPartMaterial` | 全フレームの両手の各部品で、材質の `_Color` が期待値と一致する（許容差は現在の `Matches` と同じ）。材質とレンダラーのインスタンスは、部品ごと・手ごとに異なり（2 × 部品数の種類）、全フレームで変わらない |
| `allFramesPartSurface` | 表面設定がある部品は、シェーダーが `ScriptSaber/Surface` で、14 個の表面プロパティ（現在の `SurfaceObservation.PropertyNames`）が期待値と一致する。期待値は `MeshSurface` から「設計 3」の規則で計算する。表面設定がない部品は、シェーダーが `ScriptSaber/Surface` でない |
| `handSpeedsDiffer` | `on frame` が 1 件以上の更新を持つ入力では、左右の実測速度の差が 0.1 m/s を超えるフレームが 1 つ以上ある。更新がない入力では `true` |
| `requiredPartPixelsMeasured` | `-RequirePixels` で指定した各部品について、全フレームの両手で画素を採取できた（`sampleCount > 0`）。指定がなければ `true` |
| `allFramesStripeContrast` | 縞の判定が適用される各部品（設計 4）が、全フレームの両手で合格する |
| `allFramesStockTrails`、`allFramesCustomTrails`、`customTrailMeasurements` | 判定内容は変更なし（色の期待値の計算だけ設計 1 の一本化に従う） |

運動：`on frame` が 1 件以上の更新を持つ入力では、右手の位相を `phase + 0.2 * sin(π * phase)` にする（現在の Etched の経路と同じ式）。更新がない入力では左右とも `phase` のまま。

### 3. 表面プロパティの期待値

`MeshSurface.Effects` で有効な効果は、次の値にする。無効な効果のプロパティは `mod/ScriptSaber/Shaders/Surface.shader`（移動前は `src/Shaders/Surface.shader`）の `Properties` の既定値にする。色は sRGB バイト ÷ 255、アルファ 1。

| 効果 | プロパティと値 |
| --- | --- |
| `Stripes` | `_StripeParams = (StripeRepeat, StripeAxis, 0, 0)`、`_StripeColorA`・`_StripeColorB` = 縞の 2 色 |
| `ColorNoise` | `_NoiseColorParams = (ColorNoiseScale, NoiseRangeMin, NoiseRangeMax, 0)`、`_NoiseColorSeed = (seed & 0xFFFF, seed >> 16, 0, 0)` |
| `NormalNoise` | `_NoiseNormalParams = (NormalNoiseScale, NormalHeight, 0, 0)`、`_NoiseNormalSeed` は色ノイズと同じ分割 |
| `MatCap` | `_MatCapEnabled = 1`、`_MatCapColor`、灯ごとに `_MatCapLight<i> = (DirectionX, DirectionY, DirectionZ, CosWidth)` と `_MatCapLight<i>Color`（`LightCount` を超える灯は既定値）、`_MatCapLightIntensities = (灯 0 の強さ, 灯 1 の強さ, 0, 0)`（存在しない灯は 0） |

### 4. 縞の画素判定（`StripeProbe`）

`GripStripeProbe`（半径 20 mm・長さ 150 mm の円柱を前提）を、メッシュと表面設定から求める汎用の判定に置き換える。

- **適用する部品**：表面設定に `Stripes` があり、2 色の明るさの差（sRGB バイト ÷ 255 に Rec.709 の係数 0.2126・0.7152・0.0722 を掛けた和）が 0.1 以上の部品。適用しない部品は `stripes.applicable = false` を記録し、ゲートの対象から外す。
- **標本の位置**：縞の軸の UV 座標を `c`、`repeat` を `n` とする。メッシュの `c` の範囲に含まれる各周期 `k` について、第 1 色の中央 `c = (k + 0.25) / n` と第 2 色の中央 `c = (k + 0.75) / n` を 1 組とする。
- **標本の選び方**：目標の `c` を含む三角形ごとに、三角形内の `c` の等値線分の中点を候補とする。候補のうち、ワールド空間の面法線とカメラへの向きの内積が最大で、かつ 0.5 以上のものを選ぶ。次の候補は除く。
  - ビューポートの端から 1 画素以内に投影される
  - カメラからの光線が、両手の置き換え部品のほかの三角形に、標本より 0.5 mm を超えて手前で当たる（CPU の光線・三角形判定）
- **測定**：選んだ点の 3 × 3 画素の平均輝度（現在の `GripStripeProbe.MeasureLuma` と同じ）。組の両方を測れた組を「測定できた組」とする。
- **合格**：次のすべてを満たす。
  - 測定できた組が `min(6, 周期の総数)` 組以上
  - 期待する向き（明るい側の色の標本が明るい）に 0.035 以上の差がある組が、測定できた組の 2/3 以上（切り上げ）
  - 測定できた組の平均で、期待する向きに 0.04 以上の差がある
- Etched Saber の柄（`repeat = 12`）では、口金に隠れる周期が光線判定で除かれる。

### 5. CLI と要求・結果の JSON

`Run.ps1`、`RunCase.ps1`、`Watch.ps1` の期待値の引数を、次の 1 つにする。

- `-RequirePixels <string[]>`：画素の採取を必須にする部品。`blade.<名前>` か `grip.<名前>` の形。省略時は空。
  - CLI は形（`blade.` か `grip.` に続く空でない名前）と重複を検査し、違反は終了コード 1。
  - コアの部品にない名前は、ゲーム側が要求の不正として扱い、終了コード 1。

削除する引数：`-ExpectedBoundsMm`、`-ExpectedColor`、`-ExpectedEmission`、`-RequireBladePixels`、`-ExpectedHandleBoundsMm`、`-ExpectedHandleColor`、`-ExpectedHandleEmission`、`-RequireHandlePixels`、`-ExpectedBladeBaseMinMm`、`-ExpectedBladeEndScale`、`-ExpectEtchedSaberFull`。

要求 JSON：`expectedBoundsMm`、`expectedBladeProfile`、`expectedColor`、`expectedEmission`、`requireBladePixels`、`expectedHandle`、`expectEtchedSaberFull` を削除し、`requirePixels`（文字列の配列）を加える。

結果 JSON（未リリースの内部形式。旧形式の互換は作らない）：

- `observed`：`expectedBoundsMm`、`expectedBladeProfile`、`expectedColor`、`expectedEmission`、`requireBladePixels`、`expectedHandle`、`expectEtchedSaberFull`、`bladeRendererCount`、`handleRendererCount` を削除する。次を加える。
  - `expectedParts`：コアから得た部品の配列か `null`。各要素に `name`、`kind`、`vertexCount`、`indexCount`、`boundsMinMm`、`boundsMaxMm`、`colorSource`（`context.playerColor` か `fixedSrgb`）、`colorRgb`、`emission`、`usesFrameColor`、`surface`（設計 3 の期待値か `null`）。
  - `requirePixels`：要求の値。
- `frames[].left`・`frames[].right`：ゲーム内の刃（`gameBlade*`）、`playerColorRgba`、`standardRenderersHidden`、`standardRenderersShown`、`replacementRendererCount`、`trails`、`stockTrailRendererId` を残す。刃と柄に固有のフィールド（刃のメッシュ・材質・画素・輪郭、`handle`、`namedMeshes`、`renderedBlade*`）は削除し、`parts` に置き換える。
- `parts` の各要素には、少なくとも次を入れる：`name`、`kind`、`rendererInstanceId`、`meshInstanceId`、`materialInstanceId`、`rendererShown`、`inViewport`、`geometryMatches`、`originErrorMm`、`directionErrorDegrees`、`scaleError`、`materialShader`、`materialRgba`、`expectedColor`（`#RRGGBB` か `context.playerColor`。`on frame` の更新色を含む）、`expectedEmission`、`expectedMaterialRgba`、`surface`（観測値・期待値・`matches`、または `null`）、`pixels`（`sampleCount`、`whitePixelCount`、`meanRgb`、`meanLuma`、または `null`）、`stripes`（`applicable`、`pairs`、`contrastingPairs`、`lightLuma`、`darkLuma`、`matches`、または `null`）。

### 6. PowerShell 側の結果検査

`Common.ps1` の結果検査は次だけを行う。部品ごとの寸法・色・表面の定数を持たない。

- 設計 2 の 22 個のゲートがすべて Boolean で揃い、`outcome` と矛盾しない。
- 固定曲・FPFC・プロセス ID・入力の SHA-256・成果物の照合（現在の処理を残す）。
- `observed.requirePixels` が要求と一致する。
- 合格した結果では、次を全フレームの両手で照合する。
  - `parts` の名前・種類・順序が `observed.expectedParts` と一致する。
  - 各部品の `materialRgba` と `expectedMaterialRgba` が許容差内で一致し、`geometryMatches` が `true`、`originErrorMm` が 0〜1、`directionErrorDegrees` が 0〜0.1。
  - 同じ部品の `meshInstanceId` が両手・全フレームで同じ。`rendererInstanceId`・`materialInstanceId` が手ごとに全フレームで同じ。
  - `surface` がある部品は、観測値と期待値の各ベクトルが許容差内で一致する。
  - `-RequirePixels` の部品の `pixels` が有効（現在の `Assert-BladePixels` の検査）。
  - `stripes.applicable` が `true` の部品は、`pairs`・`contrastingPairs`・輝度が設計 4 の合格条件を満たす。

### 7. C# の配置

```text
mod/
  ScriptSaber/                 製品 Mod（旧 src/BeatSaberMod）
    Interop/ScriptSaberNative.cs   旧 src/Interop
    Unity/UnityMeshAdapter.cs      旧 src/Unity
    Shaders/Surface.shader         旧 src/Shaders
  ScriptSaber.TestHarness/     ゲーム内の検証プラグイン（旧 tests/ScriptSaber.TestHarness）
  InteropSmoke/                ネイティブ接続の検証（旧 tests/InteropSmoke）
ScriptSaber.sln                ルートのまま。パスだけ更新
```

- 移動は `git mv` で行う。製品 Mod の `.cs` と `Surface.shader` と `manifest.json` は内容を変えない（移動だけ）。
- `ScriptSaber.csproj` の `../Interop/…`・`../Unity/…` の `Compile Include` は、SDK の既定の取り込みに任せて削除する。シェーダーの入力パスは `Shaders/Surface.shader` にする。
- `InteropSmoke.csproj` は `../ScriptSaber/Interop/ScriptSaberNative.cs` をリンクする。`ScriptSaber.TestHarness.csproj` は `../ScriptSaber/ScriptSaber.csproj` を参照する。
- `tools/TestHarness/WindowsInterop.cs`（PowerShell の `Add-Type` 用）と `tools/SurfaceShaderBuild.cs`（Unity Editor 用）は MSBuild のプロジェクトではないので移さない。
- 名前空間、アセンブリ名、`InternalsVisibleTo` は変えない。

### 8. ビルド出力

- **C#**：ルートに `Directory.Build.props` を置き、`UseArtifactsOutput` を有効にして `ArtifactsPath` を `target/dotnet` にする。出力は SDK の規則で `target/dotnet/bin/<プロジェクト名>/release/` になる見込み。実際のパスを確かめ、`Common.ps1` の配置元と `docs/pc-mod.md` の表に書く（見込みと違えば DECISIONS に記録）。
- **Cargo（Windows）**：ルートに `.cargo/config.toml` を置き、`[build] target-dir = "target"` にする。リポジトリ内のどこから Cargo を実行しても、ルートの `target/` に出力される。これにより冗長になる `--target-dir target` を、コマンドと文書から外す。Windows ローカル版の exe は `target/x86_64-pc-windows-msvc/release/scriptsaber-studio-desktop.exe` になる。
- **Cargo（WSL の WASM）**：`tools/Studio/web/scripts/build-wasm.mjs` の `--target-dir` を、リポジトリのルートの `target/wasm` にする。Windows のホスト用の生成物（`target/release/build` など）と WSL のものを同じディレクトリで混ぜないため、WSL 専用の場所に分ける。
- `tools/Studio/web/dist`、`generated`、`node_modules` は対象外（今の場所のまま）。

## インターフェース

- TestHarness CLI（`Run.ps1`、`RunCase.ps1`、`Watch.ps1`）：設計 5 のとおり、期待値の引数を `-RequirePixels` に置き換える。ほかの引数（`-BeatSaberDir`、`-InputPath`、`-SessionId`、待機期限、`-RestartSessionId`、`-MaxRuns`、`-DebounceMilliseconds` など）は変えない。
- TestHarness の要求 JSON・結果 JSON：設計 5 のとおり。
- ディレクトリ構成：設計 7 のとおり。
- ビルド出力の場所：設計 8 のとおり（Mod DLL、TestHarness DLL、InteropSmoke、Studio、Windows ローカル版の exe、WASM）。
- DSL、Rust コアの公開 API、ネイティブ DLL の ABI、製品 Mod の挙動、Studio の挙動：変更なし。

## 関連ファイル

| パス | 読む理由・変える内容 |
| --- | --- |
| `docs/test-harness.md` | ハーネスの手順。引数・判定・例を設計 1〜6 に合わせて書き直す |
| `tools/TestHarness/Common.ps1` | 結果検査（設計 6）、期待値の組み立て関数の削除、配置元のパス（設計 8） |
| `tools/TestHarness/Run.ps1`、`RunCase.ps1`、`Watch.ps1` | 引数を `-RequirePixels` にする |
| `tools/TestHarness/Resident.ps1` | `Invoke-ResidentCase` の引数と要求 JSON |
| `tests/ScriptSaber.TestHarness/HarnessRun.cs` | 要求の解釈、コアからの期待値、結果 JSON の `observed`、上位のゲート |
| `tests/ScriptSaber.TestHarness/MotionCapture.cs` | ゲートの組み立て、右手の位相、画素の測定 |
| `tests/ScriptSaber.TestHarness/BladeObservation.cs` | 手ごとの観測。`SaberObservation.cs` に改名し、部品の観測を `parts` にする |
| `tests/ScriptSaber.TestHarness/MeshObservation.cs` | 部品の観測。`PartObservation.cs` に置き換える（`HandleObservation` を含めて削除） |
| `tests/ScriptSaber.TestHarness/BladeMaterialExpectation.cs` | 色の期待値の計算。`MaterialExpectation.cs` に改名し、コアの材質から組み立てる。`HandleExpectation` は削除 |
| `tests/ScriptSaber.TestHarness/BladePixelRegion.cs` | 画素の採取。`PixelRegion.cs` に改名し、三角形の投影を全部品に使う |
| `tests/ScriptSaber.TestHarness/SurfaceObservation.cs` | 表面プロパティの観測。Etched の定数を設計 3 の期待値に置き換える |
| `tests/ScriptSaber.TestHarness/GripStripeProbe.cs` | `StripeProbe.cs`（設計 4）に置き換える |
| `tests/ScriptSaber.TestHarness/EtchedSaberExpectation.cs`、`BladeProfileExpectation.cs` | 削除する。`NamedMeshObservation`・`CylinderExpectation` を含む |
| `tests/ScriptSaber.TestHarness/TrailObservation.cs` | 色の期待値の一本化に合わせる |
| `tests/ScriptSaber.TestHarness/HarnessSession.cs` | 常駐時の要求の受け渡し（必要なら追従） |
| `src/Interop/ScriptSaberNative.cs` | `SaberDefinitionBuffer`、`NamedMesh`、`MeshSurface`、`FrameProgram` の使い方（読むだけ。移動する） |
| `src/BeatSaberMod/SaberVisual.cs`、`SaberSurfaceShader.cs`、`Plugin.cs` | 部品の作り方、`on frame` の適用、表面プロパティの設定（読むだけ。移動する） |
| `src/Shaders/Surface.shader` | 表面プロパティの既定値（読むだけ。移動する） |
| `src/BeatSaberMod/ScriptSaber.csproj` | 移動し、`Compile Include` とシェーダーのパスを直す |
| `tests/ScriptSaber.TestHarness/ScriptSaber.TestHarness.csproj`、`tests/InteropSmoke/InteropSmoke.csproj` | 移動し、参照パスを直す |
| `ScriptSaber.sln` | プロジェクトのパス |
| `.gitignore`、`src/BeatSaberMod/.gitignore` | 不要になる行とファイルを消す |
| `tools/BuildSurfaceShader.ps1` | シェーダーの入力パス |
| `tools/Studio/web/scripts/build-wasm.mjs` | WASM の出力先 |
| `tools/Studio/web/src/surface-shader.ts` | 182 行目のコメントのシェーダーのパス |
| `tools/Studio/desktop/tests/window.rs` | `scriptsaber-studio.exe` のパス（ルートの `target` のまま。確認のみ） |
| `README.md` | 構成表のリンク（PC 版 Mod、InteropSmoke、TestHarness） |
| `docs/pc-mod.md` | ビルドコマンドと配置元の表 |
| `docs/rendering-contract.md` | 移動する C# とシェーダーへのリンク |
| `docs/windows-interop.md` | InteropSmoke の実行コマンド |
| `docs/studio-cli.md`、`docs/studio-desktop.md`、`docs/studio-web.md` | `--target-dir target` の削除、exe と WASM の出力先 |
| `tasks/COMMANDS.md` | `studio-test` の `--target-dir target` の削除、`interop` のパス、`device` の期待値の引数の説明 |

## 変更範囲

- 変更してよい：
  - 上の「関連ファイル」にあるファイル（移動先のパスを含む）
  - 移動するパスを含む、ほかの追跡ファイルの該当箇所（`git grep` で見つかったもの。ただし「触らないもの」を除く）
- 新規作成してよい：
  - `mod/` 以下（設計 7 の移動先）
  - `mod/ScriptSaber.TestHarness/SaberExpectation.cs`（コアから得た部品・`on frame`・トレイル・`requirePixels` の期待値）、`PartObservation.cs`、`StripeProbe.cs`、改名後の `MaterialExpectation.cs`、`SaberObservation.cs`、`PixelRegion.cs`
  - `Directory.Build.props`、`.cargo/config.toml`

## 削除・一本化の対象

- ハーネスの Etched 専用部分：`EtchedSaberExpectation.cs`（`NamedMeshExpectation`、`CylinderExpectation`、`NamedMeshObservation` を含む）、`GripStripeProbe.cs`、`SurfaceObservation` の Etched の定数、`MotionCapture` の `expectedEtched` の経路
- ハーネスの刃・柄の個別経路：`BladeProfileExpectation.cs`、`HandleExpectation`、`HandleObservation`、`MeshObservation` の箱・輪郭・円柱の分岐
- `Common.ps1` の `Assert-BoxMaterial`、`Assert-BladeObservation`、`Assert-MeshObservation`、`Assert-HandleObservation`、`Get-EtchedSaberMotionColor`、`Get-EtchedSaberLight`、`Assert-EtchedSaberSurface`、`Assert-EtchedSaberObservation`、`Assert-ExpectedBounds`、`Assert-ReportedBounds`、`New-BladeProfileExpectation`、`New-BladeMaterialExpectation`、`New-HandleExpectation`、`New-EtchedSaberExpectation`、`Get-ExpectedReplacementRendererCount`（汎用の検査に置き換える）
- 設計 5 で削除する CLI 引数、要求・結果 JSON のフィールド
- 設計 2 に入らない旧ゲート：`leftReplacementShown`、`rightReplacementShown`、`sharedMesh`、`vertexCount`、`indexCount`、`finiteMesh`、`bounds`、`leftInViewport`、`rightInViewport`、`allFramesMesh`、`allFramesInViewport`、`allFramesRenderedBladeTracksGame`、`allFramesLeftMaterial`、`allFramesRightMaterial`、`requiredBladePixelsMeasured`、`bladeRendererCounts`、`allFramesHandlePresence`、`allFramesHandleMesh`、`allFramesHandleInViewport`、`allFramesRenderedHandleTracksGame`、`allFramesLeftHandleMaterial`、`allFramesRightHandleMaterial`、`requiredHandlePixelsMeasured`、`bladeProfile`、`allFramesNamedMeshPresence`、`allFramesNamedMeshGeometry`、`allFramesNamedMeshPlacement`、`allFramesNamedMeshMaterial`、`allFramesMotionRibPixels`、`motionRibVariesWithSpeed`、`motionRibDiffersBetweenHands`、`motionBodyVariesWithSpeed`、`motionBodyDiffersBetweenHands`、`allFramesEtchedSurfaceUniforms`、`allFramesGripStripeContrast`
- トレイルの色の期待値での `SaberVisual.ApplyEmission` の呼び出し
- `docs/test-harness.md` の「輪郭を押し出した刃を検証する」「Etched Saber の表面表現を検証する」「刃と柄の色と発光を比較する」の節（汎用の節に置き換える）
- 移動元：`src/BeatSaberMod/`、`src/Interop/`、`src/Unity/`、`src/Shaders/`、`tests/ScriptSaber.TestHarness/`、`tests/InteropSmoke/`
- `src/BeatSaberMod/.gitignore`（移さずに削除）、`.gitignore` の `/tools/Studio/target/`、`/tools/Studio/desktop/target/`、`/tests/InteropSmoke/bin/`、`/tests/InteropSmoke/obj/`、`/tests/ScriptSaber.TestHarness/bin/`、`/tests/ScriptSaber.TestHarness/obj/` の行
- `ScriptSaber.csproj` の `../Interop/…`・`../Unity/…` の `Compile Include`
- コマンドと文書の `--target-dir target`
- 追跡外の旧ビルド出力（許可事項の「データの削除」）

## 触らないもの

- DSL、Rust コア（`src/*.rs` と `src/` 以下の Rust）、ネイティブ DLL の ABI
- 製品 Mod の挙動と C# のコードの内容（移動とプロジェクトファイルのパスの修正だけ）
- 作例（`examples/`）の内容と、TestHarness の既定入力（`compact-prism-core`）
- TestHarness の運動の軌道・撮影の視点と位相・成果物の名前・終了コードの意味・待機期限・常駐とリロードの仕組み（設計 2 の右手の位相の条件だけ変える）
- トレイルの判定内容（`allFramesStockTrails`、`allFramesCustomTrails`、`customTrailMeasurements`）
- `tools/TestHarness/WindowsInterop.cs`、`tools/SurfaceShaderBuild.cs`、`tools/TestHarness/fixtures/`
- Studio の Rust・Web のコードの挙動、WebHarness のゲート、`tools/Studio/web/dist`・`generated`・`node_modules` の場所
- `.github/workflows/`
- `tasks/done/`、`tasks/example/`（過去の記録と記入例）
- `AGENTS.md`、`tasks/roles/`

## 許可事項（書かれていないものは禁止）

- 公開インターフェースの変更：「インターフェース」の節に書いたものに限る。
- 依存の追加：なし（`Directory.Build.props` と `.cargo/config.toml` はビルド設定であり、依存ではない）
- データの削除：
  - 「削除・一本化の対象」に書いた追跡ファイル
  - 追跡外の旧ビルド出力：`tools/Studio/target/`、`tools/Studio/desktop/target/`、`src/BeatSaberMod/bin/`、`src/BeatSaberMod/obj/`、`tests/InteropSmoke/bin/`、`tests/InteropSmoke/obj/`、`tests/ScriptSaber.TestHarness/bin/`、`tests/ScriptSaber.TestHarness/obj/`、空のディレクトリ `src/Geometry/`、`src/Language/`
  - 新しい出力先へ移した後に `mod/` 以下にできた `bin/`・`obj/`
  - `target/` の下は、`target/harness/instance` を除き、必要なら消してよい
- テストの変更（削除・期待値の変更）：
  - TestHarness のゲートを、設計 2 の 22 個に置き換える（「削除・一本化の対象」の旧ゲートの削除を含む）。
  - TestHarness の C# と PowerShell の判定コードを、設計 1〜6 のとおりに変える。
  - 寸法・色・輪郭の、人が書いた固定の期待値は、コアから導く期待値に置き換えてよい（コアの正しさは Rust のテストが担う）。それ以外で、検証していた不変条件を弱めてはならない。たとえば、部品ごとの材質と表面の照合、画素の採取、縞の明暗、左右で異なる速度での `on frame` の色、トレイルの照合は残す。弱めずに置き換えられないときは、BLOCKED に記録する。
  - Rust、Studio、Web のテストと WebHarness：変更なし。

## 制約

- 実機の検証は、AGENTS.md の「PC 版の実機検証」と COMMANDS.md の `device` に従う。
- C# の移動とビルド出力の変更の後も、`cs-build`・`interop`・`device` は、リポジトリのルートからの同じコマンドで動く。
- WSL の Cargo と Windows の Cargo が、同じ `--target-dir` を共有しない。
- C# の出力の変更は、`dotnet build ScriptSaber.sln` でも単独の `dotnet build mod\ScriptSaber\ScriptSaber.csproj` でも同じ場所に出る。

## 受け入れ条件

| # | 条件 | 検証方法 |
| --- | --- | --- |
| A1 | ハーネスに Etched Saber 専用の名前と定数が残っていない | 表の下の A1 のコマンド（Git Bash）の終了コードが 1 |
| A2 | 削除した CLI 引数への参照が、過去の記録と本タスクのフォルダーの外に残っていない | 表の下の A2 のコマンド（Git Bash）の終了コードが 1 |
| A3 | 合格した実機の結果 JSON の `assertions` のキーが、設計 2 の 22 個と過不足なく一致し、すべて `true` | 実機 D1〜D4 と D7。表の下の A3 のスクリプトで確認 |
| A4 | 4 本の作例が、新しい配置とビルド出力で実機の検証に合格する | 実機 D1〜D4（`ok: true`、`exitCode: 0`） |
| A5 | Etched Saber の全体作例で、`on frame` の左右差と柄の縞が汎用の判定で確かめられている | 実機 D4。表の下の A5 のスクリプトで確認 |
| A6 | 不正な入力は終了コード 2 で、標準のセイバーへ戻ったことを結果から確かめられる | 実機 D5（`exitCode: 2`、`observed.standardFallbackShown` が `true`、`assertions.expectedDefinitionOpened` が `false`） |
| A7 | 存在しない部品名の `-RequirePixels` は終了コード 1 になる | 実機 D6 |
| A8 | `Watch.ps1` が新しい引数で動く | 実機 D7（`exitCode: 0`） |
| A9 | `src/` と `tests/` の追跡ファイルが Rust（`.rs`）だけになり、C# のプロジェクトがすべて `mod/` にある | 表の下の A9 のコマンド（Git Bash） |
| A10 | 製品 Mod の `.cs`・`Surface.shader`・`manifest.json` が内容を変えずに移動している | Git Bash で `git diff -M --name-status <基点コミット> HEAD -- src/BeatSaberMod src/Interop src/Unity src/Shaders mod/ScriptSaber` の、`ScriptSaber.csproj` と `.gitignore` 以外の行がすべて `R100` |
| A11 | 移動・変更した旧パスと `--target-dir target` への参照が、過去の記録と本タスクのフォルダーの外に残っていない | 表の下の A11 のコマンド（Git Bash）の終了コードが 1 |
| A12 | 最終確認の後、旧ビルド出力の場所が存在せず、新しい場所に出力がある。作業ツリーに追跡外のファイルがない | 表の下の A12 のコマンド（PowerShell） |
| A13 | 全体確認が通る | `full`、`desktop-test`、`web-harness` |

A1 のコマンド（Git Bash。`|` を含むため）：

```bash
git grep -n -i -E 'etched|grip ?stripe|collar|ribrest|2863AD|275D88|465369|C7A67A|52F4FF|80E8F2' -- mod/ScriptSaber.TestHarness tools/TestHarness
```

A2 のコマンド（Git Bash）：

```bash
git grep -n -E 'ExpectEtchedSaberFull|ExpectedBoundsMm|ExpectedHandle(BoundsMm|Color|Emission)|ExpectedBlade(BaseMinMm|EndScale)|Require(Blade|Handle)Pixels|[-$]Expected(Color|Emission)([^A-Za-z]|$)' -- . ':!tasks/done' ':!tasks/example' ':!tasks/active/T005-generic-harness-and-layout'
```

A3 のスクリプト（PowerShell。`<runId>` は各ケースの値）：

```powershell
$gates = 'inputMatchesRequest','noGameErrors','expectedDefinitionOpened','motionFrames','motionTimingRecorded',
  'motionViews','motionPhasesMatched','gameBladeTracking','motionTrajectory','allFramesReplacementShown',
  'replacementRendererCounts','allFramesPartPresence','allFramesPartGeometry','allFramesPartPlacement',
  'allFramesPartMaterial','allFramesPartSurface','handSpeedsDiffer','requiredPartPixelsMeasured',
  'allFramesStripeContrast','allFramesStockTrails','allFramesCustomTrails','customTrailMeasurements'
$result = Get-Content -Raw -Encoding utf8 "target\harness\runs\<runId>\result.json" | ConvertFrom-Json
$keys = @($result.assertions.PSObject.Properties.Name)
if (Compare-Object ($keys | Sort-Object) ($gates | Sort-Object)) { throw 'gate set differs' }
if (@($result.assertions.PSObject.Properties | Where-Object { $_.Value -ne $true }).Count) { throw 'gate failed' }
```

A5 のスクリプト（PowerShell。D4 の `runId`）：

```powershell
$result = Get-Content -Raw -Encoding utf8 "target\harness\runs\<runId>\result.json" | ConvertFrom-Json
$part = { param($side, $name) @($side.parts | Where-Object { $_.name -ceq $name })[0] }
$differ = @($result.frames | Where-Object {
  (& $part $_.left 'body').expectedColor -cne (& $part $_.right 'body').expectedColor -and
  (& $part $_.left 'rib').expectedColor -cne (& $part $_.right 'rib').expectedColor })
if ($differ.Count -eq 0) { throw 'no frame with different body and rib colors between hands' }
foreach ($frame in $result.frames) { foreach ($side in $frame.left, $frame.right) {
  $handle = & $part $side 'handle'
  if (-not $handle.stripes.applicable -or -not $handle.stripes.matches) { throw 'handle stripes not verified' }
} }
```

A9 のコマンド（Git Bash）：次の 2 つの出力が、それぞれ空と、3 行（`mod/InteropSmoke/InteropSmoke.csproj`、`mod/ScriptSaber.TestHarness/ScriptSaber.TestHarness.csproj`、`mod/ScriptSaber/ScriptSaber.csproj`）。

```bash
git ls-files src tests | grep -v '\.rs$'
git ls-files '*.csproj'
```

A11 のコマンド（Git Bash）：

```bash
git grep -n -E '(src|tests)[/\\](BeatSaberMod|Interop|Unity|Shaders|ScriptSaber\.TestHarness|InteropSmoke)|tools/Studio/(desktop/)?target|--target-dir target' -- . ':!tasks/done' ':!tasks/example' ':!tasks/active/T005-generic-harness-and-layout'
```

A12 のコマンド（PowerShell。最終確認の直後に実行する）：

```powershell
$old = 'tools\Studio\target','tools\Studio\desktop\target','src\BeatSaberMod','tests\InteropSmoke','tests\ScriptSaber.TestHarness'
if ($old | Where-Object { Test-Path $_ }) { throw 'old output or project directory remains' }
if (Get-ChildItem mod -Recurse -Directory | Where-Object { $_.Name -in 'bin','obj' }) { throw 'bin/obj under mod' }
foreach ($path in 'target\dotnet','target\wasm\wasm32-unknown-unknown\release\studio_wasm.wasm') { if (-not (Test-Path $path)) { throw "missing $path" } }
if (git status --porcelain) { throw 'working tree not clean' }
```

## 検証レベル

- 最終確認：`full` ＋ `desktop-test` ＋ `web-harness` ＋ `device`
- 実機（`device`）：D1 は単発、D2〜D7 は同じ常駐セッションで実行する。`-InputPath` の一時ファイルは `target/harness/t005/` に置く。

```powershell
$harness = '.\tools\TestHarness'
$instance = '.\target\harness\instance'
$inputs = Join-Path $PWD 'target\harness\t005'
New-Item -ItemType Directory -Path $inputs -Force | Out-Null
$invalid = Join-Path $inputs 'invalid-width.scriptsaber'
'blade { let body = box(0mm, 32mm, 700mm).move(z = 350mm) }' | Set-Content -LiteralPath $invalid -Encoding ascii
$watched = Join-Path $inputs 'watched.scriptsaber'
Copy-Item .\examples\compact-prism-core.scriptsaber $watched -Force

# D1：既定入力（compact-prism-core）。ビルド・配置・起動・終了を含む単発
& "$harness\Run.ps1" -BeatSaberDir $instance -RequirePixels blade.body

$session = & "$harness\Start.ps1" -BeatSaberDir $instance | ConvertFrom-Json
try {
    # D2：刃と柄（固定色・発光倍率・line トレイル）
    & "$harness\RunCase.ps1" -SessionId $session.sessionId -InputPath .\examples\blade-and-grip.scriptsaber -RequirePixels blade.body,grip.body
    # D3：押し出した刃
    & "$harness\RunCase.ps1" -SessionId $session.sessionId -InputPath .\examples\etched-blade.scriptsaber -RequirePixels blade.body
    # D4：Etched Saber の全体作例
    & "$harness\RunCase.ps1" -SessionId $session.sessionId -InputPath .\examples\etched-saber.scriptsaber -RequirePixels blade.body,blade.rib,grip.handle
    # D5：不正な入力（exitCode 2）
    & "$harness\RunCase.ps1" -SessionId $session.sessionId -InputPath $invalid
    # D7：監視（1 回で終了）
    & "$harness\Watch.ps1" -SessionId $session.sessionId -InputPath $watched -RequirePixels blade.body -MaxRuns 1
    # D6：存在しない部品名（exitCode 1）。ゲーム側のエラーで終わるため最後に実行する
    & "$harness\RunCase.ps1" -SessionId $session.sessionId -RequirePixels blade.missing
} finally {
    & "$harness\Stop.ps1" -SessionId $session.sessionId
}
```

- 期待する終了コード：D1〜D4 と D7 は 0、D5 は 2、D6 は 1。
- D1〜D4 と D7 は A3 のスクリプトで、D4 は A5 のスクリプトでも確認する。
- 各ケースの `runId` と結果 JSON の場所を REPORT に書く。

## 実装ルール（このタスク固有）

- 汎用化の途中のステップ（PLAN の S1〜S6）では、実機の合格を求めない。各ステップの終わりに `cs-build` が通ればよい。実機の合格は S7 と S13 で確かめる。
- S7 で実機が不合格のときは、まず結果 JSON の定量値で原因を切り分ける。製品 Mod の不具合と判断した場合は、製品 Mod を直さずに BLOCKED に記録する（このタスクは製品 Mod の挙動を変えない）。
- 縞の判定の閾値（設計 4）を変えてはならない。Etched Saber の柄で合格しないときは、標本の選び方の不具合を直す。3 回直しても合格しなければ BLOCKED に記録する。
- 改名・移動は `git mv` で行い、履歴を追えるようにする。
