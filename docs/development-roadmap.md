# 開発ロードマップとコア設計方針

## 開発の優先順位

「セイバーを作ってゲーム内で遊ぶ」体験を成立させるため、PC 版 Beat Saber Mod と公式の ScriptSaber Studio を実用水準に仕上げる。現在は Studio の実用化を最優先に進める。[ScriptSaber Studio の完成像](studio-vision.md)

Studio の完成条件に、書きかけでも補完・診断・プレビューを使い続けられることを含める。CLI では書きかけの式から後続の宣言へ解析を続け、評価できた形を出力できる。旧版のプレビューを読み取り専用で保持し、別のセッションへ共有できる。[Studio の編集・解析設計](studio-architecture.md)

両製品に必要な `scriptsaber-core` の機能と接続は、製品の開発に合わせて整える。第三者向けの API の整備は、両製品の仕様が定まってから進める。

開発の完了時や途中で開発を終了・凍結する場合に備え、第三者が GitHub に残る仕様・実装・ビルド手順を使って開発を引き継げるようにする。共通の言語処理系 `scriptsaber-core` は、第三者が将来組み込める構造を保つ。

当面の対象外は第三者向けの汎用 WASM パッケージ、独立した外部 Web ビューアー、WebGPU（WGSL）描画、外部エディター向けの拡張機能や LSP サーバー、Meta Quest を含む他プラットフォームの Mod、汎用 CLI ツール群、第三者のセイバー作品を配布するプラットフォームとする。公式 Studio の `wasm32` ビルドと WebGL2（GLSL）描画は開発対象に含める。別の環境へ持ち出すためのアダプターは、必要になった段階で載せられる構造を保つ。

## 公式 Studio の配布と実装順序

公式 Studio は共通の Web UI を二つの形態で配布する。

- **Web 版。** GitHub Pages のリンクから導入作業なしで起動し、ブラウザー内で `studio-engine` の WASM ビルドを使う。ローカルファイルの受け渡しはドラッグ＆ドロップでの読み込みとブラウザー経由のダウンロードに統一し、File System Access API などのローカルファイルシステム API は使用しない。アプリ内で複数の公式作例を開き、そのまま編集して `.scriptsaber` をダウンロードできる。
- **Windows ローカル版。** 同じ Web UI を専用ウィンドウに組み込んで単体 exe として配布し、ローカルの `.scriptsaber` を直接読み込み、上書き保存できる。UI はネイティブの `studio-engine` とインプロセス IPC でつなぐ。ローカル HTTP / WebSocket サーバーとブラウザータブは使用しない。Codex などのローカル CLI エージェントは標準入出力や名前付きパイプなどで開いているセッションをライブ操作でき、結果が専用ウィンドウに反映される。従来の単体 CLI の `open` や `restore` も利用できる。

両版に、復元用セッション TOML と本文・診断・カーソル・停止位置・表示設定をまとめた AI 相談用テキストを、ボタン一つでコピーまたはダウンロードする機能を載せる。AI が返した論理コマンド列と Markdown コードブロック付きの `.scriptsaber` 全文を貼り付けて適用できるようにし、貼り付けによる本文編集は通常の履歴に積んで一回の Undo で戻せるようにする。

OS とファイルシステムに依存しない `studio-engine` を分離し、`wasm32-unknown-unknown` でのビルドを確認した。CLI では、カメラ、左右の姿勢、外部入力と `on frame`、内蔵作例、AI 相談と貼り付け、描画シーン、設定を含む TOML 共有まで、Engine の共通コマンドを使える。ファイルパスと CLI 固有の処理は CLI アダプターが担う。同じ Engine に接続する Web UI、GitHub Pages での公開、Windows 専用ウィンドウとライブ接続の実装は次の節目とする。[Studio CLI](studio-cli.md)

両レンダラーは Engine が返す構造化されたシーンを使う。Web UI の WebGL2 は PC Mod の `Surface.shader` に準拠した表面を描く。CLI の CPU 描画はカメラ、左右のメッシュと姿勢、`on frame` 適用後を含む基本色を使い、形状・構図・色変化を PNG で検証できる範囲に絞る。[描画と実行の構成](studio-architecture.md#描画シーンとレンダラー)

## 現在の実装と残っている整理

- **PC Mod と Studio。** PC Mod は外部クレート依存のない Rust コアを Windows DLL として呼び、C# がゲームとの接続と Unity への反映を担う。Etched Saber の全体作例は、先細りの刃、名前付き部品、速度に応じた色の更新、標準のトレイル、UV 縞、3D ノイズと二灯 MatCap を組み合わせている。Studio の CLI は同じコアで停止位置をたどり、左右の部品を任意の構図・速度で PNG にできる。範囲置換、制御点の編集、AI 回答の貼り付けは同じ Undo・Redo 履歴を使う。`dump` / `restore` で保存済み・編集中・表示中の本文、停止状態とカメラ・左右姿勢・速度・フレーム設定を共有する。 [PC Mod](pc-mod.md) · [Etched Saber の作例](../examples/design/etched-saber.scriptsaber) · [Studio CLI](studio-cli.md)
- **構文。** Etched Saber では `let`、`blade` / `grip`、`on frame` と `saber.speed` を使い、冒頭の暫定宣言 `saber 0.0` は省略できる。箱だけを指定する簡易な `blade` 記法では暫定宣言が必要で、簡易記法の柄には `handle` を使える。初期構想にある必須の `saber 1.0` や `context.swingSpeed` は当時の仮文法で、正式文法は今後確定する。旧 C# PoC の `src/Geometry/` と `src/Language/` は現行 Mod のビルド対象から外れている。 [現行パーサー](../src/syntax.rs) · [PC Mod のプロジェクト](../src/BeatSaberMod/ScriptSaber.csproj) · [初期構想](concept.md)
- **公開インターフェース。** Rust の公開 API からは `open()`、メッシュ生成、基本材質と表面設定の取得、フレーム評価を利用できる。`MeshDefinition::surface()` で部品ごとの UV 縞、3D ノイズの色と法線への適用設定、MatCap と各灯の評価済み設定を読み取れる。`SaberDefinition::frame_program()` で色更新を持つプログラムを取得し、片手の速度からメッシュごとの色更新を記述順に求める。Windows の接続文書には名前付きメッシュ、表面設定、フレーム処理の契約を記載している。 [Rust API](../src/lib.rs) · [メッシュ ABI](../src/native.rs) · [Windows DLL と C# の接続](windows-interop.md#名前付きメッシュ)
- **解析と診断。** Mod の読み込みと Studio の `check` は `open()` で UTF-8 ソース全体を検証し、失敗時は最初の診断を返す。Studio の `diagnostics` と `complete` は `analysis::analyze` を使い、複数診断、型・次元、宣言と参照範囲、位置に応じた補完や引数ヒントを返す。`evaluate_geometry` は評価済みの操作と停止理由を返し、`steps`、`step`、`render` はその結果を表示する。 [共通コアの解析](../src/analysis.rs) · [形状の部分評価](../src/syntax/geometry_scene.rs)
- **描画規則。** UV 縞の積分、3D 格子ノイズのハッシュと補間、法線摂動、二灯 MatCap の角度減衰の計算は Unity シェーダーにある。発光の色空間変換と、固定色では 0 を渡す Bloom 用アルファの決定は C# の描画側にある。 [表面シェーダー](../src/Shaders/Surface.shader) · [SaberVisual.cs](../src/BeatSaberMod/SaberVisual.cs)

## 開発中に守る設計方針

- **単一の言語処理系を使う。** Mod と Studio の構文解釈、診断、静的解析を `scriptsaber-core` に集約する。表面設定、フレーム評価、メタデータ、パラメータ定義、診断は、Mod や Studio が必要とする範囲でコアから使えるようにする。コアは OS、Unity、Beat Saber 固有の API から独立させ、外部クレート依存ゼロを維持する。公式 Studio のために `wasm32` でビルドできるようにし、将来、第三者が Android arm64 などに持ち出せる余地を残す。
- **C ABI の所有権を維持する。** 入出力と呼び出しをまたぐ状態は呼び出し側が所有する。DLL が一時領域と受け取ったアドレスを利用するのは呼び出し中に限り、容量が足りなければ `BufferTooSmall` と必要量を返す。呼び出し側は不足分を確保して再試行する。`SSB` ヘッダーを持つ不透明な定義は実行時の受け渡し専用とし、永続化には元の `.scriptsaber` を使う。DLL の更新後はソースから開き直す。ABI の追加・変更に合わせて Mod の接続文書を更新する。第三者向けの C ヘッダーは両製品の仕様が定まってから整える。 [Windows DLL と C# の接続](windows-interop.md) · [不透明な定義の実装](../src/native/definition.rs)
- **解析と実行時評価の境界を設ける。** 宣言、メタデータ、診断、スコープ、静的に推論した型と物理単位の次元は共通コアの解析で扱う。ソース範囲は本文の版と対にした UTF-8 の 0 始まり半開バイト範囲とし、エディターの位置へ変換できるようにする。書きかけの回復は解析で扱い、評価は最初の失敗までに得られた形状とソース上の由来を返す。具象構文木（CST）を含む具体的な解析の構成は、その必要性に応じて決める。
- **再現に必要な描画・形状の規則を文書化する。** 表面と発光の仕様が安定したら、座標系、色空間、縞の積分、ノイズハッシュと補間、法線摂動、MatCap の計算、Bloom アルファを、別のレンダラーで再現できる粒度で記録する。三次ベジェの分割数や各面の UV 展開規則など、見た目に直結する形状生成の既定値も仕様に反映する。 [PC Mod の作例と描画](pc-mod.md)

## 公開製品と開発・検証用コードの境界

モノレポを維持し、GitHub でのソース公開、公式配布、互換性保証の範囲を次のように定める。

| 区分 | 主な対象 | 公開・配布方針 |
| --- | --- | --- |
| 公開製品・公式部品 | `scriptsaber-core`、PC 版 Mod、公式 Studio（`tools/Studio/`）、公開仕様・文書、公式サンプル | ソースを公開する。製品を公式配布し、明示した公開インターフェースを互換性保証の対象とする。 |
| 開発・検証・ビルド補助 | TestHarness、InteropSmoke、Rust テスト、シェーダービルド用ツール | 第三者がビルドや実機検証を再現できるようソースを公開する。配布、公開 API、互換性保証の対象外とする。 |
| ローカル作業・旧 PoC | `.local-notes/`、`.design-work/`、未使用の旧 C# PoC、不要になった旧文書・サンプル | 公開・配布の対象外とする。 |

公開製品・公式部品と開発・検証・ビルド補助の間では、開発用コードから製品コードへの依存だけを認める。新たな一時検証スクリプト、ログ、ビルド済みバイナリは製品のソースディレクトリと Git の追跡対象の外に置く。

公開・リリースの節目で、旧 C# PoC（`src/Geometry/`、`src/Language/`）、`.design-work/` の旧 DLL や一時調査スクリプト、不要になった旧 PoC 文書・サンプルを削除するか Git の追跡対象から外す。README に公開製品・再利用部品と開発・検証用ツールを区別する構成表を載せる。Studio の移設は実装が落ち着いた時点で必要性とコストを見て判断する。`tools/Studio/` を使い続ける場合は、README とビルド手順で公式製品として案内する。

## 開発の節目で確認すること

Mod の実用化、Studio の完成、開発終了やアーカイブの前に、該当する項目を実装と照合する。

- [ ] README と `docs/` から正式構文、ビルド手順、全体構成を確認できる。文法が固まったら初期構想の参照関係を整理する。
- [ ] `scriptsaber-core` を Unity、Beat Saber、OS 固有 API に依存せず、単体でビルド・テストできる。
- [ ] Mod と Studio が共通の `scriptsaber-core` を言語処理に使う。
- [x] `studio-engine` が `wasm32-unknown-unknown` で警告とエラーなしにビルドでき、共通の論理コマンドを CLI から使える。
- [ ] Web 版と Windows ローカル版の画面から同じ論理コマンドを使える。
- [ ] Web 版を GitHub Pages から開き、作例を編集してダウンロードできる。Windows ローカル版で直接保存とローカル CLI からのライブ操作ができる。両版で AI 相談用の出力と貼り付けを使える。
- [ ] Etched Saber を編集中に、`section.` と `.material(` でその場所に合う補完が出る。書きかけの式は連鎖診断を抑え、コメント中の記述を除き、同じスコープだと判断できる次の宣言から解析を続ける。評価の停止位置とプレビューの表示内容を確認でき、修正した完成ソースの評価結果が PC 版 Mod と一致する。[Etched Saber で確認する制作の流れ](studio-vision.md#etched-saber-で確認する制作の流れ)
- [ ] Mod が使う C ABI の接続文書がその時点の実装と一致する。
- [ ] 両製品の仕様が定まった後、第三者向けの公開 Rust API、C ABI の文書、C ヘッダーを実装と照合する。
- [ ] 描画契約に、別のレンダラーが形状・表面・色・発光を再現するための規則と既定値が揃っている。
