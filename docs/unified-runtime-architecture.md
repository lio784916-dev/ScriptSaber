# 単一本体・単一窓口アーキテクチャ設計

ScriptSaber は、**ビューワー（メイン画面）と Studio（子画面）を 1 つの Rust 製本体に統合し、Beat Saber Mod（VR）・Windows デスクトップアプリ・Web アプリの 3 ホストすべてが同一の本体・同一の単一窓口だけを呼ぶ**アーキテクチャを採用する。

この設計の目的は次の 3 点である。

1. **UI の確認にゲームを不要にする。** ゲーム内 UI を生成する本体をゲームから独立させ、デスクトップの画面とバッチ操作で同じ描画データと ABI を検証する。
2. **ゲームへの依存を最小化する。** Beat Saber 側はレーザー入力・UI メッシュ描画・ゲーム内の 3D セイバー適用を担当する。
3. **窓口と製品を一本化する。** Mod・デスクトップ・Web の 3 ホストが同じ本体と契約を通ることで、解析、編集、UI 状態とセイバー評価の実装を共有する。

## 設計の制約

- **単一本体・単一窓口。** すべてのホストは、単一の公開窓口クレート `scriptsaber`（`cdylib`）だけを呼び出す。`cdylib` やホストが内部の `scriptsaber-core` を直接呼ぶバイパス経路は作らない。
- **Windows は物理的に同一の DLL。** Beat Saber PC Mod と Windows デスクトップアプリ（`ScriptSaber.exe`）は、物理的に同一の `scriptsaber.dll` をロードし、同一の C ABI を通す。デスクトップアプリでの動作確認（GUI・コマンド操作）が、そのまま Mod が使う DLL と C ABI の検証になる。
- **Web は同一本体の WASM ビルド。** ブラウザー仕様上 `.dll` は直接読めないため、まったく同じ `scriptsaber` クレート・同一の単一窓口を `wasm32-unknown-unknown` でビルドした `scriptsaber.wasm` を極薄の HTML/JS から呼ぶ。
- **VR 向けベクター描画＋同梱日本語フォント SDF（Noto Sans Mono CJK）。** UI は固定解像度のビットマップではなく、2D 三角形メッシュと動的 SDF フォントアトラスで出力する。同梱フォントは **Noto Sans Mono CJK（JP 単体 OTF、SIL OFL 1.1）** を採用し、VR で顔を近づけても文字や輪郭が劣化しないようにする。
- **デスクトップでの自動操作。** `ScriptSaber.exe` が、起動中の画面へのライブ操作と、同じ GPU 描画経路を使う非表示バッチでの PNG・JSON 出力を提供する。
- **OS・ゲーム I/O の分離。** `scriptsaber` 本体自身はディスクや OS ダイアログを直接触らない。ファイル読み書き、ディレクトリ一覧、設定保存、クリップボードはホスト側が担い、本体とデータ・要求キューでやり取りする。

## モジュール・クレート構成

依存は常に一直線（`3 ホスト → scriptsaber → scriptsaber-app → scriptsaber-core`）とし、横抜け経路を禁止する。

```mermaid
flowchart TD
    subgraph Body["ScriptSaber 本体（唯一の公開窓口）"]
        Facade["ffi/ (scriptsaber / cdylib)<br/>唯一の公開窓口（単一 ABI / 契約）<br/>Windows: scriptsaber.dll / Web: scriptsaber.wasm"]
        App["app/ (scriptsaber-app / rlib)<br/>ビューワー ＋ Studio 子画面 ＋ セイバー実行統合<br/>UI状態・レイアウト・2Dメッシュ・Noto Sans Mono CJK SDF・3Dシーン"]
        Core["src/ (scriptsaber-core / rlib)<br/>純粋な言語処理系（外部依存ゼロ・内部専用）"]
        Facade --> App
        App --> Core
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
| 言語処理系 | `src/` (`scriptsaber-core`) | 構文解析・回復・補完・静的検証・メッシュ/材質/トレイル/フレーム評価。外部クレート依存ゼロ・`rlib` 専用を維持する。 |
| アプリ本体 | `app/` (`scriptsaber-app`) | ビューワー、Studio 子画面、セイバー実行（キメラ合成・イベント個別 ON/OFF・フレーム評価・トレイル断面生成）を担当する。Studio の編集状態と評価は `app/src/authoring/` に置く。2D ベクター UI と同梱 Noto Sans Mono CJK からの動的 SDF アトラス生成を持つ。`wasm32` 対応・OS/Unity 非依存。細かいレイアウト・ヒットテスト・SDF 生成は GPU なしの `cargo test` で単体検証する。 |
| 唯一の公開窓口 | `ffi/` (`scriptsaber`) | `cdylib`。`scriptsaber-app` のみに依存し、Windows 向け `scriptsaber.dll` と Web 向け `scriptsaber.wasm` を出力する。 |
| VR ホスト | `mod/ScriptSaber/` | `Libs/Native/scriptsaber.dll` をロードし、BSML の `MenuButtons` で左の Mod 一覧に専用画面の入口を、`GameplaySetup` で Solo の Mods 内にタブを登録する。Viewer と Studio はどちらも共通 UI を使う。レーザー入力転送、`Ui.shader` による 2D UI 描画、本物の 3D セイバー＆トレイル描画のみを行う。 |
| Desktop ホスト | `hosts/desktop/` | `scriptsaber.dll` をロードする Direct3D 11 の exe（`ScriptSaber.exe`）。Beat Saber フォルダの `UserData/ScriptSaber/` だけでなく、ユーザーが指定した任意ディレクトリの `.scriptsaber` も一覧・読み込み・保存できる。GUI 起動に加え、**コマンドで同じ exe を操作するライブ操作モード（名前付きパイプ）とヘッドレスバッチモード（オフスクリーン GPU 描画＋PNG/JSON 出力）**を備える。 |
| Web ホスト | `hosts/web/` | HTML と JavaScript による静的サイト。`scriptsaber.wasm` をロードし、WebGL2 で 2D UI と 3D プレビューを描画する。日本語 IME・クリップボードは隠し `<textarea>` 経由の最小ブリッジで渡し、ファイルは D&D とダウンロードで扱う。 |

## アプリの画面構成

### 1. ビューワー（メイン画面）

すべての環境（VR・Desktop・Web）で最初に表示する主画面。

- 左ペインの作品一覧、調整、イベントをタブで切り替える。右ペインには 3D プレビュー、ラベル欄、Studio・Reset・Save を置く。幅が高さより小さいときはプレビューを上に置く。タブごとにスクロール位置を保ち、保存の結果はヘッダーに表示する。
- **作品一覧とプリインストール**: `examples/` の公式作例をベースに 4〜5 本（`compact-prism-core`・`blade-and-grip`・`etched-blade`・`etched-saber`・`cone-and-rotate` 等）を本体に内蔵し、読み込み済み `.scriptsaber` と合わせて一覧表示する。各セルには `meta` のタイトル（未指定時はファイル名）を主行に、作者名やファイル名をサブ行に表示する。収まらない名前は「…」で省略し、マウスやレーザーで指すかセルにフォーカスすると、折り返した全文を表示する。
- **ゲーム内の曲面表示**: 専用画面とソロ選曲タブは HMUI のキャンバス半径に合わせ、横方向の論理位置を円弧の長さとして扱う。選曲タブの中心はルートキャンバス上の横位置から曲面へ写し、接線に向きを合わせる。レーザーは同じ円筒面との交点を論理位置に戻す。プレビューの中心もこの面を基準にする。Windows と Web は平面のまま描く。
- **輪郭の平滑化**はホストが担当する。字形には共通の SDF を使う。Windows は UI とプレビューを同じターゲットに描き、カラーと深度の両方が対応する 4、2、1 サンプルの順に選ぶ。Web はキャンバスのアンチエイリアスを要求し、3D は対応するサンプル数で別に描く。ゲーム内ではカメラの設定を変えず、UI の線・矩形・クリップ境界が画素を覆う割合をシェーダーで求める。空間に展示する 3D モデルはゲームの描画設定に従う。
- **プレビュー表示**: Desktop と Web では 3D プレビューを表示する。ビューワーは調整済みの選択を 1 本展示し、再生すると Studio と共通の軌道を使って姿勢・速度・色・トレイルを更新する。VR（Beat Saber のメニュー）では操作性を保つため手元のレーザーは通常どおり維持し、画面前の空間にカスタムセイバーを展示表示する。
- **UI 表示言語**: 日本語・英語の切替に対応する（既定は英語、UI 上で日本語へ即切替可）。作品名・作者名・コメント等のユーザー入力は言語設定にかかわらず同梱 Noto Sans Mono CJK で表示する。
- **キメラ選択**: `blade`・`grip`・`trail` の 3 単位を別セイバーから組み合わせられる（ゲーム標準セイバーは本体一体＋任意トレイル）。新規 `.scriptsaber` は保存せず、組み合わせと調整値を設定ファイルへ永続化する。
- **共通調整と `param` 調整**: 太さ・長さ・トレイル長・透明度・色・表示と、作者定義の `param` をスライダー・トグル・カラーピッカーで調整する。
- **イベントごとの個別 ON/OFF**: 固定イベント（成功カット・方向違い・手違い・ボム切断・フルコンボ成立）を種類ごとに有効／無効化できる。本体は時刻付きのゲーム通知を順に処理し、設定を適用した入力で選択中の各パーツのイベント履歴を更新する。描画時はその履歴を参照する。[パーツ所属イベントとフレームハンドラ](part-events.md)
- **Beat Saber フォルダ連携と任意ディレクトリ対応**:
  - Beat Saber フォルダ内では `Libs/Native/scriptsaber.dll` と `UserData/ScriptSaber/` を Mod とデスクトップ exe で共有する。ゲーム外で選んだセイバー・キメラ・調整値・イベント ON/OFF がそのままゲームへ反映される。
  - デスクトップ exe は既定ディレクトリに加えて、任意の指定ディレクトリのスクリプトも開いて読み書きできる。ゲーム未導入の環境でも exe と `scriptsaber.dll` の組で単体動作する。

### 2. Studio（ビューワーから呼ぶ子画面）

ビューワーで選択した作品を Studio で編集する。[編集と共有の設計](studio-architecture.md)

- VR 内でもビューワーから Studio 子画面を開ける（VR 操作主体はビューワーとし、Studio 子画面はキーボード・マウス環境で快適に編集できる構成とする）。
- Desktop CLI はファイルから本文を読み、`scriptsaber_studio_command_v1` で Studio を開いて診断の取得や表示の切替を行う。GUI と同じ Studio セッションを操作し、共通の描画を `capture` で取得する。[C ABI](unified-runtime-abi.md#io-とコマンド操作)
- 本文は補完候補、クリックで移動できる診断、選択、Undo/Redo に対応する。診断と補完が表示範囲を超えると右端のつまみで現在位置と表示割合を示す。「…」が付いた診断を指すかフォーカスすると、折り返した全文を表示する。操作ステップを選び、XY 断面で動かせる数値リテラルをドラッグする。共有画面は、AI への相談文とセッション TOML をコピーし、回答または TOML をクリップボードから取り込む。
- プレビューの「表示」では「3D 表示」「XY 断面」「テクスチャ」「材質」を選べる。ステップ操作では対象に応じて表示を切り替え、手動で選んだ表示は次のステップ操作まで保つ。[Studio の表示規則](studio-architecture.md#書きかけの解析と停止位置)
- Studio の試射時計はホストから受け取る実時間で進み、イベントボタンの押下をその時刻の 1 件として記録する。スイングは独立した位相で再生し、停止中は速度を 0 m/s として評価する。イベント履歴とコンボは試射時計の入力列に基づいて評価する。
- 「適用」はそのセッションに作品を反映し、「保存して適用」は保存の成功応答後に作品を選んだ状態でビューワーへ戻る。初期状態では内蔵作品の保存先に別名を使い、外部作品は元の名前で開く。

## 単一窓口 ABI 契約

Windows の DLL と Web の WASM は、バッファを呼び出し側が所有し、本体がセッションハンドルを管理する契約を共有する。2D UI は仮想ピクセル空間の三角形、バッチごとのクリップ矩形、同梱 Noto Sans Mono CJK JP Regular から生成した R8 SDF アトラスとして出力する。この構成により、同じ UI を平面ウィンドウと VR パネルで描画できる。関数、構造体、呼び出し順序、字形のサンプリング規約は ABI 文書に記載する。[統合ランタイム C ABI v1](unified-runtime-abi.md)

## ホストの検証

Rust ワークスペースで言語・編集・ABI を検証する。デスクトップはライブ操作とバッチで同じ DLL の描画を検証し、Web は静的成果物を Chromium で操作する。ゲーム内描画は TestHarness で Beat Saber の FPFC ソロプレイから計測する。[検証コマンド](commands.md) · [Windows](../hosts/desktop/README.md) · [Web](../hosts/web/README.md) · [FPFC](test-harness.md)
