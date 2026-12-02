# ScriptSaber Studio Web

Studio Web はブラウザーで `.scriptsaber` を編集し、左右の形状を WebGL2 で確認する制作ツールです。初回は内蔵の Etched Saber が開きます。**AI / Share** では AI に渡すプロンプトの生成、回答の適用、セッションの共有ができます。ローカルの静的ビルドで利用でき、GitHub Pages への公開ワークフローも用意しています。

## 準備とビルド

ビルドには Node.js 22.18.0 以上、npm、Rust 1.88 以上と `wasm32-unknown-unknown` ターゲットを使います。ブラウザーには WebAssembly と WebGL2 が必要です。自動検証には npm のロックファイルに対応する Playwright の Chromium を使います。

リポジトリのルートから以下を実行します。最初の取得には npm と Cargo の依存パッケージおよび Rust ターゲットを取得できる環境が必要です。

```sh
rustup target add wasm32-unknown-unknown
cd tools/Studio/web
npm ci
npm run typecheck
npm test
npm run build
```

以降の npm コマンドも `tools/Studio/web/` で実行します。`npm test` は WASM を生成し、Node.js で WASM ホストの契約と UTF-8／UTF-16 の位置変換・置換をテストします。`npm run build` は Cargo のロックファイルを使い、`-Dwarnings` で `studio-wasm` の WASM Release をビルドしてから TypeScript の型チェックと Vite の本番ビルドを実行します。WASM の生成だけを行うコマンドは `npm run build:wasm` です。Rust 側の ABI 単体テストはリポジトリのルートから次のように実行できます。[Studio の WebAssembly ABI](studio-architecture.md#webassembly-abi-v1)

```sh
cargo test --locked --manifest-path tools/Studio/Cargo.toml -p studio-wasm
```

| 場所 | 用途 |
| --- | --- |
| `target/wasm/wasm32-unknown-unknown/release/studio_wasm.wasm` | npm のビルド手順で Cargo が出力する WASM。 |
| `tools/Studio/web/generated/studio_wasm.wasm` | Vite が取り込む WASM。Cargo の出力をビルド時にコピーする。 |
| `tools/Studio/web/dist/` | 本番用の静的成果物。`index.html` と `assets/` の JavaScript、CSS、WASM を配信する。 |
| `tools/Studio/web/node_modules/` | npm 依存のローカル配置。 |
| `target/web-harness/runs/<runId>/` | WebHarness の結果・ログ・PNG。 |

### 静的成果物をローカルで開く

本番ビルドの後、`tools/Studio/web/` から `/ScriptSaber/` にマウントして確認します。

```sh
npm exec -- vite preview --base /ScriptSaber/ --host 127.0.0.1 --port 4173 --strictPort
```

[ローカルプレビューを開く](http://127.0.0.1:4173/ScriptSaber/)から、末尾の `/` を含む URL でアクセスします。終了は起動したターミナルで `Ctrl+C` です。成果物中の参照は相対パスなので、静的ホストでは `dist/` の中身を配信先のサブパス直下に置けば同じビルドを使えます。WASM の MIME タイプは `application/wasm` です。開発時にソースの変更を反映しながら作業する場合は `npm run dev -- --host 127.0.0.1` を使い、Vite が出力した URL を開きます。

## 作例を編集する

1. **Built-in example** から公式作例を開きます。Etched Saber、Blade and Grip など四つの作例を選べます。
2. **Source** で本文を編集します。Etched Saber の `let body =` の右辺を `section.` まで書くと `extrude` が候補に出ます。`section.extrude(700mm, endScale = 0.15).material(` まで書くと、`etchedSteel` など現在のスコープから参照できる材質を選べます。エディター下端に示す引数ヒントは、入力中の引数を強調します。
3. **Diagnostics** で診断の行・列と理由を確認します。行を選ぶとソースの該当箇所に移動します。評価が途中で止まった場合、3D プレビューはその版で評価できた形と停止位置を示します。先頭の操作から評価できないときは、バナーに表示中の版と停止番号が出ます。
4. **Undo**／**Redo** またはエディター内の `Ctrl+Z`／`Ctrl+Shift+Z`（macOS は `⌘+Z`／`⌘+Shift+Z`）で、本文とプレビューを戻したり進めたりできます。IME の変換候補はエディター内に留まり、入力を確定した時点で Engine の履歴に入ります。
5. **Download source** で、現在の UTF-8 本文を `.scriptsaber` としてブラウザー経由でダウンロードします。手元のファイルを開くには、作業領域へ UTF-8 の `.scriptsaber` を一つドロップします。対応していない拡張子の場合や UTF-8 として読めない場合はステータス欄に理由が出て、開いていた本文が残ります。診断のある `.scriptsaber` も開いて修正できます。

**Preview** の 3D 表示は縦長です。初期表示では左右のセイバーが対応する側に同じ高さで並び、刃先が上、柄が下を向きます。画面幅が狭い場合は、ソースと診断の下にプレビューを表示します。

作例の切り替えやファイルの読み込みで、その文書の履歴が始まります。別の文書を開く前に残したい変更はダウンロードしてください。ドロップした本文の BOM、改行、編集範囲外の文字はダウンロードにも引き継がれます。開いた時点から本文が変わると **Modified** が表示されます。

## 停止位置を選んで断面を編集する

Etched Saber を開き、**Preview** の下にある停止一覧か前後の矢印で操作をたどります。選んだ停止に対応する呼び出しが **Source** で強調されます。文書を開くと表示モードは自動です。**3D**、**2D**、**Split** のボタンで選んだモードは、その文書で停止を移動しても維持されます。

| 停止 | 表示されるもの |
| --- | --- |
| 1〜2 | 箱形のガイドを作り、刃の位置へ移動します。自動表示は 3D です。 |
| 3〜6 | XY 断面を作るので自動表示は 2D に切り替わります。停止4でベジェ曲線、停止5で直線が加わり、停止6で輪郭が閉じます。 |
| 7 | 断面を押し出した刃がガイドと一緒に 3D に現れます。 |
| 13〜14 | 停止13にはガイドがあり、停止14の `delete guide` で消えます。前後の矢印で往復すると、同じ構図で刃とリブを見比べられます。 |

停止4で **Split** を選ぶと、同じ停止のガイドと、10 mm 格子上の断面を同時に確認できます。左側のベジェ制御点 `control1` を選び、Shift を押しながら横に 3 mm 動かして離します。座標は `(-15mm, 8mm)` から `(-12mm, 8mm)` になり、本文では X の数値だけが変わります。ドラッグ中は輪郭を確認し、変更した刃全体は **3D** で停止14に進めると見えます。**Undo** 1 回で元の本文と形に戻り、**Redo** 1 回で同じ編集を適用できます。ドラッグ中の Esc で取り消せます。

式や共有変数から求めた座標を選ぶと、編集できる軸とその理由を確認できます。**Show in source** は由来のあるソース範囲へ移動します。片方の座標が数値リテラルなら、その軸を個別に動かせます。

停止を選んだあと、本文の最初の操作にエラーが入ると、バナーに示された旧版を読み取り専用でたどれます。本文を修正すると元の停止要求に戻り、制御点を再び編集できます。

## 同じ条件でセイバーを見比べる

1. **Preview** の 3D 表示で横にドラッグすると、左右それぞれのセイバーが長手軸まわりに回ります。縦にドラッグすると、画面の水平軸まわりに両方を傾けられます。柄の縞や刃の光の向きを確かめたいときは、キャンバス上でホイールを回して拡大できます。
2. 初回の Etched Saber は **on frame** がオンで、左が 0 m/s（濃い青）、右が 8 m/s（明るい水色）です。右の速度をゆっくり 0 m/s に下げると、右の刃全体が左と同じ濃い青に戻ります。左右とも 0〜12 m/s で操作でき、この作例の色は 8 m/s で上限に達します。**on frame** をオフにすると両方が静止時の色に戻ります。
3. **Controls** を開くと、片手ずつ表示、位置（m）、回転（度）を変えられます。各手の **Reset** はその手の表示・位置・回転を初期値に戻し、速度は引き継ぎます。
4. 別の作例を選ぶか、別の `.scriptsaber` ファイルをドロップします。ドラッグした角度、拡大率、画面の中心と実寸の縮尺、左右の姿勢・速度とフレーム設定を引き継ぎます。同じ構図なら長い刃は長く、小さい鍔は小さく映ります。新しいセイバー全体を収めたいときはプレビュー上部の **Reset** を押します。

Etched Saber の柄の縞は UV 座標に従い、3D ノイズの模様はセイバーに固定されます。視点に対する面の向きが変わると二灯の MatCap の反射が移動します。Compact Prism Core では左右の基本色、面の明暗と、刃の周囲への発光のにじみ（Bloom）を確認できます。フレーム色が適用されていない `playerColor` 部品では、面の色に `emission` を 0〜1 に収めた値を掛けて、にじみの元になる光を求めます。固定色部品と **on frame** で色が更新された部品の発光は面に留まります。

## スイングとトレイルを再生する

**Preview** の操作欄の **swing** をオンにすると、Engine のスイング表示が有効になり、左右のセイバーが作例の `trail` に従った帯を描きます。`on frame` が `trail.名前.color(...)` で更新したトレイルは、その手の速度で評価した色と Bloom アルファ 0 で描かれます。静的な `color = gradient(...)` と `on frame` の `.color(gradient(...))` は、年齢に応じたサンプル色と停止色ごとの Bloom アルファで描かれます。更新の位置は評価時に 0〜1 に収め、前の位置以上にそろえます。`blend = additive`（既定）は加算、`blend = alpha` は `coverage = newness * opacity` で上に重ね、Bloom は加算のままです。複数のトレイルは Engine の `order`（メッシュ中心とカメラの距離が遠い順、同距離は左手、次に定義順）で描きます。**eBPM** は毎分の振り回数で、30〜600 の範囲を外れた値は直前の値に戻ります。**Play** で表示時刻を進め、**Pause** で止めます。運動の周期は `2 * 60 / eBPM` 秒です。Pause した時刻は `swing time` として Engine に保存され、セッション TOML と CLI の表示時刻が一致します。

スイングをオフにすると再生を止め、トレイルを描きません。再生中も視点のドラッグ、拡大、左右の姿勢・速度の操作はそのまま使えます。**Play** は **swing** がオンのときだけ押せます。非表示の手のトレイルは描きません。

## AI に相談して回答を適用する

1. **AI / Share** の **AI Prompt** で、**Request to AI** に依頼を書きます。**Expected AI reply format** で `.scriptsaber` 全文か論理コマンド列を選ぶと、依頼と返答形式がプレビューに反映されます。
2. **Copy AI prompt** でチャットに貼り付けるか、**Download .md** で保存します。編集後はモーダルを開き直すか **Refresh** を押すと更新されます。コピーに失敗した場合は表示されたテキストを選択してコピーできます。
3. **Apply Reply** で返答の種類を選び、貼り付けて **Apply to Studio** を押します。全文には生の本文か、単一の `scriptsaber` コードブロックを含む Markdown を使えます。論理コマンドは1行に1件とし、素のテキストか単一のコードブロックを使います。

**Updated .scriptsaber** の相談文には、返答形式、エラーがある場合の診断、DSL の規則と座標系、検証済みの完全な作例2本、現在の本文が順に入ります。作例をそのまま編集中の場合は、別の検証済み作例を掲載します。**Studio logical commands** を選ぶと、コマンドが参照する版番号、本文の UTF-8 バイト数、カーソル、表示中の停止位置、左右の姿勢・速度とフレーム設定も渡します。

エラーの修正を頼むには、**Request to AI** を空欄にして **AI Prompt** を開きます。**Current Diagnostics** に行・列・メッセージと該当行が入り、既定の依頼は形状と材質を保って修正する内容になります。依頼を書いた場合はその文章と診断の両方を渡します。

形も見せたいときは、**3D** または **Split** でセイバーが見える停止位置と構図を選び、**AI Prompt** の **Copy image** を押してチャットに貼り付けます。画像コピーが使えない場合は、**Save PNG** で保存した画像を添付します。たとえば `blade-and-grip.scriptsaber` の保存名は `blade-and-grip-preview.png` です。画像にはその時点で表示している3Dの構図と背景が入ります。編集中のエラーで旧版を表示している場合、診断は現在の本文、画像は画面に表示中の版に対応します。

全文の貼り付けは **Undo** 1回で元の本文とプレビューに戻り、**Redo** 1回で再適用できます。候補が複数あって特定できない場合は入力欄に回答が残り、理由が表示されます。論理コマンド列の途中で失敗すると、モーダルに失敗行が出ます。成功した行までの変更が本文とプレビューに反映され、同じ文書への連続した本文編集は1回の **Undo** で戻せます。[論理コマンドの例](studio-cli.md#ai-に状態を渡し回答を貼り付ける)

## セッション TOML を共有する

**AI / Share** の **Session TOML** で **Copy TOML** または **Download .toml** を選びます。復元先では同じタブの入力欄に貼り付けて **Restore session** を押すか、UTF-8 の `.toml` ファイルを作業領域にドロップします。

TOML には保存時と編集中の本文、カーソル、要求した停止と実際の表示位置、表示中の旧版が入り、元の `.scriptsaber` ファイルなしで復元できます。左右の表示・姿勢・速度と **on frame** も復元します。Web のドラッグ角・ズーム・中心・縮尺は復元先のプレビューが保持します。表示モードは自動に戻り、新しいセッションで編集履歴が始まります。TOML の内容や UTF-8 が不正な場合は理由が表示され、元の文書で作業を続けられます。

## GitHub Pages に公開する

1. GitHub リポジトリの **Settings → Pages → Build and deployment** で **Source** に **GitHub Actions** を選びます。
2. Studio に関係する変更を `main` に push するか、**Actions** で **Deploy ScriptSaber Studio to GitHub Pages** を選び、`main` を指定して **Run workflow** を実行します。WASM と Web UI のビルド・検証後、`tools/Studio/web/dist/` が公開されます。[公開ワークフロー](../.github/workflows/deploy-studio-pages.yml)
3. 初回デプロイ成功後、公開先で Etched Saber を開き、編集した本文を **Download source** で取得します。[デプロイ後の Studio URL](https://lio784916-dev.github.io/ScriptSaber/)

## WebHarness で検証する

`tools/Studio/web/` で、先に `npm ci` と `npm run build` を実行します。Playwright のパッケージ更新後は、そのバージョンに対応する Chromium を取得します。

```sh
npx playwright install chromium
npm run harness
```

Linux や WSL で Chromium に必要な OS ライブラリが不足する場合は、Playwright が対応するディストリビューションで `npx playwright install --with-deps chromium` を使います。Linux 側の Chromium で日本語が四角に見える場合は、`fc-list :lang=ja` で日本語対応のローカルフォントを確認します。Debian や Ubuntu では `fonts-noto-cjk` を導入できます。WSL でホスト側の既設フォントを使う場合は、対象ディレクトリを指定するローカルの Fontconfig 設定を `FONTCONFIG_FILE` で Chromium に渡せます。Web 版の実行中にフォントを取得する外部通信はありません。

WebHarness は `dist/` を `127.0.0.1` の一時ポートの `/ScriptSaber/` 以下で配信し、Playwright からヘッドレス Chromium を起動します。ビューポートは 1440×900、デバイスピクセル比は 1。WebGL2 は ANGLE／SwiftShader で実行します。ローカル配信元以外への通信を遮断し、外部への接続試行も不合格にします。通常のマウス・キーボード入力、ブラウザーのダウンロード、`DataTransfer` でのファイルドロップを通して操作します。

| 確認対象 | 主な判定 |
| --- | --- |
| 起動と配信 | WASM 応答と実際のインスタンス化、Etched Saber が初期選択された四つの公式作例、主要パネルの表示・重なり・横方向のはみ出し、ページ例外・`console.error`・失敗した通信・外部通信が各 0 件。 |
| WebGL2 | コンテキスト取得、シェーダーリンク成功、GL エラー 0、背景と異なる非黒色の画素が 250 以上。通常幅と狭い幅で縦長のキャンバスと左右の輪郭、プレイヤー色の左右を画素から照合。作例切り替えと色編集後の画素差、Undo／Redo での画素の一致。 |
| 表面効果 | 同じ形状・視点のまま縞、色ノイズ、法線ノイズ、MatCap の各灯を個別に変え、柄・刃・鍔の画素を比較する。基本照明は発光倍率だけを変えた作例で照合する。 |
| Bloom | Compact Prism Core の刃の外側に出るにじみを画素から計測する。Blade and Grip と **on frame** を有効にした Etched Saber では、刃の外側の画素が背景色と一致することを許容丸め誤差内で確認する。 |
| スイングとトレイル | 既定のスイングがオフのまま既存のシルエット・前景画素・Bloom の判定を変えないこと、オンにして一時停止したときにオフでは背景だった画素が明るくなること、オフに戻すと画素が一致することを確認する。 |
| 視点とライブ制御 | ドラッグ・ホイールでの画素変化とリセット後の画素一致、作例とファイルを跨いだ比較条件の保持、左右の速度による刃全体の色の違い、姿勢・片手表示の変更を照合する。動的な操作中の GPU バッファ再転送も計測する。 |
| ステップと断面 | 未閉鎖・閉鎖断面、押し出し、同じ構図でのガイド削除を確認する。制御点のドラッグではダウンロードした本文と断面・押し出し結果を Undo／Redo の前後で照合する。式の由来、ドラッグの取消、旧版での移動と修正後の復帰も確認する。 |
| 編集 | `section.` と `.material(` の候補表示・選択、引数ヒント、コメント後の独立診断と波線、診断から移動した箇所が引数ヒントの表示後も見えること、修正後の診断 0 件、ツールバーとキーボードでの履歴移動。本文が変わらない操作で履歴を増やさず、既存の Redo を保持すること。 |
| 文字入力 | 日本語の変換文字列を二段階で更新しても Engine の版と描画が維持され、確定の一回だけが履歴に積まれること。Android プロファイルで `EditContext` を有効にし、UTF-16 のいずれか一方のサロゲートを共有する絵文字間の置換も確認する。 |
| ファイル | ドロップ中の案内、正しい UTF-8 の読み込み、拡張子と不正 UTF-8 の拒否、拒否時の本文・画素の維持、ダウンロードのファイル名と本文バイトの一致。BOM・CRLF・複数バイト文字を含む入力を編集して未変更部分の保存も確認する。 |
| 共有 | AI プロンプトの返答形式ごとの内容、現在の本文が一度だけ掲載されること、コピー・保存・最新状態、貼り付けの Undo／Redo と途中失敗時の同期、TOML の貼り付け・ドロップ後の本文と画素、無効な入力での状態維持、390×844 の共有モーダルを照合する。保存した PNG を復号して背景の不透明度とセイバーの画素を調べ、画像コピーと保存時の GPU 再転送も検証する。 |

IME の自動シナリオは Chromium DevTools Protocol から合成を指示し、Chromium 自身が発生させる composition イベントと編集結果を観測します。Android プロファイルもヘッドレス Chromium 内の設定です。OS の日本語入力ソフトや実機の入力操作は別の確認範囲です。

### 結果と画面の照合

CLI の終了コードは合格が `0`、不合格が `1` です。標準出力の最後の JSON に `runId`、`directory`、`gateCount`、`failedGates`、`durationMs` が出ます。`durationMs` は一時サーバーの開始、計測、終了処理を含む試行の所要時間です。既定の期限は、配信・ブラウザー起動・初回遷移に 30 秒、画面の準備完了待ちから全シナリオの計測に 60 秒です。通常の Playwright 操作の既定タイムアウトと各終了処理の期限は 5 秒です。

1. 出力された `directory` を開き、`result.json` で `passed` と各 `gates[].passed` が `true`、`failures` が空であることを確認します。失敗したゲートでは `name`、`expected`、`actual` を確認します。`actual` が `null` の項目は未取得で、不合格です。
2. `done.json` が存在し、両 JSON の `runId`、`passed`、`artifacts` が一致することを確認します。`runId` は試行フォルダー名とも照合します。CLI は `result.json`、`harness.log`、取得できた PNG を書き終えてから `done.json` をアトミックに公開し、記録された一覧と実ファイルを照合します。
3. 全項目の合格を確認した同じ試行の PNG を開きます。`full-page.png` でパネル配置、文字、コントラストを、`preview-canvas.png` で Etched Saber の左右を確認します。補完、診断、履歴、合成入力、ドロップ、ファイル拒否の PNG も対象の場面と照合します。

タイムアウト、測定値や必要な PNG の欠落、実行時エラーは不合格です。起動できない場合は `harness.log` の `phase` と `harness.error` で止まった箇所を確認します。再試行は新しい `runId` で行います。同じ検証項目、同じゲート、または同じ起動段階が 3 回連続で失敗したら再試行を止め、期待値と実測値、試した修正、直近の JSON・ログ・取得済み PNG の場所を記録します。結果や測定値を取得できなかった場合は欠落を明示します。

## ソース構成

| ソース | 役割 |
| --- | --- |
| [`tools/Studio/web/`](../tools/Studio/web) | Vite でビルドする Vanilla TypeScript の共通 UI。エディターは CodeMirror 6。 |
| [`src/host.ts`](../tools/Studio/web/src/host.ts) | `StudioHost` の論理コマンド・ファイル入出力の契約、ブラウザー用 `WasmHost` と WebView2 用 `NativeHost`。 |
| [共有モーダル](../tools/Studio/web/src/sharing-panel.ts) と [共有テキストの整形](../tools/Studio/web/src/sharing-format.ts) | AI プロンプトの生成、回答の貼り付け、セッション TOML の共有・復元。 |
| [`src/editor.ts`](../tools/Studio/web/src/editor.ts) と [`src/editor-text.ts`](../tools/Studio/web/src/editor-text.ts) | エディターと Engine の同期、IME と履歴、UTF-8 バイト範囲と UTF-16 位置の相互変換。 |
| [`src/preview.ts`](../tools/Studio/web/src/preview.ts) と [`src/surface-shader.ts`](../tools/Studio/web/src/surface-shader.ts) | 部品ごとの WebGL2 描画と、PC Mod に沿った表面シェーダー。 |
| [`src/step-controls.ts`](../tools/Studio/web/src/step-controls.ts) と [`src/section2d.ts`](../tools/Studio/web/src/section2d.ts) | 停止選択、表示モード、SVG 断面と制御点の操作。 |
| [`tools/Studio/wasm/`](../tools/Studio/wasm) と [`tools/Studio/engine/`](../tools/Studio/engine) | 生の WASM ABI と、CLI と共有する Engine。 |
| [`tools/Studio/web/harness/`](../tools/Studio/web/harness) | 本番静的成果物を使う開発用の自動検証 CLI。 |
