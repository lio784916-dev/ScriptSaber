# TestHarness CLI

Windows x64 の Beat Saber 1.40.8、BSIPA 4.3.6、BeatSaberMarkupLanguage 1.12.5 を使う。Windows 向けの Rust MSVC ツールチェーン、Visual Studio の C++ ビルドツール、.NET 8 SDK、.NET Framework 4.7.2 Targeting Pack、Unity Editor 2022.3.22f1 を用意する。[シェーダーのビルド手順](pc-mod.md)

BSIPA と BeatSaberMarkupLanguage を導入したゲームのコピーを検証専用に用意し、Steam の `steamapps\common` 以外のローカルドライブに置く。ジャンクションやシンボリックリンクを経由しないパスを指定する。ゲームを終了した状態で、リポジトリのルートから Windows PowerShell で実行する。

```powershell
$harnessDir = 'C:\path\to\ScriptSaber-TestHarness\1.40.8'
Set-Content -LiteralPath (Join-Path $harnessDir '.scriptsaber-harness-instance') `
    -Value 'ScriptSaber Test Harness' -Encoding ascii

powershell -NoProfile -ExecutionPolicy Bypass -File .\tools\TestHarness\Run.ps1 `
    -BeatSaberDir $harnessDir
```

`Run.ps1` は Rust DLL と `ScriptSaber.sln` をビルドし、検証用コピーに Mod DLL、Rust DLL、固定曲、`UserData\ScriptSaber\active.scriptsaber` を配置する。ゲームを FPFC で起動し、ケース完了後に自分が起動したプロセスの終了を確認する。起動準備は `-ReadyTimeoutSeconds`（既定 180 秒）、ケース実行は `-CaseTimeoutSeconds`（既定 60 秒）で待機期限を指定できる。

## ゲーム内の選択と調整値の復元

```powershell
& .\tools\TestHarness\Run.ps1 -BeatSaberDir $harnessDir -MenuCheck Save
& .\tools\TestHarness\Run.ps1 -BeatSaberDir $harnessDir -MenuCheck Restore
```

`Save` はソロの選曲画面左にある `Mods` → `ScriptSaber` タブの操作を使い、専用のセイバーを選び、幅を既定の 30 mm から 40 mm に変えて保存する。`Restore` は検証用コピーの設定を引き継いで新しいプロセスを起動し、メニュー上の選択と調整値を確認する。どちらも別名のセイバーが通常ソロプレイで使われ、両手の実メッシュの幅が 40 mm になることを確認する。保存前の調整値でメニューのプレビューが生成されることを確認する。タブを離れると標準ポインターが戻り、開き直すとプレビューが再表示されることと、その間レーザーが有効なままであることを両方のケースで確認する。結果の `observed.menuCheck` に操作、宣言順の調整値、ボタンとグループの横・縦の実測間隔を、`observed.menuCheck.preview` に部品数、プレビューの再表示とレーザーの維持を記録する。各回の PID は CLI の出力で照合できる。両方のコマンドに `-InputPath .\examples\parameter-lab.scriptsaber` を追加すると、全 5 型の作例で保存・復元を検証する。

通常の `Run.ps1` と `Start.ps1` は入力の差し替えに `active.scriptsaber` を使う。専用コピーに既存の選択設定があれば成果物ディレクトリの `previous-settings.json` に保存し、起動前に選択を初期化する。

## 判定の原則

ハーネスは「製品 Mod が、コアの定義どおりにゲーム内で描くか」を検証する。寸法・押し出し・`mix` の計算などコア自体の正しさは Rust のテストが担う。ハーネスは人が書いた寸法・色・柄の定数を持たず、検証する入力から期待値を導く。

ハーネスは、試行の入力のバイト列（`input.scriptsaber`）を `SaberDefinitionBuffer` で開き、次のものを期待値にする。

| 期待値 | 取得元 |
| --- | --- |
| 部品の名前・種類（`blade`/`grip`）・順序 | `BuildMeshes()` の並び |
| 部品のメッシュ（頂点の位置・法線・UV、インデックス） | `BuildMeshes()` の `MeshBuffer` |
| 部品の基本材質（色の取得元、sRGB、`emission`） | `BuildMeshes()` の `BladeMaterial` |
| 部品の表面設定 | `BuildMeshes()` の `MeshSurface?` |
| `on frame` の更新色 | `ReadFrameProgram()` の `Evaluate(speed, …)`。各フレーム・各手で、その手の実測速度 `saber.bladeSpeed` を渡す |
| トレイル | `ReadTrails()` |

- 入力を開けない（診断が返る）か部品が 0 個のときは、期待値を `null` とし、部品とトレイルのゲートをすべて `false` にする。不正入力のケースは終了コード 2 のままである。
- 期待値の計算に製品 Mod の変換関数（`SaberVisual.ApplyEmission`、`SaberShaders.Configure` など）は使わない。部品とトレイルの色の期待値は、同じ 1 つの計算（材質の基本色に `emission` を掛け、Bloom 用アルファを決める規則）に一本化する。
- `on frame` が更新した部品は、更新色の sRGB を固定色として扱う（Bloom 用アルファは 0、`emission` は部品の値）。更新がない部品は基本材質のまま。

## 計測と撮影

ハーネスは通常のソロ遷移で固定の無音曲 `ScriptSaber Harness` を開始する。環境は `DefaultEnvironment`、譜面特性は `Standard`、難易度は `Normal`。ノーツ・爆弾・障害物は空で、開始時に固定の照明が点灯する。左右のゲーム内セイバーを固定軌道に沿って動かし、正面と斜めから各 3 位相（0.22、0.50、0.78）のゲーム画面を撮影する。

各フレームにカメラ姿勢、実際のフレーム時刻、左右の刃元・刃先、部品ごとの名前・種類・レンダラー・メッシュ・材質・表面プロパティ・画素・縞を記録する。`on frame` の更新を持つ入力では、左右の手で速度を変えて撮影する。撮影フレームで行うのはスクリーンショットの取得と、その時点でしか取れない状態（セイバー・部品・トレイル・カメラ）の記録だけにし、縞の投影は振りの後に測る。各フレームの `captureWorkMilliseconds` は、撮影フレームで行ったこの処理の所要時間である。フレーム間隔の警告は `warnings` に記録する。

撮影予定のフレームまでに 100 ms 以上のフレーム間隔があった場合は、そのサンプルを撮らずに、同じ視点の振りを最初からやり直す。やり直しは視点ごとに最大 2 回で、その視点で撮ったフレームとスクリーンショットは捨てる。やり直したときは `warnings` に、視点名・撮影予定だったサンプル番号・引っかかったフレーム間隔（ms）・やり直し回数を記録する。上限に達した後はやり直さずに撮影を続ける。タイミングの警告は、採用した試行のフレーム間隔から作る。

入力の既定値は `examples/compact-prism-core.scriptsaber`。入力の変更には `-InputPath` を指定する。期待する寸法・色・柄は CLI の引数ではなく、入力 DSL からコアが決める。

## 判定（ゲート）

結果 JSON の `assertions` には、次の 22 個のゲートが入力によらず常に Boolean で入る。該当する部品がない判定（縞のある部品がないなど）は `true` とする。

| ゲート | 内容 |
| --- | --- |
| `inputMatchesRequest` | 製品 Mod が読んだソースの SHA-256 が、ケースの入力と一致する |
| `noGameErrors` | 実行中にゲーム側のエラーがない |
| `expectedDefinitionOpened` | 入力をコアで開け、部品が 1 個以上ある |
| `motionFrames`、`motionTimingRecorded`、`motionViews`、`motionPhasesMatched`、`gameBladeTracking`、`motionTrajectory` | 6 フレームの撮影、時刻、視点、位相、ゲーム内の刃の追従、軌道 |
| `allFramesReplacementShown` | 全フレームの両手で、期待する全部品のレンダラーが表示され、標準のレンダラーが隠れている |
| `replacementRendererCounts` | シーン全体の置き換えレンダラーが部品数の 2 倍で、各手が部品数と一致する |
| `allFramesPartPresence` | 全フレームの両手で、部品の名前・種類・順序がコアの並びと一致する |
| `allFramesPartGeometry` | 各部品の Unity メッシュがコアのメッシュと一致する（頂点数・インデックス数が等しく、位置・法線・UV の各成分の差が 1e-6 以下、インデックスの並びが同一、すべて有限）。同じ部品は両手・全フレームで同じメッシュのインスタンスを使い、部品ごとにメッシュが異なる |
| `allFramesPartPlacement` | 全フレームの両手の各部品で、投影した全頂点がビューポート内にあり、部品のローカル原点とゲーム内の刃元の距離が 1 mm 以下、ローカル +Z とゲーム内の刃の向きの角度が 0.1° 以下、`lossyScale` の各成分と 1 の差が 1e-4 以下 |
| `allFramesPartMaterial` | 全フレームの両手の各部品で、材質の `_Color` が期待値と一致する。材質とレンダラーのインスタンスは部品ごと・手ごとに異なり（2 × 部品数の種類）、全フレームで変わらない |
| `allFramesPartSurface` | 表面設定がある部品は、シェーダーが `ScriptSaber/Surface` で、14 個の表面プロパティが期待値と一致する。表面設定がない部品は、シェーダーが `ScriptSaber/Surface` でない |
| `handSpeedsDiffer` | `on frame` の更新を持つ入力では、左右の実測速度の差が 0.1 m/s を超えるフレームが 1 つ以上ある。更新がない入力では `true`。入力を開けないときは `false` |
| `requiredPartPixelsMeasured` | `-RequirePixels` で指定した各部品について、全フレームの両手で画素を採取できた。指定がなければ `true` |
| `allFramesStripeContrast` | 縞の判定が適用される各部品が、全フレームの両手で合格する |
| `allFramesStockTrails`、`allFramesCustomTrails`、`customTrailMeasurements` | 標準トレイルの有効/無効、独自トレイルの本数と軌跡、幅と材質色。`customTrailMeasurements` はさらに、`blend` ごとの材質（どちらも `ScriptSaber/Trail` の 2 パスで、Bloom パスの書き込みは `alpha` だけ）、`alpha` の頂点アルファ（`coverage = newness * opacity`）と Bloom 属性、両手をまたぐ `sortingOrder` の遠近順を比較する。`on frame` の単色更新は、各フレーム・各手の実測速度で評価した更新色と Bloom アルファ 0 を比較する。`alpha` の単色材質は `_Color.a = 1` とコアの材質・更新色から求めた UV の Bloom アルファを別々に検証する。全描画断面で幅（`line` は 2 頂点が中心で一致し、単位長の接線と符号付き半幅の差が `width` であること）、時刻と頂点の有限性、頂点とインデックスの数・範囲を確認し、先頭とゲーム内の刃の距離は 1 mm 以下とする。結果には観測サンプル数と描画断面数も記録する。静的 gradient と更新 gradient は各描画断面の年齢で補間した頂点色・Bloom アルファと、`_Color` の emission 倍率を比較する。同じトレイルへの複数更新は最後の更新を比較する。検査対象の黒い平板トレイルと白い不透明部品については画素判定も含む |

トレイルの重なりは、入力が黒の単色平板 1 本（静的な黒、または速度 0 で評価した単色更新が黒、`opacity >= 0.24`）を定義し、`-RequirePixels` に発光倍率 1 の白い無加工部品を含むときに検査する。各フレームではコアが実測速度から導くトレイル色を使う。

トレイルの三角形を画面へ投影して候補画素を選び、視線上の白い部品の手前に黒いトレイルが 1 層ある点を採る。実測サンプル時刻と入力の `duration`、`opacity` から被覆率を補間し、0.24 以上の点を測る。`alpha` は白の線形 RGB に `1 - coverage` を掛け、`additive` は白を期待値とする。表示色空間へ変換して実測 RGB と比較し、全フレームで計 6 点以上、各チャンネルの誤差 0.07 以下を合格とする。座標・被覆率・期待値・実測 RGB を `result.json` の `frames[].trailOverlapPixels` に記録する。トレイルなしの対照は同じ白い部品の `pixels.meanRgb` で確認できる。

## 画素を必須にする（`-RequirePixels`）

`-RequirePixels` は、画素の採取を必須にする部品を `blade.<名前>` か `grip.<名前>` の形で指定する。省略すると空になる。形と重複は CLI が検査し、違反は終了コード 1。コアの部品にない名前は、ゲーム側が要求の不正として扱い、終了コード 1 になる。

```powershell
& .\tools\TestHarness\Run.ps1 -BeatSaberDir $harnessDir -RequirePixels blade.body
& .\tools\TestHarness\RunCase.ps1 -SessionId $session.sessionId `
    -InputPath .\examples\blade-and-grip.scriptsaber -RequirePixels blade.body,grip.body
```

結果 JSON の `frames[].left.parts` と `frames[].right.parts` には、部品ごとに `pixels`（`sampleCount`、`whitePixelCount`、`meanRgb`、`meanLuma`）が入る。`meanLuma` は PNG の RGB コード値から求める 0〜1 の明るさ指標。`whitePixelCount` は全チャンネルが 255 に達したサンプル数で、`sampleCount` と併せて読む。

## 縞の判定

表面設定に `Stripes` があり、2 色の明るさの差（sRGB バイト ÷ 255 に Rec.709 の係数を掛けた和）が 0.1 以上の部品だけが対象になる。それ以外の部品は `stripes.applicable = false` を記録し、対象から外れる。

- 縞の軸の UV 座標を `c`、`repeat` を `n` とする。メッシュの `c` の範囲に含まれる各周期 `k` について、第 1 色の中央 `(k + 0.25) / n` と第 2 色の中央 `(k + 0.75) / n` を 1 組にする。
- 目標の `c` を含む三角形の等値線分の中点を候補にし、面法線とカメラへの向きの内積が最大で 0.5 以上の点を選ぶ。ビューポートの端から 1 画素以内の点と、両手の置き換え部品のほかの三角形に 0.5 mm を超えて手前で遮られる点は除く。
- 選んだ点の 3 × 3 画素の平均輝度を測る。測定できた組が `min(6, 周期の総数)` 組以上、期待する向きに 0.035 以上の差がある組が測定できた組の 2/3 以上（切り上げ）、平均の差が 0.04 以上なら合格とする。

結果 JSON の `parts[].stripes` には `applicable`、`requiredPairs`、`pairs`、`contrastingPairs`、`lightLuma`、`darkLuma`、`matches` が入る。

## 同一プロセスでの再読み込み

`Start.ps1` はビルド・配置して待機中のゲームを起動し、`sessionId` と `processId` を返す。`RunCase.ps1` は毎回新しい `runId` を割り当て、入力のバイト列をその試行の `input.scriptsaber` に保存してから検証用コピーの `active.scriptsaber` を差し替える。製品 Mod が実際に読み込んだソースの SHA-256 を結果に記録する。ゲームはケースを終えるとメニューに戻り、次のケースを待つ。DSL のアサーション不合格後も同じセッションで続けられる。`Stop.ps1` は開始時の PID・起動時刻・実行ファイルを照合し、そのプロセスの終了を確認する。DLL の変更を検証する場合は `Stop.ps1` が終了を確認してから `Start.ps1` を実行する。

DLL の変更を単発で再検証する場合は、起動中の検証用セッションを指定して 1 コマンドで停止、再ビルド、再配置、検証まで実行できる。セッションが指定先の検証用コピーに属し、正常終了を確認できた場合にビルドを開始する。

```powershell
& .\tools\TestHarness\Run.ps1 -BeatSaberDir $harnessDir -RestartSessionId $session.sessionId
```

次の例では正常、不正、別の正常入力の順に試す。3 件の結果の `processId` は一致し、`runId` はすべて異なる。

```powershell
$harness = '.\tools\TestHarness'
$inputs = Join-Path $PWD 'target\harness'
New-Item -ItemType Directory -Path $inputs -Force | Out-Null
$invalidInput = Join-Path $inputs 'invalid-width.scriptsaber'
$editedInput = Join-Path $inputs 'edited-size.scriptsaber'

@'
blade { let body = box(0mm, 32mm, 700mm).move(z = 350mm) }
'@ | Set-Content -LiteralPath $invalidInput -Encoding ascii
@'
blade { let body = box(48mm, 28mm, 650mm).move(z = 325mm) }
'@ | Set-Content -LiteralPath $editedInput -Encoding ascii

$session = & "$harness\Start.ps1" -BeatSaberDir $harnessDir | ConvertFrom-Json
if (-not $session.ok) { throw $session.message }
try {
    & "$harness\RunCase.ps1" -SessionId $session.sessionId -RequirePixels blade.body
    & "$harness\RunCase.ps1" -SessionId $session.sessionId -InputPath $invalidInput
    & "$harness\RunCase.ps1" -SessionId $session.sessionId -InputPath $editedInput -RequirePixels blade.body
} finally {
    & "$harness\Stop.ps1" -SessionId $session.sessionId
}
```

期待するケース終了コードは順に 0、2、0。不正入力では結果の `observed.standardFallbackShown` と、製品 Mod の診断をログで確認する。正常入力では `observed.appliedInputSha256` が対象のスナップショットに一致する。

## ファイルを監視する

起動済みのセッションを指定し、編集用の DSL ファイルを監視する。検証用コピーの `active.scriptsaber` は CLI が入力の配置先として使うため、監視先には別のファイルを指定する。リンク先が配置先と同じ場合もエラーになる。最初の安定した内容に対して 1 回実行し、その後はバイト列が変わり、既定 350 ms の間同じ内容を観測したときに実行する。ケース実行中に保存が続いた場合は、実行後に観測した最新の安定した内容を使う。保存中に一時的に消えたファイルは再出現を待つ。`-DebounceMilliseconds` で待機間隔を調整できる。

```powershell
$session = & "$harness\Start.ps1" -BeatSaberDir $harnessDir | ConvertFrom-Json
if (-not $session.ok) { throw $session.message }
try {
    & "$harness\Watch.ps1" -SessionId $session.sessionId -InputPath $editedInput `
        -RequirePixels blade.body -MaxRuns 2
} finally {
    & "$harness\Stop.ps1" -SessionId $session.sessionId
}
```

この例では、初回の結果が出たらエディターでファイルを変更して保存する。`-MaxRuns` は初回を含むケース数の上限で、省略すると監視を続ける。監視は Ctrl+C、別の PowerShell からの `Stop.ps1`、通信・実行エラー、または同じ判定項目の 3 回連続不合格で終了する。通信の待機期限を超えたケースの要求がまだ残っている間は、完了を確認するまで次のケースを受け付けない。監視を終えたセッションは `Stop.ps1` で終了する。

## 結果と成果物

標準出力に `runId`、`runDirectory`、`phase`、`exitCode` を含む JSON がケースごとに 1 件出る。監視モードは各ケースについて改行区切りで出力する。

| 終了コード | 意味 |
| --- | --- |
| 0 | アサーションに合格し、成果物を照合できた |
| 2 | アサーションに不合格 |
| 1 | セットアップ、ビルド、起動、通信、ハーネスの実行、または待機期限で失敗 |

`result.json` の `observed.expectedParts` には、コアから得た部品の一覧（名前、種類、頂点数、インデックス数、境界、色の取得元、色、`emission`、`on frame` の有無、表面の期待値）が入る。`observed.requirePixels` は要求の値。`frames[]` には視点・位相・フレーム番号・フレーム間隔・撮影処理の所要時間 `captureWorkMilliseconds`・カメラ姿勢が入る。`frames[].left.parts` と `frames[].right.parts` には、部品ごとの名前・種類、レンダラー・メッシュ・材質のインスタンス ID、表示、ビューポート内かどうか、形状の一致、刃元からのずれ、向きのずれ、拡大率のずれ、シェーダー、材質の RGBA、期待色、表面の観測値と期待値、画素、縞が入る。CLI は合格した結果について、これらをコアの期待値と照合する。

試行ごとに `target/harness/runs/<runId>/` を作る。`result.json` にアサーションと観測値、`harness.log` にケースの実行経過が入る。正面は `front-01.png`、`frame.png`、`front-03.png`、斜めは `oblique-01.png`、`oblique-02.png`、`oblique-03.png`。互換用の `frame.png` は正面の第 2 位相。CLI は最後に公開された `done.json` で試行 ID と成果物一覧を照合し、常駐時はセッション ID とプロセス ID も照合する。外観確認では先に `result.json` の定量判定を確認し、合格した試行に対応する PNG だけを開く。

`Run.ps1` のビルド・プロセスログは試行ディレクトリに入り、常駐時のログは `target/harness/sessions/<sessionId>/` に入る。`cargo.log` と `dotnet.log` はビルドログ。`unity.log`、`game.stdout.log`、`game.stderr.log`、取得できた場合の `bsipa.log` はゲームの起動から終了までの記録。ハーネス実行エラーは `error.json`、CLI が失敗した試行の詳細と成果物の欠落は `diagnostics.json` を参照する。

通常の外観確認は、撮影した PC のゲーム画面と計測結果で完了とする。左右眼の描画差、立体視での奥行き、装着時の操作感など、具体的な VR 固有の懸念がある場合に、ヘッドセットの手順を参照する。[VR 固有の懸念をヘッドセットで確認する](pc-mod.md#vr-固有の懸念をヘッドセットで確認する)
