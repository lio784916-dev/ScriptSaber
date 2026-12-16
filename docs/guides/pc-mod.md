# PC Mod の導入・ビルド・構成

Beat Saber PC Mod（`mod/ScriptSaber`）の導入、ビルド、ゲーム内操作、および内部構成の手順書。
言語構文は [言語仕様](../spec/language.md)、3 レンダラー間の描画規則は [描画の再現契約](../spec/rendering-contract.md)、C ABI と DLL 共有は [C ABI 契約](../spec/abi.md) を参照する。

## 配布 ZIP から導入する

配布先は [配布ページ](https://lio784916-dev.github.io/ScriptSaber/)・[導入ガイド](https://lio784916-dev.github.io/ScriptSaber/guide.html)（実体は [GitHub Releases](https://github.com/lio784916-dev/ScriptSaber/releases)）です。Windows x64 の Beat Saber 1.40.8・1.39.1・1.34.2・1.29.1 のいずれかに、[版プロファイル](../../mod/GameVersions.props) の範囲の BSIPA と BeatSaberMarkupLanguage（BSML）を用意し、BSManager の **Mod** タブへ対応バージョンの Mod ZIP をドラッグ＆ドロップして Beat Saber を起動します（BSIPA の `IPA/Pending` 経由で自動配置されます）。手動で入れる場合はゲームを終了して ZIP をゲームフォルダー直下に展開し、`Plugins/ScriptSaber.dll` と `Libs/Native/scriptsaber.dll` が配置されたことを確認します。内蔵作例は本体に組み込まれているため、自作の `.scriptsaber` だけを `UserData/ScriptSaber/` に置きます。

## ソースからビルドする

Windows x64 の Beat Saber に、[版プロファイル](../../mod/GameVersions.props) の依存条件を満たす BSIPA と BSML（`Plugins/BSML.dll`）を導入する。Rust の Windows MSVC ツールチェーン、.NET Framework 4.7.2 Targeting Pack、プロファイル指定の Unity Editor を用意し、PowerShell でリポジトリのルートから実行する。

```powershell
$beatSaberDir = 'C:\path\to\BSManager\BSInstances\1.40.8'
cargo build --offline --locked --release --target x86_64-pc-windows-msvc --target-dir target -p scriptsaber
dotnet build .\mod\ScriptSaber\ScriptSaber.csproj -c Release "-p:BeatSaberDir=$beatSaberDir"
```

`dotnet build` は `BeatSaberDir` からゲーム版を検出し、その版のプロファイルで manifest を生成する。必要に応じて Unity Hub の標準インストール先にある Editor を使い、Surface・Trail・Ui の Direct3D 11 シェーダーを `target/shaders/<Unity 版>/scriptsaber-shaders.bundle` に生成して Mod DLL に組み込む。手動生成は `./tools/BuildShaderBundle.ps1 -UnityVersion <Unity 版>`、生成済みバンドルの指定は `-p:ScriptSaberShaderBundle=<ファイルのパス>` を使う。

ゲームを終了してから次を配置する。

| リポジトリ内のファイル | ゲームディレクトリ内の配置先 |
| --- | --- |
| `target/dotnet/bin/ScriptSaber/release/ScriptSaber.dll` | `Plugins/ScriptSaber.dll` |
| `target/x86_64-pc-windows-msvc/release/scriptsaber.dll` | `Libs/Native/scriptsaber.dll` |
| 自作の `.scriptsaber` | `UserData/ScriptSaber/` 直下 |

Windows デスクトップアプリは exe と同じフォルダーの DLL を読み込む。`--beat-saber` などで同じゲームの `UserData/ScriptSaber/` を開くと、DLL の配置にかかわらず PC Mod と設定（`runtime-state.json`）・調整派生ファイル（`adjusted/<親 Content ID>.scriptsaber`）を共有する。

## ゲーム内操作の概要

メインメニュー左の Mod 一覧から **ScriptSaber** を開くと 3 ペイン曲面画面（左：有効切替・Reset・再読込・言語、正面：手持ち／ポインター・模型操作・スイング・ステップ実行、右：作品一覧・調整・イベント・ソース）が開く。Solo 選曲中の **Mods → ScriptSaber** ではソースを除くクイック操作を行う。

- **手持ちプレビュー**：専用画面を開くと両手に実寸でセイバーを持てる（1.29.1 と 1.34.2 ではゲームが標準プレハブを読み込むまで手持ちの `stock` のみ省略。通常ソロを一度開始すると表示される）。切替は非永続。
- **模型操作**：正面ペインにレーザーを向けた状態で、右スティック左右で長軸回転、上下で 0.5〜4 倍ズーム（デッドゾーン 0.2）、レーザー横ドラッグでも長軸回転できる。
- **共通調整と保存**：太さ・長さ・トレイル長（50〜200%）、トレイル不透明度（0〜200%）、トレイル色、表示切替と作者 `param` を派生ファイルへ自動保存する。外観のみに作用し、当たり判定・スコアはゲーム標準のまま。
- **AI・セッション TOML**：Desktop（`--beat-saber DIR`）または Web Studio で使用する（[Desktop の AI 操作](../../hosts/desktop/README.md#ai-とセッション-toml)）。

## VR 固有の懸念をヘッドセットで確認する

通常の外観確認は [TestHarness CLI](test-harness.md) による FPFC 計測と撮影で完了とする。左右眼の描画差、立体視での奥行き、装着時の操作感など、具体的な VR 固有の懸念がある場合に限りヘッドセットで確認する。

- 3 ペインの文字の読みやすさ・見渡しやすさ、左右眼の描画差、パネルと正面展示の奥行き。
- 正面照射時にスティック左右で回転、上下でズームし、左右ペインの照射中はどちらも動かないこと。模型のレーザー横ドラッグで回転し、縦ドラッグだけでは視点が変わらないこと。
- 専用画面・Solo・ソースで初期の模型全体がプレビュー枠の中央に収まり、回転・ズーム・スイング中にグリッドやトレイルがパネルに隠れないこと。両手に持ったときの位置・実寸・操作への非干渉、金属の映り込み。

ソロプレイの手動確認を行う場合は `Logs/_latest.log` で `ScriptSaber runtime ready for standard solo play and the viewer.` および適用ログ `ScriptSaber applied` を確認する。

## PC Mod の構成

`mod/ScriptSaber/` は単一の Mod DLL を作る。ルートの `Plugin` が共有資材を用意し、各機能を起動・停止する。[版プロファイル](../../mod/GameVersions.props) がゲーム版ごとに Unity 版、BSIPA・BSML の依存条件、[TestHarness の検査段階](test-harness.md#testharness-の構成)（`full` / `smoke`）を定める。

- `Host/`：カタログとファイルの永続化。`Interop/`：ランタイムと ABI の接続。`Unity/`・`Shaders/`：共有描画資材。
- `Sabers/`：曲中のセイバーと手持ちプレビュー。`Viewer/`：メニューと展示プレビュー（手持ちには `Sabers/` を利用）。
- `Host/`・`Interop/`・`Unity/` は両機能から利用でき、機能側への参照を持たない。
- `Game/`：Beat Saber の版差を閉じ込める接点フォルダー（対象版以下の最大版名ファイルを 1 つ選択、`#if` 禁止）。全単位から参照でき、`Game/` から他単位への参照は禁止する。

起動時に `GameMembers` と `SaberColorHooks` が必要とする必須メンバーを自己診断し、1 つでも欠けていればネイティブ DLL ロード・パッチ適用・メニュー登録の前に Mod を無効化してログへ出す。

任意の SiraUtil 連携はパッチ適用時に別途確認し、対象が見つかったときだけ有効にする。

`Game/` の接点：

- `MenuRegistration`：メニューボタンと Solo タブを 1.29.1・1.34.2 では開始時、1.39.1・1.40.8 ではメインメニュー初期化時に登録する。

- `SaberMotion`：描画用の刃元・先端ワールド座標と移動履歴。
- `SaberColorHooks`：モデル初期化時のプレイヤー色設定・初期化完了、対応版での配色変更完了通知。
- `HandheldAnchor`：手持ちプレビューをメニューのレーザー基準へ合わせる。
- `HandheldTrail`：手持ち用の標準トレイルひな型取得（読み込み中と取得不能を区別）。
- `PointerController`：現在レーザーと UI 入力を担当するコントローラー。
