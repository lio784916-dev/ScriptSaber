# TestHarness CLI

Windows x64 の Beat Saber 1.40.8 と BSIPA 4.3.6 を使う。Windows 向けの Rust MSVC ツールチェーン、Visual Studio の C++ ビルドツール、.NET 8 SDK、.NET Framework 4.7.2 Targeting Pack、Unity Editor 2022.3.22f1 を用意する。[シェーダーのビルド手順](pc-mod.md)

BSIPA を導入したゲームのコピーを検証専用に用意し、Steam の `steamapps\common` 以外のローカルドライブに置く。ジャンクションやシンボリックリンクを経由しないパスを指定する。ゲームを終了した状態で、リポジトリのルートから Windows PowerShell で実行する。

```powershell
$harnessDir = 'C:\path\to\ScriptSaber-TestHarness\1.40.8'
Set-Content -LiteralPath (Join-Path $harnessDir '.scriptsaber-harness-instance') `
    -Value 'ScriptSaber TestHarness' -Encoding ascii

powershell -NoProfile -ExecutionPolicy Bypass -File .\tools\TestHarness\Run.ps1 `
    -BeatSaberDir $harnessDir
```

`Run.ps1` は Rust DLL と `ScriptSaber.sln` をビルドし、検証用コピーに Mod DLL、Rust DLL、固定曲、`UserData\ScriptSaber\active.scriptsaber` を配置する。ゲームを FPFC で起動し、ケース完了後に自分が起動したプロセスの終了を確認する。起動準備は `-ReadyTimeoutSeconds`（既定 180 秒）、ケース実行は `-CaseTimeoutSeconds`（既定 60 秒）で待機期限を指定できる。

### 計測と撮影

ハーネスは通常のソロ遷移で固定の無音曲 `ScriptSaber Harness` を開始する。環境は `DefaultEnvironment`、譜面特性は `Standard`、難易度は `Normal`。ノーツ・爆弾・障害物は空で、開始時に固定の照明が点灯する。左右のゲーム内セイバーを固定軌道に沿って動かし、正面と斜めから各 3 位相（0.22、0.50、0.78）のゲーム画面を撮影する。各フレームにカメラ姿勢、実際のフレーム時刻、左右の刃元・刃先、メッシュ ID、ビューポート内の範囲を記録する。運動軌道、左右の描画、描画メッシュの刃元・刃軸とゲーム内の刃との一致、同一メッシュ、寸法、有限な頂点、ゲーム内エラーの有無が合否に入る。フレーム間隔の警告は `warnings` に記録する。

入力の既定値は `examples/compact-prism-core.scriptsaber`。入力の変更には `-InputPath` を指定する。寸法の既定値は 52 × 32 × 700 mm で、許容差は 0.1 mm。別の寸法を検証する場合は `-ExpectedBoundsMm @(48, 28, 650)` のように期待値を X、Y、Z の順で明示する。頂点数は 24、インデックス数は 36 を期待する。

### 輪郭を押し出した刃を検証する

輪郭を使う場合は、`-ExpectedBoundsMm` に刃元の X・Y 寸法と刃の長さ Z を指定する。`-ExpectedBladeBaseMinMm` に刃元輪郭の X・Y の最小座標、`-ExpectedBladeEndScale` に刃先の倍率を指定する。同じ引数を `Run.ps1`、`RunCase.ps1`、`Watch.ps1` で使える。

```powershell
& .\tools\TestHarness\Run.ps1 -BeatSaberDir $harnessDir `
    -InputPath .\examples\etched-blade.scriptsaber `
    -ExpectedBoundsMm @(40, 11, 700) -ExpectedBladeBaseMinMm @(-20, -5) `
    -ExpectedBladeEndScale 0.15 -ExpectedColor '#A4ADB9' -ExpectedEmission 1.15 -RequireBladePixels
```

検証では三角形の構成と、各手・各フレームで実測した刃元と刃先の断面境界を確認する。刃元の輪郭の各辺を指定倍率で縮め、刃先の輪郭とも照合する。この作例の刃元の Y は −5〜6 mm、刃先は −0.75〜0.9 mm。結果 JSON には断面ごとの境界と、幅・高さから求めた実測倍率が入る。DSL から `endScale` を省略した入力は、CLI の期待値を `1` として同じ方法で確認できる。

### Etched Saber の静的な 4 部品を検証する

```powershell
& .\tools\TestHarness\RunCase.ps1 -SessionId $session.sessionId `
    -InputPath .\examples\etched-saber-static.scriptsaber -ExpectEtchedSaberStatic
```

`-ExpectEtchedSaberStatic` は両手の各フレームで `body`、`rib`、`handle`、`collar` の 4 部品を期待する。刃先の輪郭、各部品の位置・境界・材質、標準トレイルを実測し、削除した `guide` の描画も部品数と名前で検出する。同じスイッチを `Run.ps1` と `Watch.ps1` でも使える。

### トレイルの構成を検証する

ハーネスは検証する入力 DSL を共通コアで開き、期待するトレイル構成（名前、`stock`/`plane`/`line`、パラメーター、色、発光、標準トレイルの有効/無効）を結果 JSON の `observed.expectedTrails` に記録する。入力が不正で Mod が標準セイバーへ戻った場合など期待値を得られない場合は `null` になり、トレイルの 3 項目はすべて `false` になる。

- `allFramesStockTrails` は、`stock` を束縛した入力で両手の標準トレイルレンダラーが有効かつ左右で異なり、束縛しない入力で両手とも無効であることを確認する。
- `allFramesCustomTrails` は、期待した `plane`/`line` の数だけ独自トレイルのレンダラーとメッシュが存在し、スイング中に 2 サンプル以上・20 mm を超える軌跡長で描画されていることを確認する。軌跡長は AABB ではなく、履歴サンプルの追跡点（`plane` は中点、`line` は `z` 点）の隣接間距離の総和で、静止した `plane` が幅だけで通過しない。
- `customTrailMeasurements` は、`plane` の実測幅が `(top - bottom) * 1000`、`line` の実測幅が `width * 1000` と一致し、材質の `_Color` に設定された RGB と Bloom 用アルファが `SaberVisual.ApplyEmission` の期待値（`emission != 1` の固定色とプレイヤー色を含む）と一致することを確認する。

各フレームの `frames[].left.trails` と `frames[].right.trails` には、名前、種類、レンダラー・メッシュのインスタンス ID、サンプル数、実測した軌跡長・幅、材質色 RGBA を記録する。`trail {}` が空の入力では独自トレイルと標準トレイルの両方が無効になる。

### 左右の速度で変わるリブの色を検証する

```powershell
& .\tools\TestHarness\RunCase.ps1 -SessionId $session.sessionId `
    -InputPath .\examples\etched-saber-motion.scriptsaber -ExpectEtchedSaberMotion
```

`-ExpectEtchedSaberMotion` は左右を異なる速さで動かし、各フレームのゲーム内速度から求めたリブの色を実際の材質色と照合する。リブの画素を全フレームで測定し、同じフレームに速度と色が左右で異なることも確認する。同じスイッチを `Run.ps1` と `Watch.ps1` でも使える。

### Etched Saber の表面表現を検証する

```powershell
& .\tools\TestHarness\RunCase.ps1 -SessionId $session.sessionId `
    -InputPath .\examples\design\etched-saber.scriptsaber -ExpectEtchedSaberFull
```

`-ExpectEtchedSaberFull` は各手の実測速度から刃本体とリブの期待色を求め、各フレームの Unity 材質色と照合する。刃本体は 0 m/s で濃い青、8 m/s 以上で明るい水色になる。各部品のシェーダー設定と、両手の柄に実際に描画された縞の明暗も照合する。同じスイッチを `Run.ps1` と `Watch.ps1` でも使える。

鋼材の画素を比較するには、同一セッションで全体作例を 2 回実行し、さらに濃淡ノイズ、法線ノイズ、1 灯目、2 灯目を 1 つずつ無効にした入力を実行する。ノイズは材質チェーンの対応する呼び出しを外し、灯は `intensity = 0.0` にする。各対照はシェーダー設定の項目で不合格になる。次のコマンドは各試行の JSON を照合し、撮り直しによる差と効果による鍔の明度差を比較する。

```powershell
& .\tools\TestHarness\Test-EtchedSurface.ps1 -BaselineRunId $baseline -RepeatRunId $repeat `
    -NoColorNoiseRunId $noColorNoise -NoNormalNoiseRunId $noNormalNoise `
    -NoLight0RunId $noLight0 -NoLight1RunId $noLight1
```

## 同一プロセスでの再読み込み

`Start.ps1` はビルド・配置して待機中のゲームを起動し、`sessionId` と `processId` を返す。`RunCase.ps1` は毎回新しい `runId` を割り当て、入力のバイト列をその試行の `input.scriptsaber` に保存してから検証用コピーの `active.scriptsaber` を差し替える。製品 Mod が実際に読み込んだソースの SHA-256 を結果に記録する。ゲームはケースを終えるとメニューに戻り、次のケースを待つ。DSL のアサーション不合格後も同じセッションで続けられる。`Stop.ps1` は開始時の PID・起動時刻・実行ファイルを照合し、そのプロセスの終了を確認する。DLL の変更を検証する場合は `Stop.ps1` が終了を確認してから `Start.ps1` を実行する。

DLL の変更を単発で再検証する場合は、起動中の検証用セッションを指定して 1 コマンドで停止、再ビルド、再配置、検証まで実行できる。セッションが指定先の検証用コピーに属し、正常終了を確認できた場合にビルドを開始する。

```powershell
& .\tools\TestHarness\Run.ps1 -BeatSaberDir $harnessDir -RestartSessionId $session.sessionId
```

次の例では正常、不正、寸法を変更した正常入力の順に試す。3 件の結果の `processId` は一致し、`runId` はすべて異なる。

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
    & "$harness\RunCase.ps1" -SessionId $session.sessionId
    & "$harness\RunCase.ps1" -SessionId $session.sessionId -InputPath $invalidInput
    & "$harness\RunCase.ps1" -SessionId $session.sessionId -InputPath $editedInput `
        -ExpectedBoundsMm @(48, 28, 650)
} finally {
    & "$harness\Stop.ps1" -SessionId $session.sessionId
}
```

期待するケース終了コードは順に 0、2、0。不正入力では結果の `observed.standardFallbackShown` と、製品 Mod の診断をログで確認する。正常入力では `observed.appliedInputSha256` が対象のスナップショットに一致する。

### 刃の色と発光を比較する

`-ExpectedColor` と `-ExpectedEmission` でケースの期待値を指定する。既定は `context.playerColor` と `1`。たとえば同じ常駐セッションで、左右のゲーム設定色を使う角柱と、両手とも緑で発光倍率 1.5 の角柱を次のように撮影できる。

```powershell
& .\tools\TestHarness\RunCase.ps1 -SessionId $session.sessionId -RequireBladePixels
& .\tools\TestHarness\RunCase.ps1 -SessionId $session.sessionId `
    -InputPath .\examples\green-prism.scriptsaber `
    -ExpectedColor '#40C080' -ExpectedEmission 1.5 -RequireBladePixels
```

全6枚の左右について `frames[].left` と `frames[].right` の `materialRgba` を期待値と照合する。`-RequireBladePixels` は、ゲームのポストエフェクトを通った画面から刃の面内の画素を採取できたことも合格条件に加える。同じ固定色で倍率だけを変え、同じ視点・位相・手の `bladePixels.meanRgb` と `meanLuma` を比較する。`meanLuma` は PNG の RGB コード値から求める 0〜1 の明るさ指標。`whitePixelCount` は全チャンネルが 255 に達したサンプル数で、`sampleCount` と併せて読む。

固定緑の画面上の回帰テストでは、同じセッションで `#40C080` の角柱を倍率 0、1、1.5 で順に撮影する。各回で DSL の `emission` と CLI の `-ExpectedEmission` をそろえ、`-ExpectedColor '#40C080' -RequireBladePixels` を指定する。3 回の `runId` を次のコマンドに渡す。

```powershell
& .\tools\TestHarness\Test-GreenPrism.ps1 -DarkRunId $darkId -BaseRunId $baseId -BrightRunId $brightId
```

両手 × 6 枚すべてで倍率順に画面が明るくなり、倍率 1 と 1.5 で緑成分が最大かつ白画素数が 0 なら終了コード 0。受け入れ条件を満たさない場合は 2、完了した同条件の 3 試行を照合できない場合は 1 を返す。

### 刃と柄を同時に検証する

同じ常駐セッションで、部品ごとの寸法と材質を独立に指定する。次の例では緑の刃と橙色の柄を描画し、両方の内側から画素を採取する。

```powershell
& .\tools\TestHarness\RunCase.ps1 -SessionId $session.sessionId `
    -InputPath .\examples\blade-and-grip.scriptsaber `
    -ExpectedColor '#40C080' -ExpectedEmission 1.5 -RequireBladePixels `
    -ExpectedHandleBoundsMm @(65, 50, 150) `
    -ExpectedHandleColor '#C06030' -ExpectedHandleEmission 0.5 -RequireHandlePixels
```

`-ExpectedHandleBoundsMm` は X・Y・Z の正の長さ（mm）。省略すると柄のないモデルを期待する。リロードを確認するには、続けて柄を持たない入力を実行し、次に元の 2 部品の入力を読み直す。

### ファイルを監視する

起動済みのセッションを指定し、編集用の DSL ファイルを監視する。検証用コピーの `active.scriptsaber` は CLI が入力の配置先として使うため、監視先には別のファイルを指定する。リンク先が配置先と同じ場合もエラーになる。最初の安定した内容に対して 1 回実行し、その後はバイト列が変わり、既定 350 ms の間同じ内容を観測したときに実行する。ケース実行中に保存が続いた場合は、実行後に観測した最新の安定した内容を使う。保存中に一時的に消えたファイルは再出現を待つ。`-DebounceMilliseconds` で待機間隔を調整できる。

```powershell
$session = & "$harness\Start.ps1" -BeatSaberDir $harnessDir | ConvertFrom-Json
if (-not $session.ok) { throw $session.message }
try {
    & "$harness\Watch.ps1" -SessionId $session.sessionId -InputPath $editedInput `
        -ExpectedBoundsMm @(48, 28, 650) -MaxRuns 2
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

試行ごとに `target/harness/runs/<runId>/` を作る。`result.json` にアサーションと観測値、`harness.log` にケースの実行経過が入る。正面は `front-01.png`、`frame.png`、`front-03.png`、斜めは `oblique-01.png`、`oblique-02.png`、`oblique-03.png`。互換用の `frame.png` は正面の第 2 位相。CLI は最後に公開された `done.json` で試行 ID と成果物一覧を照合し、常駐時はセッション ID とプロセス ID も照合する。外観確認では先に `result.json` の定量判定を確認し、合格した試行に対応する PNG だけを開く。

`Run.ps1` のビルド・プロセスログは試行ディレクトリに入り、常駐時のログは `target/harness/sessions/<sessionId>/` に入る。`cargo.log` と `dotnet.log` はビルドログ。`unity.log`、`game.stdout.log`、`game.stderr.log`、取得できた場合の `bsipa.log` はゲームの起動から終了までの記録。ハーネス実行エラーは `error.json`、CLI が失敗した試行の詳細と成果物の欠落は `diagnostics.json` を参照する。

通常の外観確認は、撮影した PC のゲーム画面と計測結果で完了とする。左右眼の描画差、立体視での奥行き、装着時の操作感など、具体的な VR 固有の懸念がある場合に、ヘッドセットの手順を参照する。[VR 固有の懸念をヘッドセットで確認する](pc-mod.md#vr-固有の懸念をヘッドセットで確認する)
