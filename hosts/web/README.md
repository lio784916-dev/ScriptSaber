# ScriptSaber Web

Beat Saber プレイヤーとセイバー制作者向けの配布ページです。上部の枠内で WebGL2 の Studio が起動し、ダウンロードリンクと導入手順を周囲に表示します。Studio はツールバーの **全画面 / Fullscreen** で広げ、**全画面を終了 / Exit fullscreen** または Esc で枠内へ戻せます。960×600 以上を想定し、1280×720 以上を推奨します。

配布ページの表示言語はブラウザーの設定から選ばれ、ヘッダーの **JP / EN** で切り替えられます。Studio 内の表示言語は **File（ファイル）** メニューで設定します。3D プレビュー内のドラッグで視点を動かし、ホイールで拡大・縮小できます。作品一覧などではホイールでリストが、枠の外ではページ全体がスクロールします。

作品はドラッグ＆ドロップ、または **File → Import files（ファイルを開く）** で取り込めます。**Source（ソース）** の **Save（保存）** は UTF-8 の `.scriptsaber` を IndexedDB に保存してダウンロードします。設定や調整した作品は配信 URL のディレクトリーごとに復元されます。[Studio の保存と復元](../../docs/studio-architecture.md)

**AI** タブの **Copy AI guide** でガイドをコピーし、チャット AI の返信を **Paste & Run** で実行します。セッション TOML の共有は **File** メニューから行えます。クリップボード操作には HTTPS または localhost を使用します。[AI とセッション TOML の設計](../../docs/studio-architecture.md#セッション-toml-と-ai)

## ビルド

リポジトリのルートで実行します。Node.js 20 以降と、`wasm32-unknown-unknown` を追加した Rust が必要です。

```sh
rustup target add wasm32-unknown-unknown
node hosts/web/build.mjs
python3 -m http.server 4173 --directory target/web/dist
```

ブラウザーで `http://localhost:4173/` を開きます。Rust ターゲットと Cargo の依存が揃っていれば、`node hosts/web/build.mjs --offline` でネット接続なしにビルドできます。`target/web/dist/` には HTML、CSS、ES モジュール、WASM、MIT と OFL のライセンスが揃います。アセットは相対 URL で読み込むため、任意の配信サブパスやオフラインのローカル HTTP サーバーでも動きます。`.wasm` は `application/wasm` で配信します。

WASM は Windows DLL と同じ `scriptsaber` クレートから生成します。Web ホストは C ABI 経由で共通 UI と描画データを受け取り、WebGL2 で表示します。[統合ランタイム C ABI](../../docs/unified-runtime-abi.md)

## Chromium での検証

```sh
npm ci --prefix hosts/web/tests
npm exec --prefix hosts/web/tests -- playwright install chromium
node hosts/web/build.mjs --offline
node hosts/web/tests/run.mjs
```

本番成果物を `/preview/scriptsaber/` で配信し、日英の配布ページと全画面切替を確認します。960×600 と 1280×720 の Studio でレイアウト、描画、ブラウザー入出力、保存と復元を検証します。結果の JSON と `landing-page-en.png`、`landing-page-ja.png` などの画像は `target/web/runs/<runId>/` に出力します。

環境変数 `SCRIPTSABER_PC_SURFACE_RESULTS` に材質検証済みの TestHarness の `result.json` を指定すると、実機と Web の色を照合できます。複数パスは OS の PATH 区切り文字で連結します。

## GitHub Pages で公開する

Pages の配信元に GitHub Actions を指定します。承認後に対象パスの変更を `main` に push するか、**Deploy ScriptSaber Web to GitHub Pages** を `main` で実行します。Chromium の検証を通過した `target/web/dist/` が配信されます。[Pages ワークフロー](../../.github/workflows/deploy-web-pages.yml)

公開 URL で Studio が起動したら、作品一覧から **Pro** を選び、ソースを別名で保存して `.scriptsaber` をダウンロードできることを確認します。
