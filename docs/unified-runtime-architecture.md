# 単一本体・単一窓口アーキテクチャ設計

ScriptSaber は、**作品の選択・調整・ソース編集を 1 つの Rust 製本体に統合し、Beat Saber Mod（VR）・Windows デスクトップアプリ・Web アプリが共通の ABI を呼ぶ**アーキテクチャを採用する。

この設計の目的は次の 3 点である。

1. **UI の確認にゲームを不要にする。** ゲーム内 UI を生成する本体をゲームから独立させ、デスクトップの画面とバッチ操作で同じ描画データと ABI を検証する。
2. **ゲームへの依存を最小化する。** Beat Saber 側はレーザー入力・UI メッシュ描画・ゲーム内の 3D セイバー適用を担当する。
3. **窓口と製品を一本化する。** Mod・デスクトップ・Web の 3 ホストが同じ本体と契約を通ることで、解析、編集、UI 状態とセイバー評価の実装を共有する。

## 設計の制約

- **単一本体・単一窓口。** すべてのホストは、単一の公開窓口クレート `scriptsaber`（`cdylib`）だけを呼び出す。C ABI はアプリ本体を経由してセイバーを処理する。
- **Windows は物理的に同一の DLL。** Beat Saber PC Mod と Windows デスクトップアプリ（`ScriptSaber.exe`）は、物理的に同一の `scriptsaber.dll` をロードし、同一の C ABI を通す。デスクトップアプリでの動作確認（GUI・コマンド操作）が、そのまま Mod が使う DLL と C ABI の検証になる。
- **Web は同一本体の WASM ビルド。** ブラウザー仕様上 `.dll` は直接読めないため、まったく同じ `scriptsaber` クレート・同一の単一窓口を `wasm32-unknown-unknown` でビルドした `scriptsaber.wasm` を極薄の HTML/JS から呼ぶ。
- **共通ベクター UI。** 本体は 2D 三角形メッシュと動的 SDF フォントアトラスを出力し、ホストは画面や曲面パネルに描画する。既定の同梱フォントは Noto Sans Mono CJK JP Regular（OTF、SIL OFL 1.1）。`crates/ui/src/font.rs` が参照する同梱ファイルを TTF または OTF に差し替えて再ビルドできる。字形と送り幅の読み取りは `ttf-parser` が担う。
- **デスクトップでの自動操作。** `ScriptSaber.exe` が、起動中の画面へのライブ操作と、同じ GPU 描画経路を使う非表示バッチでの PNG・JSON 出力を提供する。
- **OS・ゲーム I/O の分離。** `scriptsaber` 本体自身はディスクや OS ダイアログを直接触らない。ファイル読み書き、ディレクトリ一覧、設定保存、クリップボードはホスト側が担い、本体とデータ・要求キューでやり取りする。

## モジュール・クレート構成

3 ホストは `scriptsaber` の C ABI を経由して `scriptsaber-app` を呼ぶ。編集・診断・補完と編集中のプレビュー、AI コマンドは `scriptsaber-studio` が担う。画面の表示データ型とペインレイアウトは `scriptsaber-views` が担う。Viewer と Studio のシーン配置・カメラ・描画データは `scriptsaber-preview` が担う。作品カタログと画面なしの編集・評価は `scriptsaber-authoring` が担う。構文解析・静的評価・フレームコンパイルは `scriptsaber-lang`、文書解析と補完は `scriptsaber-analysis`、形状生成は `scriptsaber-geometry`、フレーム実行は `scriptsaber-frame` が担う。Rust の各層は必要な共有データ契約を `scriptsaber-model` から直接参照する。

```mermaid
flowchart TD
    subgraph Body["ScriptSaber 本体（唯一の公開窓口）"]
        Facade["crates/ffi/ (scriptsaber / cdylib)<br/>唯一の公開窓口（単一 ABI / 契約）<br/>Windows: scriptsaber.dll / Web: scriptsaber.wasm"]
        App["crates/app/ (scriptsaber-app / rlib)<br/>ホスト入出力・宣言 UI・3D シーンの合成"]
        Studio["crates/studio/ (scriptsaber-studio / rlib)<br/>ソース編集・Studio プレビュー・AI コマンド"]
        Views["crates/views/ (scriptsaber-views / rlib)<br/>画面の表示データとペインレイアウト"]
        Preview["crates/preview/ (scriptsaber-preview / rlib)<br/>シーン配置・カメラ・描画データ"]
        Ui["crates/ui/ (scriptsaber-ui / rlib)<br/>2D レイアウト・ヒット判定・メッシュ・SDF・テキスト編集"]
        Authoring["crates/authoring/ (scriptsaber-authoring / rlib)<br/>作品カタログ・調整版・編集と評価のセッション"]
        Lang["crates/lang/ (scriptsaber-lang / rlib)<br/>構文解析・静的評価・フレームプログラムのコンパイル"]
        Analysis["crates/analysis/ (scriptsaber-analysis / rlib)<br/>文書解析・回復・補完"]
        Geometry["crates/geometry/ (scriptsaber-geometry / rlib)<br/>メッシュ・トレイル断面生成"]
        Frame["crates/frame/ (scriptsaber-frame / rlib)<br/>フレーム評価・イベント履歴"]
        Model["crates/model/ (scriptsaber-model / rlib)<br/>共有定義・言語カタログ・フレームデータ"]
        Abi["crates/abi/ (scriptsaber-abi / rlib)<br/>C ABI の型・値・関数シグネチャ"]
        Facade --> App
        Facade --> Preview
        App --> Studio
        Studio --> Views
        Studio --> Preview
        Studio --> Ui
        Studio --> Authoring
        Studio --> Analysis
        Studio --> Lang
        Studio --> Abi
        Studio --> Model
        Studio --> Geometry
        App --> Views
        Views --> Preview
        Views --> Ui
        App --> Preview
        Preview --> Ui
        Preview --> Abi
        Preview --> Authoring
        Preview --> Geometry
        Preview --> Model
        Facade --> Ui
        App --> Ui
        App --> Authoring
        Authoring --> Analysis
        Authoring --> Lang
        Authoring --> Frame
        Authoring --> Geometry
        Authoring --> Model
        Analysis --> Lang
        Analysis --> Model
        Analysis --> Frame
        Facade --> Abi
        App --> Abi
        Ui --> Abi
        Geometry --> Abi
        Model --> Abi
        Authoring --> Abi
        Analysis --> Abi
        Lang --> Abi
        Frame --> Abi
        Lang --> Geometry
        App --> Frame
        Lang --> Frame
        Facade --> Model
        App --> Model
        Lang --> Model
        Geometry --> Model
        Frame --> Model
    end

    Mod["mod/ScriptSaber/ (C#)<br/>Beat Saber ホスト<br/>レーザー入力・UI描画・本物の3Dセイバー適用"]
    Desktop["hosts/desktop/ (ScriptSaber.exe)<br/>デスクトップホスト（GUI ＋ コマンド操作）<br/>ウィンドウ入力/コマンド制御・GPU描画・BSフォルダ＋任意ディレクトリ I/O"]
    Web["hosts/web/ (HTML/JS)<br/>静的サイト<br/>WebGL2 描画・IME/コピペ・D&amp;D/DL のみ"]

    Mod -->|"同一の scriptsaber.dll"| Facade
    Desktop -->|"同一の scriptsaber.dll"| Facade
    Web -->|"同一窓口の scriptsaber.wasm"| Facade
```

| 層 | パス / クレート | 責務と制約 |
| --- | --- | --- |
| ABI 契約 | `crates/abi/` (`scriptsaber-abi`) | C ABI の型・値・関数シグネチャの単一ソース。C・C#・JS の宣言をテストで生成・照合する。依存クレートゼロ。 |
| 共有データ契約 | `crates/model/` (`scriptsaber-model`) | セイバーの定義、上限、言語カタログ、フレームプログラムと入出力。共有するコードと上限を `scriptsaber-abi` から参照する。 |
| 形状生成 | `crates/geometry/` (`scriptsaber-geometry`) | メッシュ生成・変換、断面の押し出し、回転体、トレイル断面と色のサンプリング。共有データ契約と ABI の型・定数を参照する。 |
| フレーム実行 | `crates/frame/` (`scriptsaber-frame`) | `.onFrame` の評価、イベント履歴、コンパイラと共有する演算とバイトコードの検証。共有データ契約と ABI の上限を参照する。 |
| 言語処理 | `crates/lang/` (`scriptsaber-lang`) | 構文解析・静的検証と評価・フレームプログラムのコンパイル。生成したバイトコードの検証にはフレーム実行クレートのデコーダーを使う。 |
| 編集解析 | `crates/analysis/` (`scriptsaber-analysis`) | 文書解析・回復・補完。厳密な検証は `scriptsaber-lang` に委ね、式の評価では `scriptsaber-frame` と演算を共有する。 |
| 2D UI キット | `crates/ui/` (`scriptsaber-ui`) | レイアウト、ヒット判定、スクロール、2D メッシュ、SDF アトラス、テキスト編集部品。ABI の描画型を使い、フォント解析は `ttf-parser` に委ねる。レイアウト・ヒット判定・SDF 生成は GPU なしの `cargo test` で検証する。 |
| 作品制作 | `crates/authoring/` (`scriptsaber-authoring`) | カタログ、調整版、本文と編集履歴、TOML の保存・復元、ステップ・試射・スイング・描画用形状の評価を担当する。`wasm32` 対応。 |
| プレビュー | `crates/preview/` (`scriptsaber-preview`) | Viewer と Studio のシーン配置、カメラ、境界、投影、描画データを共有する。 |
| 画面 | `crates/views/` (`scriptsaber-views`) | 表示データ、ページ・操作の型、ホスト別のペインレイアウトを定義する。 |
| Studio | `crates/studio/` (`scriptsaber-studio`) | ソースの編集・診断・補完、断面・材質・テクスチャ、形状ステップと編集中のプレビュー、AI コマンドを扱う。 |
| アプリ本体 | `crates/app/` (`scriptsaber-app`) | ホストとの入出力、ゲームプレイ、宣言 UI、プレビューの制御と合成を担当する。Studio の意図を受け、カタログ・下書き・画面遷移と入出力を調停する。`wasm32` 対応・OS/Unity 非依存。 |
| 唯一の公開窓口 | `crates/ffi/` (`scriptsaber`) | `cdylib`。`scriptsaber-abi` の型と関数シグネチャに従って、ホストの入力を検証し、アプリの処理を呼び出す。Windows 向け `scriptsaber.dll` と Web 向け `scriptsaber.wasm` を出力する。 |
| VR ホスト | `mod/ScriptSaber/` | `Libs/Native/scriptsaber.dll` をロードし、BSML の `MenuButtons` で左の Mod 一覧に専用画面の入口を、`GameplaySetup` で Solo の Mods 内にタブを登録する。UI は共通の本体から受け取る。レーザー入力転送、`Ui.shader` による 2D UI 描画、本物の 3D セイバー＆トレイル描画のみを行う。 |
| Desktop ホスト | `hosts/desktop/` | `scriptsaber.dll` をロードする Direct3D 11 の exe（`ScriptSaber.exe`）。Beat Saber フォルダの `UserData/ScriptSaber/` だけでなく、ユーザーが指定した任意ディレクトリの `.scriptsaber` も一覧・読み込み・保存できる。GUI 起動に加え、**コマンドで同じ exe を操作するライブ操作モード（名前付きパイプ）とヘッドレスバッチモード（オフスクリーン GPU 描画＋PNG/JSON 出力）**を備える。 |
| Web ホスト | `hosts/web/` | HTML と JavaScript による静的サイト。`scriptsaber.wasm` をロードし、WebGL2 で 2D UI と 3D プレビューを描画する。日本語 IME・クリップボードは隠し `<textarea>` 経由の最小ブリッジで渡し、ファイルは D&D とダウンロードで扱う。 |

## アプリの画面構成

`crates/views/` の表示データ型と画面宣言が、ページ、スロット、操作を定義する。`crates/app/src/ui/` はアプリの状態から表示データを組み立て、ペインごとの描画を調停する。画面はフォルダー型のメインタブ、連結セグメントバー、見出し付きの `group(...)` などの共通部品を組み合わせる。レイアウト時にアプリがスロットと操作の型、操作ごとのポインター状態を `scriptsaber-ui` に渡す。UI キットはスロット矩形、ヒットした操作、描画メッシュを返す。配色・寸法と同梱フォントは `crates/ui/` に置く。

### Desktop と Web のワークスペース

- 左にプレビュー、右に「作品一覧」「調整」「イベント」「ソース」の作業タブを並べる。左上の「ファイル」から Desktop ではフォルダーを開き、Web ではファイルを読み込む。表示言語とリセットもこのメニューから操作する。タブごとに一覧のスクロール位置を保ち、ヘッダーには作品名と状態を表示する。対応する最小ビューポートは 960×600 論理ピクセルで、1280×720 以上を推奨する。
- 作品一覧の先頭に `examples/` の内蔵作例を並べ、読み込み済みの外部作品を続ける。各セルには `meta` のタイトル（未指定時はファイル名）を主行に、作者名やファイル名をサブ行に表示する。収まらない名前は「…」で省略し、マウスやレーザーで指すかセルにフォーカスすると、折り返した全文を表示する。
- **輪郭の平滑化**はホストが担当する。字形には共通の SDF を使う。Windows は UI とプレビューを同じターゲットに描き、カラーと深度の両方が対応する 4、2、1 サンプルの順に選ぶ。Web はキャンバスのアンチエイリアスを要求し、3D は対応するサンプル数で別に描く。ゲーム内ではカメラの設定を変えず、UI の線・矩形・クリップ境界が画素を覆う割合をシェーダーで求める。空間に展示する 3D モデルはゲームの描画設定に従う。
- **プレビュー表示**: 選択した作品を左右 2 本の 3D セイバーで展示する。スイングを再生すると、姿勢・速度・色・トレイルを更新する。VR（Beat Saber のメニュー）では操作性を保つため手元のレーザーは通常どおり維持し、画面前の空間にカスタムセイバーを展示表示する。
- **UI 表示言語**は日本語と英語をその場で切り替えられる。既定は英語。作品名・作者名・コメント等のユーザー入力は、表示言語にかかわらず同じ同梱フォントで表示する。
- **共通調整と `param` 調整**は、太さ・長さ・トレイル長・透明度・色・表示と、作者定義の `param` をソースの `adjust` ブロックとして保存する。調整版を元作品の Content ID で管理して一覧から自動解決し、リセットで作者の原版を適用する。
- **イベントごとの個別 ON/OFF**: イベントタブには選択元プログラムの該当パーツが参照する組み込みイベントを集め、種類ごとに有効／無効化できる。該当する種類がなければ空状態のメッセージを表示する。非表示の種類の設定も保存する。本体は時刻付きのゲーム通知を順に処理し、設定を適用した入力で選択中の各パーツのイベント履歴を更新する。描画時はその履歴を参照する。[パーツ所属イベントとフレームハンドラ](part-events.md)
- **Beat Saber フォルダ連携と任意ディレクトリ対応**:
  - Beat Saber フォルダ内では `Libs/Native/scriptsaber.dll` と `UserData/ScriptSaber/` を Mod とデスクトップ exe で共有する。選択・調整版・イベントの有効設定をホスト間で共有する。
  - デスクトップ exe は既定ディレクトリに加えて、任意の指定ディレクトリのスクリプトも開いて読み書きできる。ゲーム未導入の環境でも exe と `scriptsaber.dll` の組で単体動作する。

### PC Mod のワークスペース

- 専用画面は Beat Saber の `FlowCoordinator` に **Left**（Mod 有効・無効、Reset、一覧の再読み込み、言語）、**Main**（両手の展示とスイング）、**Right**（作品一覧・調整・イベント・ソース）を登録する。3 ペインは 1 つのランタイムを共有し、ソースを開いたときだけ正面に表示切替とステップ操作が加わる。横スティックによる長軸回転は正面を指している間だけ有効となる。
- Solo 選曲中の `VrSolo` は BSML の Mods 内に表示する単一サーフェスで、上部に Mod 有効・無効と Reset、左に両手の展示、右に作品一覧・調整・イベントを置く。
- VR パネルはゲームの曲面に合わせ、横方向の論理位置を円弧の長さとして扱う。Solo のサーフェスは中心を曲面へ写し、その接線に合わせる。レーザーは円筒面との交点を論理位置に戻す。3D 展示は正面または Solo のサーフェスから手前へ離して描画する。[ゲーム内の操作](pc-mod.md#ゲーム内でセイバーを選ぶ)

### ソースタブ

選択中の作品を編集する。別の作品を作る場合は「新規」から始める。[編集と共有の設計](studio-architecture.md)

- `scriptsaber_studio_command_v1` は画面入力と同じソースワークスペースを操作する。本文の読み込み、診断の取得、ステップ移動、表示切替に使える。[C ABI](unified-runtime-abi.md#io-とコマンド操作)
- 本文は補完候補、クリックで移動できる診断、選択、Undo/Redo に対応する。診断と補完が表示範囲を超えると右端のつまみで現在位置と表示割合を示す。「…」が付いた診断を指すかフォーカスすると、折り返した全文を表示する。操作ステップを選び、XY 断面で動かせる数値リテラルをドラッグする。共有画面は、AI への相談文とセッション TOML をコピーし、回答または TOML をクリップボードから取り込む。
- ソースタブのプレビューは選択中のステップから表示モードを決め、枠内の左上に並ぶ「3D 表示」「XY 断面」「テクスチャ」「材質」のうち現在のモードを強調する。[Studio の表示規則](studio-architecture.md#書きかけの解析と停止位置)
- イベントタブの試射はゲーム内イベントの有効設定と独立して作品のプレビューに作用する。試射の時刻はホストから受け取る実時間で進む。スイングの停止中は速度を 0 m/s として評価する。
- 「保存」は成功応答を受けてから保存先の作品を選択する。保存後もソースタブに留まる。最初の保存名は内蔵作品では別名、外部作品では元のファイル名を使う。

## 設定と派生作品の保存

選択・表示言語・イベント・Mod の有効状態・最後に再生したスイングの BPM は、共通の設定 JSON に自動保存する。Desktop と PC Mod は `runtime-state.json`、Web は IndexedDB を使う。Desktop と Web は、読み込んだ Mod の有効状態も保持する。PC Mod で無効にすると、ゲーム標準の両手とトレイルを維持し、曲中イベントの購読を行わない。

調整タブの変更と個別リセットは、`meta.adjustedFrom` と `adjust` を含む 1 本の派生ソースへ自動保存する。PC Mod と Desktop の保存先は作品フォルダーの `adjusted/<親 Content ID>.scriptsaber`、Web の保存先は IndexedDB の同名キー。ホストが派生版を登録すると、一覧で親を選んだときに派生版を自動適用する。[保存と読み込みの ABI](unified-runtime-abi.md#io-とコマンド操作)

## 単一窓口 ABI 契約

Windows の DLL と Web の WASM は、バッファを呼び出し側が所有し、本体がセッションハンドルを管理する契約を共有する。2D UI は論理画素空間の三角形、バッチごとのクリップ矩形、同梱フォントの R8 SDF アトラスとして出力する。48 バイトの `UiVertex` は `UI_PANEL` の角丸・枠線の属性を持ち、シアーによる傾きは頂点位置に反映済みのため、平面と曲面のホストで同じ契約を使える。[統合ランタイム C ABI v1](unified-runtime-abi.md)

## ホストの検証

Rust ワークスペースで言語・編集・ABI を検証する。デスクトップはライブ操作とバッチで同じ DLL の描画を検証し、Web は静的成果物を Chromium で操作する。ゲーム内描画は TestHarness で Beat Saber の FPFC ソロプレイから計測する。[検証コマンド](commands.md) · [Windows](../hosts/desktop/README.md) · [Web](../hosts/web/README.md) · [FPFC](test-harness.md)
