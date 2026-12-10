# ScriptSaber Web

WebGL2 に対応したブラウザーで開きます。論理 960×600 以上を想定し、1280×720 以上を推奨します。左に 3D プレビューとスイング操作、右に **Sabers（作品一覧）**、**Adjustments（調整）**、**Events（イベント）**、**Source（ソース）**、**AI** の 5 タブを表示します。作品は画面へドロップするか、左上の **File（ファイル）** メニューの **Import files（ファイルを開く）** から追加します。

3D プレビューでは横ドラッグで長軸回転、縦ドラッグで見下ろす角度の調整、ホイールの上・下で拡大・縮小ができます。**Reset view（視点リセット）** は 10 cm 間隔のグリッドがある初期視点に戻します。AI の `capture` が設定した視点とフォーカスも、撮影後に画面から操作できます。

**Events** には選択中のセイバーが参照する組み込みイベントが並びます。表示された種類の有効設定を切り替え、各行の試射ボタンでプレビューを確認できます。`events.combo` を参照する作品では、同じタブで試射用コンボを増減し、`0` で戻せます。組み込みイベントとコンボのどちらも参照しない作品には「このセイバーにはイベントの演出がありません」と表示します。

選択作品、表示言語、イベントの設定、最後に再生したスイングの BPM は、配信 URL のディレクトリー単位で IndexedDB に自動保存されます。調整は作者のファイルを保ったまま、同じ IndexedDB の `adjusted/<親 Content ID>.scriptsaber` に自動保存され、次回の起動で復元されます。**Reset（初期値）** で派生版を削除して作者の作品に戻し、イベントをすべて有効にして長軸回転を初期化します。

調整タブではスライダー左端の **←** で、その項目だけを初期値に戻せます。共通調整の倍率は 100%、作者パラメーターは作者が宣言した既定値に戻ります。軌跡を作品の色に戻すには **軌跡の色** をオフにします。

**Source（ソース）** では上部で保存ファイル名を指定し、本文を編集できます。本文の変更はセッション内のドラフトに残ります。**Revert（戻す）** で最後に保存した本文に戻り、**Save（保存）** を押すと IndexedDB に保存して同じファイルをダウンロードします。ブラウザーのダウンロード設定はこの明示的な保存に適用されます。ファイルは UTF-8 で 65,536 バイトまで扱えます。

**Isolate（対象のみ）** をオンにすると、3D 表示で選択中のステップが対象とする右手の部品だけを拡大して表示します。一致する部品のないステップでは通常の表示に戻ります。

本文の選択・履歴・補完の処理は共通ランタイムで行います。ソース欄では矢印、Home、End、Shift による選択、Ctrl または Command と A/C/X/V/Z、Ctrl+Y または Shift を伴う Ctrl/Command+Z を使えます。IME の変換中と確定時の入力をそれぞれ本体へ渡します。

**AI** タブの **Copy AI guide** でガイドをコピーし、チャットの最初に貼ります。返信の `scriptsaber-ai` コードブロックを **Paste & Run** で実行すると、`get` や `write` の結果を自動でコピーします。`capture` はプレビュー領域の `image/png` をコピーします。Agent AI と `live ai` は Desktop で使えます。[Desktop の AI 操作](../desktop/README.md#ai-とセッション-toml)

`diagnostics` は診断とファイル名・編集状態を返し、`get --fields source,diagnostics` のように取得項目を絞れます。`step blade.body` は完全一致する最後の操作を選び、`bounds blade.body` は最終形状の境界を mm 単位で返します。`new` で 1 m のスターターを開き、`save [NAME]` でワークスペースを保存します。

`capture` の既定は最終ステップの 3D、直立停止、ステップ強調なしです。`capture view top focus grip zoom 2` は右手の柄を刃先側から拡大します。`focus z=-200mm` は指定位置の前後 60 mm、`focus z=-250mm..-150mm` は明示した Z 範囲に構図を合わせます。`isolate` を添えると、3D で `focus` または `step` の対象のメッシュだけを描画します。

`step` で対象名を指定すると最後の形状操作を優先し、`step PART mode material` では最後の材質操作を撮影します。`focus` を指定すると表示は既定で 3D になります。`mode` で表示モードを指定でき、`highlight` で選択箇所を着色できます。`size 1024` や `size 1280x720` を付けると、キャンバスの表示寸法にかかわらず各辺 256～2048 ピクセルでプレビューの PNG をコピーできます。

**File（ファイル）** の **Export session TOML** と **Import session TOML** で、デバッグ用のセッションをクリップボード経由で出力・復元できます。AI とセッション TOML の操作は、HTTPS または localhost でブラウザーのクリップボードを許可して使用します。

## ビルド

リポジトリのルートで実行します。Node.js 20 以降と、`wasm32-unknown-unknown` を追加した Rust が必要です。

```sh
rustup target add wasm32-unknown-unknown
node hosts/web/build.mjs
python3 -m http.server 4173 --directory target/web/dist
```

`http://localhost:4173/` を開きます。Cargo の依存がキャッシュにある場合はビルドに `--offline` を追加できます。`target/web/dist/` を静的サイトの成果物として配布します。HTML から JavaScript と WASM を相対 URL で読み込むため、GitHub Pages のプロジェクト用サブパスでも同じ成果物を使えます。HTTP サーバーは `.wasm` を `application/wasm` で配信できます。

`scriptsaber.wasm` は Windows の DLL と同じ `scriptsaber` クレートと [C ABI](../../docs/unified-runtime-abi.md) から生成します。Web ホストは UI メッシュと R8 SDF アトラス、共通カメラのメッシュ・材質・トレイルを WebGL2 で描画し、入力とブラウザー入出力を ABI へ渡します。左側のプレビューはタブを切り替えてもスイングを保ち、姿勢と速度に合う色とトレイルを本体から受け取ります。起動時は直立で停止し、保存した BPM を表示します。**Play（再生）** で表示中の BPM から再生します。初回は 15 BPM です。**Faster（速く）** は停止中なら 15 BPM で再生し、再生中なら倍速にします。**Slower（遅く）** は再生中のテンポを 15 BPM を下限として半分にし、15 BPM で押すと停止して軌跡が消えます。固定視点で切っ先を上に向け、3D 表示に自動で収めます。矩形内から横にドラッグすると長軸の周りに回転し、表示幅で 1 回転します。停止すると長軸の角度は保たれます。ソースタブでは選択中のステップに応じて 3D・XY 断面・テクスチャ・材質を表示し、プレビュー枠内の左上で現在のモードを強調します。`path2` の XY 断面では、ドラッグで制御点を編集できます。

静的成果物に、本体の MIT ライセンスを `LICENSE`、フォントのライセンスを `OFL-1.1.txt` で同梱します。

## Chromium での検証

同じ本番成果物を `/preview/scriptsaber/` で配信し、Chromium の実際の WebGL2 描画とブラウザー入出力を Playwright で検証します。テスト用の依存はブラウザーへの配布に含めません。

```sh
npm ci --prefix hosts/web/tests
npm exec --prefix hosts/web/tests -- playwright install chromium
node hosts/web/build.mjs --offline
node hosts/web/tests/run.mjs
```

960×600 と 1280×720 の英語・日本語で 5 タブとファイルメニューを撮影し、IndexedDB の永続化、試射、ソース編集・ダウンロード、AI のテキスト・PNG クリップボード、セッション TOML の復元を検証します。成功・失敗の JSON とキャプチャは `target/web/runs/<runId>/` に出力します。追加で `SCRIPTSABER_PC_SURFACE_RESULTS` に実機 TestHarness の材質検証済み `result.json` を指定すると、両ホストの Linear 色と対象ケースの sRGB 色を照合します。複数のパスは OS の PATH 区切り文字で連結します。

## GitHub Pages で公開する

初回はリポジトリの Pages 設定で配信元に GitHub Actions を選びます。公開が承認されたら、対象パスの変更を `main` に push するか、Actions の **Deploy ScriptSaber Web to GitHub Pages** を `main` で実行します。ワークフローは WASM と静的サイトをビルドし、Chromium の検証に通った `target/web/dist/` を配信します。[Pages ワークフロー](../../.github/workflows/deploy-web-pages.yml)

公開 URL を開き、作品一覧で Etched Saber を選んで **Source（ソース）** を開きます。`bodyRest` を変更し、プレビューが更新され、**Save（保存）** で `.scriptsaber` がダウンロードされることを確認します。
