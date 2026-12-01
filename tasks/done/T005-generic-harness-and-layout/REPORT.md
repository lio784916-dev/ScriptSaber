# REPORT T005

実装の各回の終わりに追記する。

## 第 1 回（2026-12-01、e5de4ee..c4722c2 と REPORT のコミット）

### やったこと

- S1：`SaberExpectation` を新設し、試行の入力をコアで開いて部品・メッシュ・材質・表面・`on frame`・トレイルの期待値を組み立てる。`-RequirePixels` の解釈と `observed.expectedParts`・`requirePixels`、ゲート `expectedDefinitionOpened` を足した。
- S2：観測を部品単位（`PartObservation`・`SaberObservation`・`PixelRegion`）に置き換え、`allFramesReplacementShown`・`replacementRendererCounts`・`allFramesPartPresence`・`allFramesPartGeometry`・`allFramesPartPlacement` を実装した。旧観測型（`MeshObservation`・`HandleObservation`・`NamedMeshObservation`・`CylinderExpectation`）と依存する旧ゲート、`BladeProfileExpectation`・`EtchedSaberExpectation` を削除した。
- S3：`MaterialExpectation` に改名し、部品の基本材質と各フレーム・各手の実測速度での `FrameProgram.Evaluate` から期待色を求める。`allFramesPartMaterial`・`handSpeedsDiffer`・`requiredPartPixelsMeasured` を実装し、トレイルの色の期待値を同じ計算へ一本化した。CLI の期待値の引数を `-RequirePixels` に置き換え、要求 JSON を更新した。
- S4：`MeshSurface` から設計 3 の表面プロパティを求め、`parts[].surface`（`observed`・`expected`・`matches`）とゲート `allFramesPartSurface` を実装した。
- S5：`GripStripeProbe` を `StripeProbe` に置き換え、設計 4 の標本選び（等値線分・面法線・1 画素の端・0.5 mm の遮蔽）と合格条件、ゲート `allFramesStripeContrast` を実装した。
- S6：`Common.ps1` の結果検査を設計 6 に書き換え、`docs/test-harness.md` と `tasks/COMMANDS.md` を新しい判定と `-RequirePixels` に合わせた。
- S7：移動前の配置で実機 D1〜D7 を実行し、すべて期待どおりの終了コードとゲートになった。
- S8〜S9：製品 Mod を `mod/ScriptSaber`、TestHarness を `mod/ScriptSaber.TestHarness`、InteropSmoke を `mod/InteropSmoke` に `git mv` で移し、csproj・sln・配置元・文書のパスを直した。
- S10：`Directory.Build.props` で C# の出力を `target/dotnet/bin/<プロジェクト>/release/` にそろえた。
- S11〜S12：`.cargo/config.toml` で Cargo の出力をルートの `target/` に、`build-wasm.mjs` で WASM を `target/wasm` にそろえた。
- S13：新しい配置で実機 D1〜D7 と A9〜A12 を確認した。

### ステップの結果

| ステップ | 結果 | コミット |
| --- | --- | --- |
| S1 | 完了 | a0705de |
| S2 | 完了 | a7e4cc9 |
| S3 | 完了 | 2b69128 |
| S4 | 完了 | 79ae19a |
| S5 | 完了 | 2f4b8b5 |
| S6 | 完了 | 675dac3 |
| S7 | 完了 | 9fae703 |
| S8 | 完了 | d171db6, 24eeb8c, 2133f78 |
| S9 | 完了 | 2e088bf |
| S10 | 完了 | 55f79c1 |
| S11 | 完了 | 867143d |
| S12 | 完了 | c4722c2 |
| S13 | 完了 | REPORT と同じコミット |

### 最終確認

| チェック | 結果 | 備考（runId、ログの場所） |
| --- | --- | --- |
| `doc-links` | 合格 | `tools/CheckDocLinks.ps1` は fenced code block のリンクを無視するよう直した（DECISIONS D7） |
| `core-test` | 合格 | |
| `core-lint` | 合格 | |
| `studio-test` | 合格 | 作業ツリーで `examples/etched-saber.scriptsaber` が CRLF になっていたため 1 件不合格になった。コミット済みの LF の内容へ戻して合格 |
| `studio-lint` | 合格 | |
| `web-test` | 合格 | |
| `cs-build` | 合格 | |
| `interop` | 合格 | |
| `desktop-test` | 合格 | |
| `web-harness` | 合格 | `target/web-harness/runs/f32e19f4-a9ed-4115-9fdd-e5bb2f2dff4b`（75 ゲート） |
| A1 | 合格（終了コード 1） | `mod/ScriptSaber.TestHarness tools/TestHarness` に一致なし |
| A2 | 合格（終了コード 1） | |
| A9 | 合格 | `src`・`tests` の追跡ファイルは `.rs` のみ。csproj は `mod/` の 3 本 |
| A10 | 合格 | 製品 Mod の移動は `ScriptSaber.csproj` 以外すべて `R100` |
| A11 | 合格（終了コード 1） | |
| A12 | 合格 | 旧出力なし、`mod` に `bin`・`obj` なし、`target/dotnet` と WASM あり、作業ツリーはクリーン |
| A13 | 合格 | `full`、`desktop-test`、`web-harness` |

実機（S7、移動前の配置、PID 88932 と常駐セッション `fc323794da1a4a2b8c5621eed7875b30`）：

| ケース | runId | 終了コード |
| --- | --- | --- |
| D1（compact-prism-core、単発） | `2a948e40f0aa423d9958ccdac5c1aae2` | 0 |
| D2（blade-and-grip） | `88731bf93c8845b593ddd759330a2b57` | 0 |
| D3（etched-blade） | `781c751bfc9f47f3a4f6dd6ee55086e0` | 0 |
| D4（etched-saber） | `c197e4cf758b43428ee50f49c79d468a` | 0 |
| D5（不正入力） | `b3e46418007d4a76a9e03ffaa3a5a6fb` | 2 |
| D6（存在しない部品名） | `75e01d1ba0814098b869e4b233addef1` | 1 |
| D7（監視、1 回） | `3f5653417b7042f49bd41367fdb38e4c` | 0 |

実機（S13、新しい配置とビルド出力、単発 PID 14896・最終 7b18…、常駐セッション `00ee716be82d43a1aa24d932cfb4087d`、PID 91276）：

| ケース | runId | 終了コード |
| --- | --- | --- |
| D1（単発） | `4be12c48788346f882eeb19717ada75c`、最終 `7b18399e151e44caa996b73562f84fab` | 0 |
| D2（blade-and-grip） | `4aa1d1d4fa9f47398939bff959e7332d` | 0 |
| D3（etched-blade） | `72ac666622314c349aafdb5a0a9a3dea` | 0 |
| D4（etched-saber） | `74671fcc0a054ff795f965a46117c48a` | 0 |
| D5（不正入力） | `29343e9be6db4a83b0ccdee066afdf1b` | 2 |
| D6（存在しない部品名） | `0e807526be7a47f1a05f31ba911966f0` | 1 |
| D7（監視、1 回） | `4aa809d7338d456ab93a4038da5de0e4` | 0 |

A3 は各 D1〜D4・D7 の `assertions` が設計 2 の 22 個と一致し、すべて `true`。A5 は D4 で 6/6 フレームが左右で `body`・`rib` の期待色が異なり、柄の縞は全フレーム両手で 11 組を測定し、すべて 0.035 以上の差があった。A6 は D5 で `standardFallbackShown = true`、`expectedDefinitionOpened = false`。

### 変更ファイル

- `.cargo/config.toml`（新規）、`Directory.Build.props`（新規）：Cargo と C# の出力先。
- `.gitignore`：旧ビルド出力の行を削除。
- `README.md`、`ScriptSaber.sln`、`docs/pc-mod.md`、`docs/rendering-contract.md`、`docs/studio-cli.md`、`docs/studio-desktop.md`、`docs/studio-web.md`、`docs/test-harness.md`、`docs/windows-interop.md`、`tasks/COMMANDS.md`、`tasks/HANDOFF.md`：移動と出力先、`-RequirePixels`、判定の原則。
- `mod/ScriptSaber/`（旧 `src/BeatSaberMod/`・`src/Interop/`・`src/Unity/`・`src/Shaders/`）：無変更で移動。`ScriptSaber.csproj` だけパスを修正。
- `mod/ScriptSaber.TestHarness/`（旧 `tests/ScriptSaber.TestHarness/`）：`SaberExpectation.cs`・`PartObservation.cs`・`StripeProbe.cs`（新規）、`MaterialExpectation.cs`・`SaberObservation.cs`・`PixelRegion.cs`（改名）、`SurfaceObservation.cs`・`MotionCapture.cs`・`HarnessRun.cs` の判定、`ScriptSaber.TestHarness.csproj` の参照。`BladeMaterialExpectation.cs`・`BladeProfileExpectation.cs`・`EtchedSaberExpectation.cs`・`GripStripeProbe.cs`・`MeshObservation.cs`・`BladeObservation.cs`・`BladePixelRegion.cs`・`SurfaceObservation.cs`（旧）を削除。
- `mod/InteropSmoke/`（旧 `tests/InteropSmoke/`）：リンク先のパス。
- `tools/TestHarness/Common.ps1`・`Run.ps1`・`RunCase.ps1`・`Watch.ps1`・`Resident.ps1`：`-RequirePixels`、結果検査、配置元。
- `tools/BuildSurfaceShader.ps1`、`tools/CheckDocLinks.ps1`、`tools/Studio/web/scripts/build-wasm.mjs`、`tools/Studio/web/src/surface-shader.ts`：パスと WASM の出力先、コードブロックの除外。
- `tasks/active/T005-generic-harness-and-layout/`：PROGRESS、DECISIONS、REPORT。

### 未完了・BLOCKED

なし。

補足：`examples/etched-saber.scriptsaber` の作業ツリーが CRLF になっていた（差分なし）ため、コミット済みの LF へ戻した。`mod/` の下の `bin`・`obj` は、C# の設計時ビルド（エディターの言語サーバー）が `UseArtifactsOutput` を適用しないため一時的に作られることがある。最終確認の前に削除した。
