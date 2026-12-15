# ScriptSaber Web

Beat Saber プレイヤーとセイバー制作者向けの配布ページです。トップページ（`index.html`）の上部枠内で WebGL2 の Studio が起動し、下部のカード内から `releases.json` に基づく直ダウンロードリンクで PC Mod ZIP（Beat Saber 対応バージョン別）と Windows アプリ ZIP を直接入手できます。Studio はツールバーの **全画面 / Fullscreen** で広げ、**全画面を終了 / Exit fullscreen** または Esc で枠内へ戻せます。960×600 以上を想定し、1280×720 以上を推奨します。

最新版のリンクと版別の BSIPA・BSML 要件は `releases.json` からビルド時に両ページへ書き込みます。JavaScript が無効でも全対応版を選択できます。`./tools/CheckReleaseManifest.ps1` で最新の配布表と `mod/GameVersions.props` を照合できます。

導入・使い方ガイド（`guide.html`）には BSManager への ZIP ドロップ導入手順、使い方、任意の Windows アプリ案内、折りたたみ式の更新履歴をまとめています。アクセス解析（訪問数カウント）は組み込まず、ダウンロード数の集計は GitHub Releases 側で行います。

配布ページと Studio 内の表示言語はブラウザーの設定から選ばれ、ヘッダーの **JP / EN** で一括して切り替えられます。3D プレビュー内のドラッグで視点を動かし、ホイールで拡大・縮小できます。作品一覧などではホイールでリストが、枠の外ではページ全体がスクロールします。

作品はドラッグ＆ドロップ、または **File → Import files（ファイルを開く）** で毎回新しい作品として取り込みます。大文字と小文字を区別し、同名の作品がある場合は `Blue (1).scriptsaber`、`Blue (2).scriptsaber` のように空き番号を付けます。ファイル名の長さの上限を超えるときだけ、番号の前の部分を末尾から短くします。

**Source（ソース）** の **Save（保存）** は UTF-8 の `.scriptsaber` を IndexedDB に保存してダウンロードします。既存作品を更新するときは Web 上でその作品を開き、編集して保存します。別タブで先に同名の作品が作成された場合や、編集中に元の作品が更新・削除された場合は、上書きを中止して編集中の本文を保持します。ファイル名を変えて再度保存してください。

作品と設定は配信 URL のディレクトリーごとに復元されます。外部作品は4,096件まで、一覧の UTF-8 JSON は2 MiBまでです。上限を超える書き込みは確定しません。起動時にデータを復元できなかった場合は保存と取込を停止し、ブラウザーの既存データを保持します。[Studio の保存と復元](../../docs/spec/architecture.md#2-ワークスペースと永続化契約)

**AI** タブの **Copy AI guide** でガイドをコピーし、チャット AI の返信を **Paste & Run** で実行します。セッション TOML の共有は **File** メニューから行えます。クリップボード操作には HTTPS または localhost を使用します。[AI とセッション TOML の設計](../../docs/spec/architecture.md#セッション-toml-と-ai-ワークフロー)

## ビルド

リポジトリのルートで実行します。Node.js 20 以降と、`wasm32-unknown-unknown` を追加した Rust が必要です。初回と依存更新時は [Rust の準備](../../docs/guides/commands.md#rust-ワークスペース) を済ませます。

```sh
node hosts/web/build.mjs --offline
python3 -m http.server 4173 --directory target/web/dist
```

ブラウザーで `http://localhost:4173/` を開きます。Rust ターゲットと Cargo の依存が揃っていれば、`node hosts/web/build.mjs --offline` でネット接続なしにビルドできます。`target/web/dist/` には HTML、CSS、ES モジュール、WASM、MIT と OFL のライセンスが揃います。アセットは相対 URL で読み込むため、任意の配信サブパスやオフラインのローカル HTTP サーバーでも動きます。`.wasm` は `application/wasm` で配信します。

WebGL の描画が中断したときは、確定済みの本文を保持し、ドラッグと未確定の文字変換を解除します。復帰までの入力は反映しません。描画を再開できない場合は画面にエラーを表示します。

WASM は Windows DLL と同じ `scriptsaber` クレートから生成します。Web ホストは C ABI 経由で共通 UI と描画データを受け取り、WebGL2 で表示します。[統合ランタイム C ABI](../../docs/spec/abi.md)

## Chromium での検証

```sh
npm ci --prefix hosts/web/tests
npm exec --prefix hosts/web/tests -- playwright install chromium
node hosts/web/build.mjs --offline
node hosts/web/tests/run.mjs
```

本番成果物を `/preview/scriptsaber/` で配信し、日英のトップページ、導入・使い方ガイド（`guide.html`）、全画面切替を確認します。960×600 と 1280×720 の Studio でレイアウト、描画、ブラウザー入出力、保存と復元を検証します。結果の JSON と `landing-page-en.png`、`landing-page-ja.png`、`guide-page-en.png`、`guide-page-ja.png` などの画像は `target/web/runs/<runId>/` に出力します。

環境変数 `SCRIPTSABER_PC_SURFACE_RESULTS` に材質検証済みの TestHarness の `result.json` を指定すると、実機と Web の色を照合できます。複数パスは OS の PATH 区切り文字で連結します。

### Windows アプリと球の色を比較する

リポジトリのルートから Windows PowerShell で実行します。[Windows のビルド環境](../desktop/README.md) と上記の Web 検証環境を使います。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File hosts/desktop/Build.ps1
if ($LASTEXITCODE -ne 0) { throw 'Desktop build failed' }
$env:SCRIPTSABER_DESKTOP_SURFACES = node hosts/web/tests/desktop-surfaces.mjs
if ($LASTEXITCODE -ne 0) { throw 'Desktop capture failed' }
try { node hosts/web/tests/run.mjs }
finally { Remove-Item Env:SCRIPTSABER_DESKTOP_SURFACES }
```

撮影スクリプトは `target/desktop-surfaces-*/` に金属度2通り・粗さ3通りの組み合わせと、無照明・色ノイズ・法線ノイズを区別する5条件の本文と正面512×512の画像を作ります。WSL で Web 試験を実行する場合は、撮影後に出力先を WSL のパスに変換して同じ環境変数に指定します。`desktop-surface-mean-srgb` は球の内側で飽和画素を除き、各組4万画素超で各チャンネルの平均差が 2/255 以下かを判定します。

## GitHub Pages で公開する

Pages の配信元に GitHub Actions を指定します。承認後に対象パスの変更を `main` に push するか、**Deploy ScriptSaber Web to GitHub Pages** を `main` で実行します。配布表と生成済み ABI 宣言の照合、Chromium の検証を通過した `target/web/dist/` が配信されます。[Pages ワークフロー](../../.github/workflows/deploy-web-pages.yml)

公開 URL で Studio が起動したら、作品一覧から **Pro** を選び、ソースを別名で保存して `.scriptsaber` をダウンロードできることを確認します。
