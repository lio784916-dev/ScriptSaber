# TestHarness CLI

Windows x64 の Beat Saber に、[版プロファイル](../../mod/GameVersions.props) の依存条件を満たす BSIPA と BeatSaberMarkupLanguage（BSML）を導入する。Windows 向けの Rust MSVC ツールチェーン、Visual Studio の C++ ビルドツール、.NET 8 SDK、.NET Framework 4.7.2 Targeting Pack、プロファイル指定の Unity Editor を用意する。[シェーダーのビルド手順](pc-mod.md)

BSIPA と BSML を導入したゲームのコピーを検証専用に用意し、Steam の `steamapps\common` 以外のローカルドライブに置く。ジャンクションやシンボリックリンクを経由しないパスを指定する。検証専用のコピーのパスを `$harnessDir` に設定し、`-BeatSaberDir` に渡す。ゲームを終了した状態で、リポジトリのルートから Windows PowerShell で実行する。

1.29.1 以前は FPFC でも起動時に OpenVR を初期化して SteamVR を立ち上げ、`vr-busy` で止まる。これらの版の検証用コピーでは `Beat Saber_Data\Plugins\x86_64\openvr_api.dll` を取り除いておく。1.34.2 以降は不要。

全対応版で最初に試すのは単発の `-Smoke`。通常の描画検査、メニュー検査、常駐起動は `full` の版に限る。

```powershell
$harnessDir = 'C:\path\to\ScriptSaber-TestHarness\1.40.8'
Set-Content -LiteralPath (Join-Path $harnessDir '.scriptsaber-harness-instance') `
    -Value 'ScriptSaber TestHarness' -Encoding ascii

powershell -NoProfile -ExecutionPolicy Bypass -File .\tools\TestHarness\Run.ps1 `
    -BeatSaberDir $harnessDir -Smoke
```

[mod-inputs](commands.md#cpc-modtestharnessinteropsmoke) はゲームを起動せず、製品の読込・貼付処理と Rust DLL を使って境界値と異常入力後の再選択を検査する。検証用コピーの Newtonsoft.Json.dll とその依存を使い、試験ファイルはビルド先の `cases/` に作る。Unity のクリップボードは代役に置き換え、利用者のクリップボードを変更しない。

固定曲の譜面は、1.29.1 の版の読み取りに合わせて `"version":"3.3.0"` をコロンの後に空白を置かずに書く。

`Run.ps1` は既定で Rust DLL と `ScriptSaber.sln` をビルドし、検証用コピーに DLL 3 本、固定曲、`UserData\ScriptSaber\active.scriptsaber` を配置する。配置したファイルの SHA-256 を照合してからゲームを FPFC で起動し、ケース完了後に自分が起動したプロセスの終了を確認する。起動準備は `-ReadyTimeoutSeconds`（既定 180 秒）、ケース実行は `-CaseTimeoutSeconds`（既定 60 秒）で待機期限を指定できる。

ゲーム起動時は検証用コピーごとの `UserData\ScriptSaber.TestHarness\PersistentData` を環境変数 `SCRIPTSABER_HARNESS_PERSISTENT_DATA_DIR` で渡し、ハーネス側（`Execution/PersistentDataIsolation.cs` と `Game/PersistentDataStorage/` 接点）が Beat Saber の `Application.persistentDataPath` および版ごとの保存クラス（`FileSystemFileStorage`・`FileSaveData`・`FileHelpers`）を同フォルダーへ隔離する（`BGLib.FileStorage.dll` を持つ版では初回のみ最小シード [player-data-seed.json](../../tools/TestHarness/fixtures/player-data-seed.json) を配置する）。これにより利用者の `%USERPROFILE%\AppData\LocalLow\Hyperbolic Magnetism\Beat Saber\` を変更せず、別コピー同士の並列実行時のセーブデータ競合も防ぐ（`HKCU\Software\Hyperbolic Magnetism\Beat Saber` は Unity の起動セッションカウンタのみ更新されゲーム設定へ影響しないため隔離対象外）。必須の隔離パッチ検証に失敗した場合は `HarnessSession` を開始せず安全に起動を中断する。

## バンドルと実機テストサービス

別の作業ツリーの成果を試すときは、そのツリーで [Build.ps1](../../tools/TestHarness/Build.ps1) を実行する。`-BeatSaberDir` は参照用の検証コピー、`-BundleDir` は新しい出力先。ゲームへの配置も起動も行わない。

```powershell
& .\tools\TestHarness\Build.ps1 -BeatSaberDir $harnessDir -BundleDir .\target\candidate
if ($LASTEXITCODE -ne 0) { return }
```

バンドルは `Libs/Native/` と `Plugins/` の区別を保つ。ビルドで決まった版と検査段階（`profile.txt`）、DLL 3 本、固定譜面、専用 DSL、初期データを `hashes.json` でまとめて照合する。依頼が終わるまでディレクトリ全体を変更しない。手元の専用コピーで実行するときも `Run.ps1` と `Start.ps1` に `-BundleDir` を渡せば再ビルドを省ける。配置途中で失敗したコピーは隔離し、次の配置で全ファイルの再配置と照合に成功してから起動を許す。

### サービスを起動する人

スロットごとに、担当する版と検証コピーの絶対パスを対応付けた JSON を用意する。次の例では 1.40.8 を同時に 2 件、または 1.40.8 と 1.39.1 を 1 件ずつ実行できる。コピーはすべて別に用意し、各コピーに冒頭のマーカーを置く。スロット数を変えるときは `slots` の要素を増減する。

```json
{
  "slots": [
    { "1.40.8": "C:/Harness/A/1.40.8" },
    { "1.40.8": "C:/Harness/B/1.40.8", "1.39.1": "C:/Harness/B/1.39.1" }
  ]
}
```

[Service.ps1](../../tools/TestHarness/Service.ps1) を前面で起動し、依頼側と同じローカルのキューディレクトリを指定する。サービスは DLL を実行するので、信頼できる依頼元だけが書き込める場所を使う。待機中も各コピーのロックを保持する。直接 CLI で使うには、別の PowerShell から `& .\tools\TestHarness\Service.ps1 -QueueDir C:\Harness\queue -Stop` を実行してサービスの終了を確認する。

```powershell
& .\tools\TestHarness\Service.ps1 -Config C:\Harness\slots.json -QueueDir C:\Harness\queue
```

### テストを依頼する人

別の PowerShell から [Submit.ps1](../../tools/TestHarness/Submit.ps1) にキューとバンドルを指定する。ゲームの場所や空きスロットを選ぶ必要はない。複数の端末から同時に依頼でき、各呼び出しは自身の結果を待つ。

```powershell
$job = @{ QueueDir = 'C:\Harness\queue'; BundleDir = '.\target\candidate' }
& .\tools\TestHarness\Submit.ps1 @job -Smoke
if ($LASTEXITCODE -ne 0) { return }

# 以下は full のバンドルのみ
& .\tools\TestHarness\Submit.ps1 @job -RequirePixels blade.body
if ($LASTEXITCODE -ne 0) { return }
& .\tools\TestHarness\Submit.ps1 @job -MenuCheck Sequence
```

- `-MenuCheck Sequence` は同じスロットで Save → Restore → Hide → Reset を連続実行し、最初の失敗で打ち切る。手持ち検査は `-MenuCheck Handheld`。曲中イベントは `-EventCheck Cuts` または `-EventCheck FullCombo -CaseTimeoutSeconds 120` を指定する。
- 通常の Motion では `-InputPath` で作品を渡せる。同じスロットで版、検査段階、DLL と固定資材が一致する `full` の Motion は常駐プロセスを再利用する。`-SurfaceReflectionCheck` は単発。切り替えるときは所有プロセスの停止を確認してから再配置する。
- 結果 JSON の `jobId` は依頼、`runId` は個々の検査を識別する。使用した `slot`、`version`、`stage`、`hashes`、入力の `inputSha256` を[通常の実行結果](#結果と成果物)とともに返す。連続検査の各結果は `runs` に入る。
- SteamVR を検出したら全スロットの受付を止め、所有プロセスを終了する。依頼側も[中断手順](#steamvr-稼働を検出した場合)に従い、待機や再投入をしない。

## TestHarness の構成

`mod/ScriptSaber.TestHarness` は 1 DLL で、ルートの `HarnessPlugin` が BSIPA の起動を受ける。[版プロファイル](../../mod/GameVersions.props) の `HarnessStage` で検査の段階を選ぶ。`full` は全検査を含み、ビルド時に [`-p:ScriptSaberHarnessStage=smoke`](commands.md#cpc-modtestharnessinteropsmoke) で `smoke` に切り替えられる。`smoke` は起動、メニュー到達、通常ソロの処理系入力と描画を検査する。単独起動の `-Smoke`、`-EventCheck Cuts`、`-EventCheck FullCombo` を受け付け、追加の検査を伴う要求と常駐起動は受け付けない。CLI はビルドで選んだ版と段階を `profile.txt` に記録し、対象外なら `profile` 段階で配置・設定初期化・起動の前に終了コード 1 で終了する。起動時は単発・常駐とも `ready.json` のゲーム版をビルド結果と照合する。

両段階に `Game/`、ルート・`Execution`・`Execution/Contracts`・`Observation` の直下と、`Checks` の `Events`・`Smoke`・`Sabers`・`Trails` を含める。`Execution/Full` と `Execution/Smoke` は選んだ一方だけが共通の `HarnessRun` を補う。下表の残りの単位は `full` 専用で、旧版に不要なゲーム API への依存を切り離す。

| フォルダー | 責務 |
| --- | --- |
| `Game/` | 両段階で使うゲーム API の版差を吸収する接点と共通の記述型。 |
| `Execution/` | セッション管理、要求検証、曲の開始、書込済み画像の記録、結果の公開、BSIPA エラーの捕捉。 |
| `Execution/Full/`・`Execution/Smoke/` | 段階ごとの検査選択と診断。 |
| `Execution/Contracts/` | 検査に渡す締切、通知、画像出力、ケース結果の契約。 |
| `Observation/` | ゲームの進行、姿勢入力とスイング、画面と画素の読み出し。 |
| `Observation/Probes/` | メニュー操作、カメラと反射用の読み出し。 |
| `Checks/Sabers/` | 入力から求めた期待値と、セイバー本体の形状・材質・色の観測。 |
| `Checks/Trails/` | 追加トレイルの観測。 |
| `Checks/Gameplay/` | 標準トレイル、配色変更、置換描画の全体検索。 |
| `Checks/Surface/` | 表面材質・縞・反射・画素の観測と判定。 |
| `Checks/Menu/` | ビューア操作、設定・保存・画面、製品 Mod の有効／無効の判定。 |
| `Checks/Handheld/` | 手持ちプレビューの姿勢・色・トレイル・ポインターの判定。 |
| `Checks/Events/` | 曲中イベントの通知、履歴、適用結果の判定。 |
| `Checks/Smoke/` | 曲中の処理系入力の記録と照合、固定スクリプトのトレイル判定。 |
| `Checks/Motion/` | 軌跡の撮影と判定、フレームごとの測定結果の合成。 |

全単位が `Game/` を参照でき、`Game/` から他の単位への参照は禁止する。[製品と同じ規則](pc-mod.md#pc-mod-の構成)で次の接点の実装を版ごとに選ぶ。

- `Fpfc` はメニュー初期化後にゲームで FPFC が有効かを判定する。1.29.1 と 1.34.2 では有効な `FirstPersonFlyingController` の存在を確認する。
- `SceneTransition` は遷移完了を購読し、遷移の設定とコンテナーを通知する。購読の破棄で通知を止める。
- `SoloFixture` は同梱譜面と環境を選び、実際に読み込まれた曲・特性・難易度・モード・環境を返す。1.29.1 と 1.34.2 では譜面一覧の再読み込みと譜面本体の取得に同じケース期限を使い、期限切れで進行中の読み込みをキャンセルする。
- `SoloStart` は選んだ譜面と環境にプレイ条件と配色を指定してソロを開始する。1.29.1 では譜面配色を独立して渡せない。
- `SaberMotion` は描画用と判定用の刃の根元・先端のワールド座標と移動履歴を返す。1.29.1 と 1.34.2 では両者が共通で、カット判定のために追加した移動サンプルは描画側にも見える。
- `PersistentDataStorage` は版ごとの保存 API（1.39.1 以降は `FileSystemFileStorage`、1.34.2 は `FileSaveData`、1.29.1 は `FileHelpers`）をスロット専用の隔離フォルダーへ切り替える。

共通単位と `smoke` の入口から `full` 専用単位への参照は禁止する。`Game/` 以外に `Observation` が参照できる内部単位は `Execution/Contracts` のみで、`Execution/Contracts` は `Game/` だけを参照できる。検査間の依存は循環させず、許可する参照先を精読予算のスクリプトで管理する。[精読予算の検証](commands.md#rust-ci-と精読予算)

## 通常ソロの曲中イベント

`-EventCheck` を指定した試行は、専用のスクリプトと `ScriptSaber Harness` のイベント用難易度を使う。普段の試行は空譜面の `Normal` を使う。イベント試行は独立起動用で、`-InputPath`、`-MenuCheck`、`-RequirePixels` と併用できない。

```powershell
& .\tools\TestHarness\Run.ps1 -BeatSaberDir $harnessDir -EventCheck Cuts
if ($LASTEXITCODE -ne 0) { return }
& .\tools\TestHarness\Run.ps1 -BeatSaberDir $harnessDir -EventCheck FullCombo -CaseTimeoutSeconds 140
```

- `Cuts` は `Standard Hard` で左右の成功、方向違い、手違い、両方の違いを含む 1 回の接触、Bomb、取り逃しを確認する。譜面に接触しないミスでゲーム側のコンボが途切れ、手別の履歴が増えないことも照合する。失敗の累積で曲が中断されないように、この難易度でだけ No Fail を有効にする。ミスの後に一時停止と再開を行い、経過時間が停止してから再び進むことを確認する。シーク直後の履歴リセット、シーク後の新しいカット、ゲームのリトライによる別シーンでの再初期化を順に確認する。
- `FullCombo` は `Standard Expert` の左右 1 ノーツずつを成功させ、約 90 秒の曲が自然終了するまで待つ。ゲームが `Cleared`・`None` とフルコンボ成立を通知し、シーンが消える前に両手へ `fullCombo` が渡って色が変わることを確認する。CLI のケース期限に 120 秒以上を指定する。

ハーネスは実際の曲時刻でスポーン済みノーツを見つけ、ゲームのセイバーの運動履歴に速度計算用のサンプルを入れてから、ゲームが衝突時に使う `CuttableBySaber.Cut` に接触を渡す。カット通知・手と方向の判定・コンボ・自然終了はゲームから取得する。測定点の両手の配置は撮影用に固定しているため、この試行では衝突検出の精度や手振りの軌跡は評価対象外とする。

各チェックポイントで、ゲーム通知、その内容から期待する手別と曲共通の履歴・コンボ・色、製品 Mod が同じフレームに適用した値を `result.json` に記録する。未発生の経過時間は JSON の `null`、発生したイベントの経過時間は曲内秒として記録する。フレームごとにレンダラーの表示と Linear RGB を確認し、各刃の投影範囲から 64 画素以上の RGB 平均も計測する。期待する色の最弱成分は 0.25 以上、期待色に含まれない最強成分との差は 0.10 以上を必要とする。撮影は通常ソロ中の `events-*.png` で行う。結果を出力してゲートに不一致があった場合は不合格（終了コード 2）。待機期限や検査実行中の例外は実行失敗（終了コード 1）で、ハーネスが `error.json` を出力できた場合は取得済みの観測をたどれる。

## 固定スクリプトの互換検査

`-Smoke` は `full` と `smoke` の両段階で同じ[固定スクリプト](../../tools/TestHarness/fixtures/smoke.scriptsaber)を使う。ゲームの版によらず、譜面と操作、ゲームから得た通知・配色・時計を基準に、処理系への入力と描画を照合する。独立起動専用で、`-InputPath`、`-EventCheck`、`-MenuCheck`、`-RequirePixels`、`-ColorOverride`、表面・反射の検査とは併用できない。

```powershell
& .\tools\TestHarness\Run.ps1 -BeatSaberDir $harnessDir -Smoke
```

起動、メニュー到達後、`Cuts` と同じ `Standard Hard`、No Fail で左右の成功からリトライまでを走らせる。15 枚の撮影で履歴・コンボ・刃の材質と画素を判定する。成功した手の刃は `events.noteCut.elapsed` が 1 秒未満なら緑、以後は水色になる。曲の 1.5 秒から両手を振り、2 秒を過ぎた最初の撮影では刃と追加トレイル以外のレンダラーを一時的に隠す。

1.34.2・1.29.1 では、曲前とリトライからのメニュー復帰後に、[手持ち用の入力](../../tools/TestHarness/fixtures/menu-handheld.scriptsaber)を別の VR セッションで開き、製品の手持ち表示に両手の振りを与える。`handheldInitial` と `handheldReturned` は両手の刃・柄の表示と自作・標準トレイルの表示およびメッシュを検査する。初回に標準プレハブが未読込の場合だけ標準トレイルの省略を許す。`observed.handheld` にプレハブの有無と手別の観測値を残す。メニューの画面操作や画素判定は `full` の `-MenuCheck Handheld` で行う。

`result.json` の `observed.smoke` に曲中セッションの通知列と期待列、リセット、撮影点ごとの左右の入力、振ったときの測定値を残す。次の判定も `assertions` の合格条件とする。

- `runtimeNotifications` はカットとコンボのゲーム通知から求めた順序、種類、手、値、時刻を照合する。複合誤りは方向違い、手違いの順とし、取り逃しはカットを増やさない。
- `runtimeResets` は曲中セッションの構築と、その曲の `AudioTimeSyncController.SeekTo` の呼び出しごとに、同じ順序で 1 回ずつ初期化されることを求める。ゲーム自身が開始時に行うシークも数える。24 秒へのシーク後は履歴が消え、リトライでは別シーンの新しいセッションに切り替わることを確認する。
- `runtimeClocks` はフレーム時刻を曲時計と、トレイル時刻を再生中の Unity 経過時間と照合する。停止中は進まず、再開後に進み、シークとリトライでトレイル時計をゼロから数え直す。時刻の許容差はイベント履歴と共通の 75 ms。
- `smokeTrailCapacity` は別セッションで面を最大断面数まで細分し、分断、消去、短い帯への復帰とメッシュ・材質・両断面領域の破棄を確認する。`smokeTrailAllocations` は曲中の帯更新を計測する。スレッド別の管理ヒープ確保量を取得できる環境では、上限検査と曲中の計測区間（先頭16回を除く）で確保0を求める。`trailCapacity` と `trailTiming` の確保量が null なら未測定。`gpuFrames` が0なら GPU 時間は未測定。所要時間は計測用のフックを含み、合否には使わない。
- `runtimeColors` はゲームの左右色、製品の保持色、トレイルに渡した 8 ビット RGBA を照合する。`smokeTrailMesh` は両手ともプレイヤー色の面が三角形を持ち、軌跡が 20 mm を超えることを求める。`smokeTrailPixels` は各面の投影内で 64 画素以上を測り、プレイヤー色の最大成分に対応する平均値が 0.15 以上、配色の成分差が 0.1 以上なら最小成分との差が 0.05 以上であることを求める。

## ゲーム内の選択と調整値の復元

同じ検証用コピーと入力で、各コマンドの終了結果を確認しながら順に実行する。入力を省略すると作者 `param` を持つ [menu-selection.scriptsaber](../../tools/TestHarness/fixtures/menu-selection.scriptsaber) を使い、幅を 30 mm から 40 mm、共通調整適用後の幅を 44 mm として照合する。標準トレイルと自作トレイルをあわせて確認する場合は、全コマンドに `-InputPath .\tools\TestHarness\fixtures\menu-appearance.scriptsaber` を加える。

既定の `menu-selection.scriptsaber` では Save で作者の幅を 40 mm に変更し、Save・Restore・Hide で保存値を検査する。これらの Main と Solo の試射時には展示用の線のメッシュと材質だけを128角の描画先へ投影し、各帯の発色が16画素以上であることを確認する。Hide で非表示に切り替えた後の Solo では、コアの帯数と表示中の帯がともに 0 であることを確認し、発色を 0 画素と記録する。別の入力にはこの幅と画素数を要求しない。

メニューの Save と Reset は、イベントタブの先頭に表示される成功カットの設定を操作する。別の入力を使う場合も、パーツのハンドラかイベント条件で `noteCut` を参照する。

```powershell
foreach ($check in 'Save', 'Restore', 'Hide', 'Reset') {
    & .\tools\TestHarness\Run.ps1 -BeatSaberDir $harnessDir -MenuCheck $check
    if ($LASTEXITCODE -ne 0) { return }
}
```

| ケース | 確認内容 |
| --- | --- |
| `Save` | メインメニューの専用画面で日本語に切り替えて作品を選び、太さ・長さ・残像時間を 110%、透明度を 90%、色を `#4AB6DE` に調整する。自動派生ファイルの `adjust` ブロックと親 Content ID、元ファイルの SHA-256 を照合する。続けて Solo 上部バーで Mod を無効にし、通常ソロの Standard Hard で両手の標準モデルと標準トレイルを確認する。ゲームで最初のノーツを成功カットし、Mod が通知を購読せずカットの発火回数が 0 であることを照合する。選曲画面に戻り、Mod を有効にしてカスタム描画とイベントフレームの適用を確認する。 |
| `Restore` | 新しいゲームプロセスで選択・言語・派生ソースを復元し、通常ソロの左右に派生版が適用されることを確認する。 |
| `Hide` | Solo の調整タブでトレイル表示を切り替え、派生ファイルに `showTrail = false` が保存され、通常ソロでトレイルが描画されないことを確認する。 |
| `Reset` | Solo 上部バーで Reset し、`adjusted/<親 Content ID>.scriptsaber` の削除、イベントの再有効化、親作品の描画を確認する。 |

3 ペインと Solo で曲面の半径、UI 頂点と曲面の最大半径誤差（パネルローカル単位で 0.01 未満）、標準レーザーの正規化座標誤差（0.001 未満）、カメラの位置・方向・MSAA、フレーム時間を記録する。Main・Solo・Source の 3D 模型では、[描画契約](../spec/rendering-contract.md) に従って、枠中央の法線からフィット中心までのずれが 1 mm 以下、初期の幅・高さの枠に対する比率の大きい方が 0.84 ± 0.001 であることを確認する。FPFC カメラから模型とグリッドの頂点を曲面へ投影し、初期は全頂点がプレビュー枠内にあることを確かめる。ズーム両端とスイング中も曲面との隙間を確認する。セイバーとトレイルの頂点から背後のグリッドまでの奥行き方向距離は 10 mm 超とする。

Left の Mod 切替と `runtime-state.json` の `enabled` を照合する。Source では標準レーザーでステップと表示モードを切り替え、断面・テクスチャ・材質がペイン内に描かれることを確認する。表示モードを切り替えても停止位置は維持される。専用画面と Solo で、合成横軸入力によってデッドゾーンを超えたときだけ回転し、縦軸入力では枠中央の法線上にフィット中心を保って 0.5 倍と 4 倍で止まること、視点リセットで初期の回転と倍率へ戻ることを確認する。Solo では Mods 内で他のタブに移動して再入場し、作品一覧・調整・イベントの 3 タブを操作する。専用画面と Solo でスイングの開始・倍速・半速・停止を確認し、倍速後と停止後の `swing_bpm` を照合する。

各ペインに FPFC カメラを向けた撮影に加え、模型とペインを含む画角を `viewer-main-model.png`、`viewer-solo-model.png`、`source-main-model.png` に保存する。Source で利用できる平面表示は `source-section.png`、`source-texture.png`、`source-material.png` に保存する。無効時の通常ソロは `gameplay-mod-off.png`、有効時は通常のモーション撮影を使う。中心のずれ、枠に対する比率、投影後の最小余白、曲面との隙間、操作結果、派生版の Content ID と `adjust` の値は `observed.menuCheck`、無効時の標準モデル・トレイル、ゲームの成功カット、発火回数は `observed.modOff` に記録する。

通常の `Run.ps1`・`Start.ps1` と `MenuCheck Save`・`Handheld` は、検証コピーで以前の設定を `previous-settings.json` に控え、`adjusted/` の Content ID 名で保存された派生ファイルを取り除いてから初期設定を配置する。`Restore`・`Hide`・`Reset` は同じコピーの設定と派生ファイルを引き継ぐ。設定を引き継ぐケースの間は、検証コピーにクリーンなケースを挟まない。

## VR 専用画面の手持ちプレビュー

```powershell
& .\tools\TestHarness\Run.ps1 -BeatSaberDir $harnessDir -MenuCheck Handheld
```

専用の [入力](../../tools/TestHarness/fixtures/menu-handheld.scriptsaber) で、FPFC の両手に姿勢を合成する。ゲームのコントローラー補正後の位置に部品があり、コントローラーモデルが隠れること、部品の色が試射で変わり、自作トレイルの画素と標準トレイルのメッシュが出ることを照合する。レーザーでポインターに戻し、部品の除去とモデルの復帰を確認する。レーザー始点とコントローラーのアンカーの距離は両モードで 1 mm 未満とする。Studio の末尾と先頭で停止位置と各手の部品数（2 個から 0 個）、専用画面の閉じ直し、Solo タブも確認する。

`observed.menuCheck.handheld` には、メニューで振った後の両手の `Preview`・`Active` の姿勢数と、通常ソロで最初に描いた `Active` の姿勢数が入る。メニュー内は `Preview` が 2 件以上、`Active` が 0 件、通常ソロの初回は 1 件以下（メニューの履歴を引き継がない。セイバーの初回更新でトレイルの処理を終えてから測る。曲が再生中でなければ姿勢を記録しないため 0 件もある）で通過する。

`menu-handheld.png` にスイング終端での合成画面を残し、そのフレームで両手が指定した姿勢にあり、左手の刃が待機色、右手の刃が試射色の材質を保つことを確認する。画素判定には、投影範囲に他の描画が入らないよう、刃だけを表示した `menu-handheld-blades.png` と、再度振って自作トレイルだけを表示した `menu-handheld-trails.png` を使う。ポインターに戻した後は `menu-pointer.png` に残す。

## 判定の原則

ハーネスは「製品 Mod が、コアの定義どおりにゲーム内で描くか」を検証する。寸法・押し出し・`mix` の計算などコア自体の正しさは Rust のテストが担う。通常の外観検証では入力から期待値を求める。曲中イベントの専用試行では、各通知の期待値と対応する色を専用の試行で照合する。

ハーネスは、試行の入力（`input.scriptsaber`）を同じ DLL の独立セッションで開き、次のものを期待値にする。調整ケースでは、検証した派生ソースのバイト列を独立セッションで直接開く。

[SaberExpectation](../../mod/ScriptSaber.TestHarness/Checks/Sabers/SaberExpectation.cs) が [RuntimeSession](../../mod/ScriptSaber/Interop/RuntimeSession.cs) を通して `ContentKind.Active` の部品名・種類・順序、頂点・インデックス、材質、トレイルを取得する。関数宣言は [ABI 正本](../../crates/abi/src/functions.rs) を参照。通常の `.onFrame` の更新色は手と実測速度を渡して求める。曲中イベント試行ではゲーム通知から期待する色を独立に照合する。

- 入力を開けない（診断が返る）か部品が 0 個のときは、期待値を `null` とし、部品とトレイルのゲートをすべて `false` にする。不正入力のケースは終了コード 2 のままである。
- 部品の期待値は sRGB から Linear に変換した色、発光倍率、Bloom 重みをそれぞれ求める。トレイルは固有の色変換と Bloom アルファの規則を使う。期待値はコアの出力から計算する。
- `.onFrame` で色が更新される部品は、その色を Linear 化し、部品の発光倍率と Bloom 重みを照合する。ほかの部品は基本色を Linear 化する。

## 計測と撮影

ハーネスは通常のソロ遷移で固定の無音曲 `ScriptSaber Harness` を開始する。既定の環境は `DefaultEnvironment`、譜面特性は `Standard`、難易度は `Normal`。ノーツ・爆弾・障害物は空で、開始時に固定の照明が点灯する。左右のゲーム内セイバーを固定軌道に沿って動かし、正面と斜めから各 3 位相（0.22、0.50、0.78）のゲーム画面を撮影する。

`Run.ps1` と `RunCase.ps1` の `-Environment <serializedName>` でプレイ中の環境を指定できる。読み込んだ環境は `observed.environment`（イベント試行は `observed.levelInfo.environment`）に記録する。存在しない名前は終了コード 1 を返す。

`-ReflectionCheck` は環境光の候補を調べるため、`reflectionCheck.menu` と `reflectionCheck.gameplay` に `renderSettings`、`reflectionProbes`、`saberRenderers`、`materialCubeProperties`、`globalTextures`、`cubemaps` を記録する。`cubemaps[].mips[]` に面ごとの測定値と 6 面の PNG（`image`）、または読み戻し失敗の理由（`error`）が入る。

`Run.ps1 -SurfaceReflectionCheck` は製品の `Surface` に `NotesReflection` が設定されたことと、低粗さの金属部品に反射模様が出ることを判定する。`-MenuCheck Handheld` を併用するとメニューの手持ちと模型も検証する。既定入力は `menu-handheld.scriptsaber`。独自の入力を使うモーションケースでは、`metallic ≥ 0.9`、`roughness ≤ 0.15` の照明ありの部品を用意する。

`surfaceReflectionCheck` に場面ごとの Cubemap 名と、同じ部品・カメラを使った線形 RGB の比較を記録する。両方の描画で部品に覆われた 256 画素以上を取り、Cubemap ありと半球近似の輝度差の絶対値平均が 0.01 以上、輝度差の標準偏差が 0.005 以上なら模様ありと判定する。比較 PNG は `surface-reflection-*-cube.png` と `surface-reflection-*-hemisphere.png`。実際の画面は `surface-reflection-menu-model.png`、`menu-handheld.png`、プレイ中の `frame.png` などに残る。

```powershell
& .\tools\TestHarness\Run.ps1 -BeatSaberDir $harnessDir -SurfaceReflectionCheck -MenuCheck Handheld
if ($LASTEXITCODE -ne 0) { return }
foreach ($environment in 'BigMirrorEnvironment', 'WeaveEnvironment') {
    & .\tools\TestHarness\Run.ps1 -BeatSaberDir $harnessDir -SurfaceReflectionCheck -Environment $environment
    if ($LASTEXITCODE -ne 0) { return }
}
```

各フレームにカメラ姿勢、実際のフレーム時刻、イベントありのプログラムへ渡した曲内履歴（`eventFrame`）、左右の刃元・刃先、部品ごとの名前・種類・レンダラー・メッシュ・材質・表面プロパティ・画素・縞を記録する。`.onFrame` の更新を持つ入力では、左右の手で速度を変えて撮影する。撮影フレームで行うのはスクリーンショットの取得と、その時点でしか取れない状態（セイバー・部品・トレイル・カメラ）の記録だけにし、縞の投影は振りの後に測る。各フレームの `captureWorkMilliseconds` は、撮影フレームで行ったこの処理の所要時間である。フレーム間隔の警告は `warnings` に記録する。

撮影予定のフレームまでに 100 ms 以上のフレーム間隔があった場合は、そのサンプルを撮らずに、同じ視点の振りを最初からやり直す。やり直しは視点ごとに最大 2 回で、その視点で撮ったフレームとスクリーンショットは捨てる。やり直したときは `warnings` に、視点名・撮影予定だったサンプル番号・引っかかったフレーム間隔（ms）・やり直し回数を記録する。上限に達した後はやり直さずに撮影を続ける。タイミングの警告は、採用した試行のフレーム間隔から作る。

既定では[ハーネス専用のフィクスチャ](../../tools/TestHarness/fixtures/default.scriptsaber)を使う。入力の変更には `-InputPath` を指定する。期待する寸法・色・柄はコアが入力 DSL から決める。

## 判定（ゲート）

通常のモーションケースでは、結果 JSON の `assertions` に次の 22 個のゲートが Boolean で入る。該当する部品がない判定（縞のある部品がないなど）は `true` とする。メニューケースでは `menuStockTrailRestored`、`Save` ではさらに `modOffPreservesStandard`・`modOnRestoresCustom` を加える。`Save` のプレビューと `overrideDefaultColors` の連動は `observed.menuCheck.previewColorOverrideVerified` を CLI が別に照合する。`-ColorOverride` を付けたモーションケースでは、カスタム上書き色での起動（`colorOverrideApplied`）と曲中の `SetColorScheme`、配色を変えずに左右の指定を交換・復元する `InitColor`、`SaberTrail._color` 更新への追従（`dynamicSaberColorTracked`）も検証する。

| ゲート | 内容 |
| --- | --- |
| `inputMatchesRequest` | 製品 Mod の読込順に記録した `observed.sourceHashes` の SHA-256 がすべてケースの入力と一致する。Cuts・Smoke は再試行前後の2件、その他は1件 |
| `noGameErrors` | 要求の検査からメニュー復帰まで Unity・BSIPA のエラーがない。反射キューブの読み戻し中、そのスレッドで観測する Unity エラーは個別の診断に記録する |
| `expectedDefinitionOpened` | 入力をコアで開け、部品が 1 個以上ある |
| `motionFrames`、`motionTimingRecorded`、`motionViews`、`motionPhasesMatched`、`gameBladeTracking`、`motionTrajectory` | 6 フレームの撮影、時刻、視点、位相、ゲーム内の刃の追従、軌道 |
| `allFramesReplacementShown` | 全フレームの両手で、期待する全部品のレンダラーが表示され、標準のレンダラーが隠れている |
| `replacementRendererCounts` | シーン全体の置き換えレンダラーが部品数の 2 倍で、各手が部品数と一致する |
| `allFramesPartPresence` | 全フレームの両手で、部品の名前・種類・順序がコアの並びと一致する |
| `allFramesPartGeometry` | 各部品の Unity メッシュが手ごとのコアのメッシュと一致する（頂点数・インデックス数が等しく、位置・法線・UV の各成分の差が 1e-6 以下、インデックスの並びが同一、すべて有限）。手と部品ごとに異なるメッシュを使い、各手の全フレームでインスタンスが安定する |
| `allFramesPartPlacement` | 全フレームの両手の各部品で、投影した全頂点がビューポート内にあり、部品のローカル原点とゲーム内の刃元の距離が 1 mm 以下、ローカル +Z とゲーム内の刃の向きの角度が 0.1° 以下、`lossyScale` の各成分と 1 の差が 1e-4 以下 |
| `allFramesPartMaterial` | 全フレームの両手の各部品で、材質の `_BaseColorLinear` が基本色または更新色から求めた値と一致する。イベントを読む入力では左右のスナップショットと曲共通値の一致も確認する。材質とレンダラーのインスタンスは部品ごと・手ごとに異なり（2 × 部品数の種類）、全フレームで変わらない |
| `allFramesPartSurface` | 全メッシュが `ScriptSaber/Surface` を使い、光学値・照明の有無・発光・Bloom・模様のプロパティが期待値と一致する |
| `handSpeedsDiffer` | `.onFrame` の更新を持つ入力では、左右の実測速度の差が 0.1 m/s を超えるフレームが 1 つ以上ある。更新がない入力では `true`。入力を開けないときは `false` |
| `requiredPartPixelsMeasured` | `-RequirePixels` で指定した各部品について、全フレームの両手で画素を採取できた。指定がなければ `true` |
| `allFramesStripeContrast` | 縞の判定が適用される各部品が、全フレームの両手で合格する |
| `allFramesStockTrails`、`allFramesCustomTrails`、`customTrailMeasurements` | 標準トレイルの有効/無効、独自トレイルの本数と軌跡、幅と材質色。`customTrailMeasurements` はさらに、各レンダラーに付いた `ScriptSaber/Trail` の 2 パス、宛先係数と両パスの書込先（`alpha` は RGB と Bloom、`additive` は最初のパスだけで RGBA）、両ブレンドの頂点アルファ（`coverage = newness * opacity`）と Bloom 属性、両手をまたぐ `sortingOrder` の遠近順を比較する。`.onFrame` の単色更新は、各フレーム・各手の実測速度で評価した更新色と Bloom アルファ 0 を比較する。材質の線形 RGB・発光倍率（`tintLinear`）と断面ごとの強度・Bloom アルファを別々に検証する。全描画断面で幅（`line` は 2 頂点が中心で一致し、単位長の接線と符号付き半幅の差が `width` であること）、時刻と頂点の有限性、頂点とインデックスの数・範囲を確認し、先頭とゲーム内の刃の距離は 1 mm 以下とする。結果には観測サンプル数と描画断面数も記録する。静的 gradient と更新 gradient は各描画断面の年齢で補間した頂点色・Bloom アルファと、`_TintLinear.w` の emission 倍率を比較する。同じトレイルへの複数更新は最後の更新を比較する。検査対象の黒い平板トレイルと白い不透明部品については画素判定も含む |

トレイルの重なりは、入力が黒の単色平板 1 本（静的な黒、または速度 0 で評価した単色更新が黒、`opacity >= 0.24`）を定義し、`-RequirePixels` に発光倍率 1 の白い無加工部品を含むときに検査する。各フレームの期待色は独立セッションに手と実測速度だけを渡して求める。製品が適用したイベントは `eventFrame` に別途記録する。イベントに応じた色の変化は曲中イベント試行で検査する。

全メッシュと先頭停止色が固定色のときも、後続停止色とフレーム更新には左右それぞれのプレイヤー色が届く。[検証用の作品](../../tools/TestHarness/fixtures/trail-player-color.scriptsaber) を `-InputPath` に指定し、`customTrailMeasurements` で静的・動的グラデーションの頂点色を照合する。

固定色と `.onFrame` の単色更新で `alpha` の重なりを回帰検証する場合は、`RunCase.ps1` の `-InputPath` に次の入力を 1 件ずつ指定し、どちらも `-RequirePixels blade.body` を付ける。[固定色の入力](../../tools/TestHarness/fixtures/trail-fixed-alpha.scriptsaber) · [単色更新の入力](../../tools/TestHarness/fixtures/trail-frame-alpha.scriptsaber)

トレイルの三角形を画面へ投影して候補画素を選び、視線上の白い部品の手前に黒いトレイルが 1 層ある点を採る。実測サンプル時刻と入力の `duration`、`opacity` から被覆率を補間し、0.24 以上の点を測る。`alpha` は白の線形 RGB に `1 - coverage` を掛け、`additive` は白を期待値とする。表示色空間へ変換して実測 RGB と比較し、全フレームで計 6 点以上、各チャンネルの誤差 0.07 以下を合格とする。座標・被覆率・期待値・実測 RGB を `result.json` の `frames[].trailOverlapPixels` に記録する。トレイルなしの対照は同じ白い部品の `pixels.meanRgb` で確認できる。

## 画素を必須にする（`-RequirePixels`）

`-RequirePixels` は、画素の採取を必須にする部品を `blade.<名前>` か `grip.<名前>` の形で指定する。省略すると空になる。形と重複は CLI が検査し、違反は終了コード 1。コアの部品にない名前は、ゲーム側が要求の不正として扱い、終了コード 1 になる。

```powershell
& .\tools\TestHarness\Run.ps1 -BeatSaberDir $harnessDir -RequirePixels blade.body
if ($LASTEXITCODE -ne 0) { return }
& .\tools\TestHarness\RunCase.ps1 -SessionId $session.sessionId `
    -InputPath .\examples\pro.scriptsaber -RequirePixels blade.body,grip.handle
```

結果 JSON の `frames[].left.parts` と `frames[].right.parts` には、部品ごとに `pixels`（`sampleCount`、`whitePixelCount`、`meanRgb`、`meanLuma`）が入る。`meanLuma` は PNG の RGB コード値から求める 0〜1 の明るさ指標。`whitePixelCount` は全チャンネルが 255 に達したサンプル数で、`sampleCount` と併せて読む。

## PC と Web のメッシュ材質比較

[材質機能の対照](../../tools/TestHarness/fixtures/surface-features.scriptsaber) を通常の `-InputPath` に指定し、照明あり4通りと無照明2通りを両手で確認する。`allFramesPartSurface` はコアが指定した色ノイズ・法線ノイズ・無照明の有無と、実際の材質で有効なシェーダーキーワードを照合する。

`-MeasureSurface` は TestHarness がセイバーの Cubemap を一時的に外し、Desktop・Web と共通の半球近似で計測する。`-RequirePixels` で指定した無模様の平面について、通常ソロのポスト処理前の Linear RGBA と、同じフレームの画面の sRGB を記録する。視点空間法線・材質値・座標とあわせて `frames[-1].surfacePixels` に入る。左右各部品の境界から離れた 3 × 3 画素を採り、左右いずれかで計測できなければ不合格とする。周囲のにじみを測る画素は `halo` に入る。読み込まれた製品シェーダーで巻き順の異なる三角形も描画し、表だけが描かれることを `surfaceWinding` で確認する。比較用入力には `.unlit()` の固定色、照明ありの金属、フレーム更新色、左右のプレイヤー色が含まれる。

```powershell
& .\tools\TestHarness\Run.ps1 -BeatSaberDir $harnessDir `
    -InputPath .\tools\TestHarness\fixtures\surface-material.scriptsaber `
    -MeasureSurface -RequirePixels blade.matte,blade.metal,blade.glow,blade.player,grip.updated
```

Web の検証環境でリポジトリのルートから Web 版をビルドする。環境変数 `SCRIPTSABER_PC_SURFACE_RESULTS` にその環境から読める `result.json` のパスを設定し、`node hosts/web/tests/run.mjs` を実行すると、同じ視点空間法線・基本色・光学値・発光倍率を WebGL2 の製品シェーダーへ渡す。Linear RGB は独立計算と両シェーダーの結果を比較し、各チャンネル差 0.003 以下とする。PC の実測値は法線をメッシュとカメラから求め直すため明るいほど誤差が増え、0.003 と基準値の最大チャンネルの 1% の大きい方を許容差とする。Bloom を無効にしたケースの非飽和面は、PC の画面と WebGL の sRGB 出力の各チャンネル差 2/255 以下とする。複数の結果を照合する場合は、OS の `PATH` と同じ区切り文字（Windows は `;`、Linux などは `:`）でパスを区切る。PC の framebuffer の A は Bloom 重み、Web の Bloom 出力は `rgb × bloom` として照合する。[Web のビルドと検証手順](../../hosts/web/README.md#chromium-での検証)

にじみの強さは入力の `.bloom(0.25)` を `.bloom(0)` と `.bloom(1)` に変更したケースと比べる。同じゲームプロセスの `RunCase.ps1 -MeasureSurface` で測り、同座標でポスト処理前の背景 RGB が等しい箇所の画面値を照合する。

## 縞の判定

[赤と青の対照](../../tools/TestHarness/fixtures/stripe-channel-order.scriptsaber) を `-InputPath` に指定すると、色ベクトルと輝度判定の両方で ABI の下位バイトが赤であることを照合できる。赤の輝度 0.2126 は青の 0.0722 より大きい。

`.unlit()` の表面設定に `Stripes` があり、2 色の明るさの差（sRGB バイト ÷ 255 に Rec.709 の係数を掛けた和）が 0.1 以上の部品だけが対象になる。それ以外の部品は `stripes.applicable = false` を記録し、対象から外れる。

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
grip {}
trail {}
'@ | Set-Content -LiteralPath $invalidInput -Encoding ascii
@'
blade { let body = box(48mm, 28mm, 650mm).move(z = 325mm) }
grip {}
trail {}
'@ | Set-Content -LiteralPath $editedInput -Encoding ascii

$session = & "$harness\Start.ps1" -BeatSaberDir $harnessDir | ConvertFrom-Json
if ($session.exitCode -eq 3) { $session; return }
if (-not $session.ok) { throw $session.message }
$result = $null
try {
    $cases = @(
        @{ expected = 0; options = @{ RequirePixels = 'blade.body' } }
        @{ expected = 2; options = @{ InputPath = $invalidInput } }
        @{ expected = 0; options = @{ InputPath = $editedInput; RequirePixels = 'blade.body' } }
    )
    foreach ($case in $cases) {
        $options = $case.options
        $result = & "$harness\RunCase.ps1" -SessionId $session.sessionId @options | ConvertFrom-Json
        $result
        if ($result.exitCode -eq 3) { return }
        if ($result.exitCode -ne $case.expected) { throw "Unexpected exit code $($result.exitCode)" }
    }
} finally {
    if ($result.exitCode -ne 3) { & "$harness\Stop.ps1" -SessionId $session.sessionId }
}
```

期待するケース終了コードは順に 0、2、0。不正入力では結果の `observed.standardFallbackShown` と、製品 Mod の診断をログで確認する。正常入力では `observed.appliedInputSha256` が対象のスナップショットに一致する。

## ファイルを監視する

起動済みのセッションを指定し、編集用の DSL ファイルを監視する。検証用コピーの `active.scriptsaber` は CLI が入力の配置先として使うため、監視先には別のファイルを指定する。リンク先が配置先と同じ場合もエラーになる。最初の安定した内容に対して 1 回実行し、その後はバイト列が変わり、既定 350 ms の間同じ内容を観測したときに実行する。ケース実行中に保存が続いた場合は、実行後に観測した最新の安定した内容を使う。保存中に一時的に消えたファイルは再出現を待つ。`-DebounceMilliseconds` で待機間隔を調整できる。

```powershell
$session = & "$harness\Start.ps1" -BeatSaberDir $harnessDir | ConvertFrom-Json
if ($session.exitCode -eq 3) { $session; return }
if (-not $session.ok) { throw $session.message }
try {
    & "$harness\Watch.ps1" -SessionId $session.sessionId -InputPath $editedInput `
        -RequirePixels blade.body -MaxRuns 2
} finally {
    if ($LASTEXITCODE -ne 3) { & "$harness\Stop.ps1" -SessionId $session.sessionId }
}
```

この例では、初回の結果が出たらエディターでファイルを変更して保存する。`-MaxRuns` は初回を含むケース数の上限で、省略すると監視を続ける。監視は Ctrl+C、別の PowerShell からの `Stop.ps1`、通信・実行エラー、または同じ判定項目の 3 回連続不合格で終了する。通信の待機期限を超えたケースの要求がまだ残っている間は、完了を確認するまで次のケースを受け付けない。監視を終えたセッションは `Stop.ps1` で終了する。

## 結果と成果物

起動時のデータ隔離など、検査開始前の確認で失敗したときも、有効な起動ディレクトリがあれば `error.json` に原因を残す。ゲームが先に終了しても、単発・常駐ともこの情報を優先して結果の `message` に返す。

標準出力に `runId`、`runDirectory`、`phase`、`exitCode` を含む JSON がケースごとに 1 件出る。監視モードは各ケースについて改行区切りで出力する。

| 終了コード | 意味 |
| --- | --- |
| 0 | アサーションに合格し、成果物を照合できた |
| 2 | `result.json` のアサーションに不合格 |
| 1 | セットアップ、ビルド、起動、通信、ハーネスの実行、または待機期限で失敗 |
| 3 | SteamVR の `vrmonitor` または `vrcompositor` の稼働を検出し、実機検証を中断した（`phase` は `vr-busy`） |

### SteamVR 稼働を検出した場合

`Run.ps1`・`Start.ps1`・`RunCase.ps1`・`Watch.ps1` は、ビルドと起動の前、および起動準備とケース実行の待機中（`RunCase.ps1` のロック待ちを含む）に SteamVR の `vrmonitor` か `vrcompositor` を検出すると終了コード 3 を返す。自分が起動したゲームは猶予なく止める。常駐セッションへのケース実行で検出した場合は `Stop.ps1` による停止を試み、その要約を `sessionStop` に入れる。ロック競合時は取得を待たずに終了コード 3 を保つ。`sessionStop.ok` が false なら停止を確認できていないため、その理由も記録する。`Stop.ps1` は検出の対象外。

FPFC のゲームも XR の初期化で `vrserver` を起動し、`vrserver` はゲームの終了後も残る。判定には `vrmonitor` と `vrcompositor` を使う。

終了コード 3 は正当な中断であり、失敗や連続失敗には数えない。再試行や待機をせず実機検証を中断し、常駐セッションが残っていれば `Stop.ps1` で止める。SteamVR は止めず、実行したコマンドと中断時の状況を記録する。[実機検証の原則](../../AGENTS.md#pc-版の実機検証と-steamvr)

`result.json` の `observed.expectedParts` には、コアから得た部品の一覧（名前、種類、頂点数、インデックス数、境界、色の取得元、色、`emission`、`.onFrame` の有無、表面の期待値）が入る。`observed.requirePixels` は要求の値。`frames[]` には視点・位相・フレーム番号・フレーム間隔・撮影処理の所要時間 `captureWorkMilliseconds`・カメラ姿勢が入る。`frames[].left.parts` と `frames[].right.parts` には、部品ごとの名前・種類、レンダラー・メッシュ・材質のインスタンス ID、表示、ビューポート内かどうか、形状の一致、刃元からのずれ、向きのずれ、拡大率のずれ、シェーダー、材質の RGBA、期待色、表面の観測値と期待値、画素、縞が入る。法線・UV の不足などで形状を検査できない場合は `geometryMatches` を偽とし、`invalidMesh` に頂点・法線・UV・索引の件数を記録する。CLI は合格した結果について、これらをコアの期待値と照合する。

静的グラデーションと `.onFrame` の更新グラデーションでは、製品が色のサンプリングに使った断面年齢を `frames[].left.trails[].sampleAges` と `frames[].right.trails[].sampleAges` に記録する。検査側は `sampleTimes`、`now`、入力の `duration` から年齢を独立に求め、絶対差が `max(0.00001, 4 * |now| * FLT_EPSILON / duration)` 以下であることを確認する。Mono と Rust で `now - duration` の f32 の丸めが異なりうるため、ゲーム時刻の f32 の刻み数個分を許す。照合済みの製品年齢をコアの色サンプリングと強度 `(1 - age) * opacity` の計算に使い、頂点色と Bloom アルファを従来の許容差で比較する。

`customTrailMeasurements` が不合格の場合、`result.json` の `customTrailFailure` に最初に失敗した条件名（`condition`）、期待値（`expected`）、実測値（`actual`）を記録する。該当する視点（`view`）、位相（`phase`）、手（`hand`）、トレイル名（`trail`）も記録する。グラデーションの年齢が許容差を超えた場合は `gradientAge` として、断面の添字・時刻・現在時刻・期間も記録する。全フレーム合計の画素数など、個別の観測に紐付かない項目の位置情報は `null` になる。動的グラデーションの材質・頂点検査で失敗した場合は、期待値の計算に使った速度と停止位置、製品側で観測した停止位置も記録する。

試行ごとに `target/harness/runs/<runId>/` を作る。`result.json` にアサーションと観測値、`harness.log` にケースの実行経過が入る。正面は `front-01.png`、`frame.png`、`front-03.png`、斜めは `oblique-01.png`、`oblique-02.png`、`oblique-03.png`。互換用の `frame.png` は正面の第 2 位相。CLI は最後に公開された `done.json` で試行 ID と成果物一覧を照合し、常駐時はセッション ID とプロセス ID も照合する。外観確認では先に `result.json` の定量判定を確認し、合格した試行に対応する PNG だけを開く。

`Run.ps1` のビルド・プロセスログは試行ディレクトリに入り、常駐時のログは `target/harness/sessions/<sessionId>/` に入る。`cargo.log` と `dotnet.log` はビルドログ。`unity.log`、`game.stdout.log`、`game.stderr.log`、取得できた場合の `bsipa.log` はゲームの起動から終了までの記録。モーションの途中失敗は `error.json` の `motion.frames` と `motion.warnings` に取得済みの値を残す。PNG の書込に成功したかは `done.json` の `artifacts` で確認する。Smoke は `firstClockMismatch` と `firstColorMismatch` に最初の違反の条件・フレーム・手（入力フレームがないときは `null`）を記録する。ハーネス実行エラーは `error.json`、CLI が失敗した試行の詳細と成果物の欠落は `diagnostics.json` を参照する。

通常の外観確認は、撮影した PC のゲーム画面と計測結果で完了とする。左右眼の描画差、立体視での奥行き、装着時の操作感など、具体的な VR 固有の懸念がある場合に、ヘッドセットの手順を参照する。[VR 固有の懸念をヘッドセットで確認する](pc-mod.md#vr-固有の懸念をヘッドセットで確認する)

### 不合格の段階と実測値を確認する

CLI 要約の `phase` で調査先を選ぶ。保存済みのケースは、Windows PowerShell で要約の `runDirectory` を指定すると、失敗した判定と欠けた成果物を取り出せる。

```powershell
$dir = '<runDirectory>'
$d = Get-Content -Raw -Encoding UTF8 -LiteralPath (Join-Path $dir 'diagnostics.json') | ConvertFrom-Json
$d.run | Select-Object phase, exitCode, message | Format-List
$d.run.failedAssertions
$d.missingArtifacts
```

たとえば `build-dotnet` で `result.json` と `done.json` が欠けていれば、ゲームの計測に入る前にビルドが止まっている。`Get-Content -LiteralPath $d.run.artifacts.'dotnet.log' -Tail 20 -Encoding UTF8` でコンパイラーのエラー番号と箇所を確認する。`build-rust` では `cargo.log` を見る。

`phase` が `assertions` なら、`failedAssertions` に対応する実測値を読む。たとえば `replacementRendererCounts` では、各フレームの片手ごとのレンダラー数が期待部品数と一致するかを確認する。

```powershell
$r = Get-Content -Raw -Encoding UTF8 -LiteralPath (Join-Path $dir 'result.json') | ConvertFrom-Json
$expectedPerHand = $null
if ($null -ne $r.observed.expectedParts) { $expectedPerHand = $r.observed.expectedParts.Count }
[pscustomobject]@{
    opened = $r.assertions.expectedDefinitionOpened
    expectedPerHand = $expectedPerHand
    standardFallbackShown = $r.observed.standardFallbackShown
} | ConvertTo-Json -Compress
$r.frames | Select-Object view, phase, @{n='left';e={$_.left.replacementRendererCount}},
    @{n='right';e={$_.right.replacementRendererCount}}
```

`expectedDefinitionOpened` が false で `expectedParts` が null の場合、期待部品数は未取得である。両手の実測が 0 でも「期待部品数 0」とは扱わない。`observed.standardFallbackShown` で標準セイバーへの復帰を確認できる。

同じケースの同じ判定項目、または同じ起動段階で 3 回続けて失敗したら再試行を打ち切る。打ち切るときは、期待値・測定値・試した修正・直近の JSON・PNG・ログの場所（欠落があれば欠落している旨）を記録して報告する。
