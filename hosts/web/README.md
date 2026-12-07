# ScriptSaber Web

WebGL2 が使えるブラウザーで起動すると、内蔵作例を選べるビューワーが開きます。任意の `.scriptsaber` は画面へドロップするか、右上の「Import files」から追加できます。作品を選んで「Studio」を開き、「Save & apply」で編集したファイルをダウンロードし、選択をビューワーへ反映します。

横長では左に **Sabers（作品一覧）**・**Adjustments（調整）**・**Events（イベント）** のタブ、右に 3D プレビューとラベル欄、**Studio**・**Reset（初期値）**・**Save（保存）** を置きます。縦長ではプレビュー側が上、タブ側が下です。

作品と **Save** で保存した選択・設定は、配信 URL のディレクトリー単位でブラウザーの IndexedDB に保存します。別のブラウザーで開くときは、ダウンロードしたファイルを読み込んでください。読み込んだファイルの上限は UTF-8 で 65,536 バイトです。入出力時に BOM や改行を変換しません。保存時はブラウザーのダウンロード設定が適用されます。ビューワーの保存結果はヘッダーに表示します。Studio の「Apply」は現在のセッションだけに反映します。

本文の選択・履歴・補完の処理は共通ランタイムで行います。ソース欄では矢印、Home、End、Shift による選択、Ctrl または Command と A/C/X/V/Z、Ctrl+Y または Shift を伴う Ctrl/Command+Z を使えます。IME の変換中と確定時の入力をそれぞれ本体へ渡します。Share 画面のコピー・貼り付けボタンはブラウザーのクリップボード機能を使うため、HTTPS または localhost で開いてください。

## ビルド

リポジトリのルートで実行します。Node.js 20 以降と、`wasm32-unknown-unknown` を追加した Rust が必要です。

```sh
rustup target add wasm32-unknown-unknown
node hosts/web/build.mjs
python3 -m http.server 4173 --directory target/web/dist
```

`http://localhost:4173/` を開きます。Cargo の依存がキャッシュにある場合はビルドに `--offline` を追加できます。`target/web/dist/` を静的サイトの成果物として配布します。HTML から JavaScript と WASM を相対 URL で読み込むため、GitHub Pages のプロジェクト用サブパスでも同じ成果物を使えます。HTTP サーバーは `.wasm` を `application/wasm` で配信できます。

`scriptsaber.wasm` は Windows の DLL と同じ `scriptsaber` クレートと [C ABI](../../docs/unified-runtime-abi.md) から生成します。Web ホストは UI メッシュと R8 SDF アトラス、共通カメラのメッシュ・材質・トレイルを WebGL2 で描画し、入力とブラウザー入出力を ABI へ渡します。ビューワーと Studio は同じスイングを使い、姿勢と速度に合う色とトレイルを本体から受け取ります。どちらも直立で停止した状態から始まります。「Faster（速く）」で 15 BPM から再生し、再生中は倍速にします。「Slower（遅く）」は 15 BPM を下限として半速にし、15 BPM で押すと振り角が 0° に戻って軌跡が消えます。固定視点で切っ先を上に向け、3D 表示に自動で収めます。矩形内から横にドラッグすると長軸の周りに回転し、表示幅で 1 回転します。停止すると長軸の角度は保たれます。Studio の XY 断面では、ドラッグで制御点を編集できます。

静的成果物に、本体の MIT ライセンスを `LICENSE`、フォントのライセンスを `OFL-1.1.txt` で同梱します。

## Chromium での検証

同じ本番成果物を `/preview/scriptsaber/` で配信し、Chromium の実際の WebGL2 描画とブラウザー入出力を Playwright で検証します。テスト用の依存はブラウザーへの配布に含めません。

```sh
npm ci --prefix hosts/web/tests
npm exec --prefix hosts/web/tests -- playwright install chromium
node hosts/web/build.mjs --offline
node hosts/web/tests/run.mjs
```

成功・失敗の JSON とキャプチャは `target/web/runs/<runId>/` に出力します。追加で `SCRIPTSABER_PC_SURFACE_RESULTS` に実機 TestHarness の材質検証済み `result.json` を指定すると、両ホストの Linear 色と対象ケースの sRGB 色を照合します。複数のパスは OS の PATH 区切り文字で連結します。

## GitHub Pages で公開する

初回はリポジトリの Pages 設定で配信元に GitHub Actions を選びます。公開が承認されたら、対象パスの変更を `main` に push するか、Actions の **Deploy ScriptSaber Web to GitHub Pages** を `main` で実行します。ワークフローは WASM と静的サイトをビルドし、Chromium の検証に通った `target/web/dist/` を配信します。[Pages ワークフロー](../../.github/workflows/deploy-web-pages.yml)

公開 URL を開き、ビューワーから Etched Saber を選んで Studio を開きます。`bodyRest` を変更し、プレビューの更新と **Save & apply** で .scriptsaber をダウンロードできることを確認します。
