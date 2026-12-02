# Windows DLL と C# の接続

Windows x64 の Rust MSVC ツールチェーン、Visual Studio の C++ ビルドツール、.NET 8 SDK を用意し、リポジトリのルートで実行する。コンソールテストは、生成した DLL と角柱サンプルを実行ディレクトリへコピーして読み込む。

```powershell
cargo build --offline --locked --release --target x86_64-pc-windows-msvc
dotnet run --project mod/InteropSmoke/InteropSmoke.csproj --configuration Release
```

テストは `Open`、`ReadParameters()`、`BuildMeshes()`、`ReadTrails()`、`ReadFrameProgram()` を経由して、52 × 32 × 700 mm の角柱、刃元 Z=0 と刃先 Z=0.7 m、名前とメッシュの並び順、基本材質、表面設定、トレイル定義、速度に応じた色更新、位置付き診断を確認する。ABI を直接呼び、容量不足時の必要サイズ、不完全な定義の拒否、失敗時の出力バッファ保護も確認する。別の場所にビルドした DLL を使う場合は、`-p:ScriptSaberNativeDll=C:\path\to\scriptsaber_core.dll` で指定できる。

## 所有権

`SaberDefinitionBuffer` は解析済み定義を不透明なバイト列として保持し、メッシュやフレームプログラムを取得する際にその有効範囲を渡す。Rust は名前付きメッシュ、メッシュごとの表面設定、トレイル定義、任意のフレームプログラムを含む単一の内部形式（V12）を使う。旧形式の読み込みや移行は行わない。DLL を更新した場合は元のソースから開き直す。失敗した `Open` の後も、直前に開けた定義を使える。

C# が定義・パラメーター情報・診断・メッシュ・フレーム処理の出力バッファを確保する。配列を固定する期間は各 DLL 呼び出し中に限る。Rust は呼び出し内の一時メモリを管理し、渡されたアドレスを呼び出しの終了時に手放す。

C# ラッパーは同じ定義への操作を直列化する。`BuildMeshes()` は呼び出しごとに独立したメッシュの配列を生成する。呼び出し側は `Open` が返るまでソースと上書き値の配列の内容を維持する。フレーム色更新配列を複数の評価で共有する場合は、評価と出力の読み取りを同じ配列のロック内で行う。

## ABI

- `scriptsaber_open_v2` は UTF-8 ソースと省略可能な調整値を受け取り、成功時は定義とパラメーター情報のバッファに書き込む。構文や寸法のエラー時は別の診断バッファに UTF-8 のメッセージを書き込み、メタデータに元ソースの 0 始まりのバイト位置と、1 始まりの行・列を返す。文字列の範囲はバイト数で指定する。
- 容量不足時は `BufferTooSmall` と必要なサイズを返す。出力が複数ある場合も容量をすべて確認してから書き込む。必要サイズの単位は定義・パラメーター情報・診断・メッシュ名・トレイル名・フレームプログラムがバイト数、形状が頂点数とインデックス数、フレーム色更新がレコード数。
- 呼び出し規約は C ABI。長さ・容量・件数はポインター幅の符号なし整数で、ステータスは符号付き 32 ビット整数。長さ・容量がゼロなら対応するポインターに null を渡せる。結果メタデータのポインターは必須。非空の範囲は型に合うアラインメントと有効な領域を持ち、入力・全出力・結果メタデータは互いに重ならない範囲を指す。

| 値 | ステータス | 結果 |
| --- | --- | --- |
| 0 | `Ok` | データを書き込んだ |
| 1 | `BufferTooSmall` | 必要なサイズを結果メタデータに返した |
| 2 | `InvalidSource` | ソースの診断メッセージと位置を返した |
| 3 | `InvalidDefinition` | 定義またはフレームプログラムが不正、あるいはフレームの計算結果を表現できない |
| 4 | `InvalidArgument` | ポインター、範囲、またはフレームの速度が不正 |
| 5 | `InternalError` | Rust コアで内部エラーが発生 |
| 6 | `PartMissing` | 指定されたメッシュ、トレイル、表面設定、またはフレームプログラムが定義にない |

### 数値パラメーター

`scriptsaber_open_v2` の引数順は、ソースのポインターとバイト数、宣言順の上書き値（`float64*`）と件数、定義・パラメーター情報・診断の各ポインターとバイト容量、結果レコードへのポインター。上書き値が省略された位置と NaN には既定値を使う。結果レコードは `definition_bytes`、`parameter_bytes`、`diagnostic_bytes`、`byte_offset`、`line`、`column` の順で、すべてポインター幅の符号なし整数。

パラメーターを宣言していない定義では情報は 0 バイト。宣言がある場合は、リトルエンディアンの `uint32` 件数に続き、宣言順に次元の `uint32`、既定値・下限・上限・刻みの `float64` 4 個、識別子、表示名を格納する。文字列はいずれも先頭に `uint32` の UTF-8 バイト数を持ち、終端 NUL を付けない。次元は 0 が単位なし、1 が m、2 が deg、3 が s、4 が m/s。上書き値も同じ単位で渡す。

### 名前付きメッシュ

`scriptsaber_mesh_info_v1` と `scriptsaber_build_mesh_v1` は、定義のバイト列とその有効バイト数、0 始まりのメッシュインデックス（`uint32`）を先頭の引数に取る。インデックスは `SaberDefinition::meshes()` と同じく、ソースで生成され、削除されずに残ったメッシュの順序を表す。列挙では `scriptsaber_mesh_info_v1` をインデックス 0 から順に呼び、`PartMissing` で終了する。

| 関数 | メッシュインデックス以後の引数 | 結果レコードのフィールド順 |
| --- | --- | --- |
| `scriptsaber_mesh_info_v1` | 名前の出力ポインター（`uint8*`）、バイト容量、結果レコードへのポインター | `name_bytes`（ポインター幅の符号なし整数）、`kind`（`uint32`）、`color_srgb`（`uint32`）、`emission`（`float32`） |
| `scriptsaber_build_mesh_v1` | 頂点の出力ポインター、頂点容量、インデックスの出力ポインター（`uint32*`）、インデックス容量、結果レコードへのポインター | `vertex_count`、`index_count`（ともにポインター幅の符号なし整数） |

結果レコードには C の通常のアラインメントを適用する。Windows x64 では、名前の結果レコードは末尾のパディング 4 バイトを含む 24 バイト、形状の結果レコードは 16 バイト。`kind` は部位を表し、`blade` が 0、`grip` が 1。`color_srgb` は `0x01000000` がその手のプレイヤー色、`0x00RRGGBB` が固定 sRGB 色を表す。`emission` は発光倍率。

頂点は位置 XYZ、法線 XYZ、UV の順に並べた 8 個の `float32`。インデックスは `uint32`。位置はメートル単位で、表面の巻き順は時計回り。

- 名前は終端 NUL を付けずに、`name_bytes` バイトの UTF-8 として書き込む。名前の容量が足りないと `BufferTooSmall` を返し、必要バイト数と部位・材質を結果レコードに書き込む。呼び出し側は名前バッファを確保し、同じ定義とインデックスで再試行する。
- 形状の頂点容量またはインデックス容量が足りないと `BufferTooSmall` を返し、両方の必要件数を結果レコードに書き込む。頂点とインデックスのバッファを十分に確保し、同じ定義とメッシュインデックスで再試行する。
- 名前・頂点・インデックスのデータバッファに書き込むのは `Ok` のときだけ。範囲外のメッシュインデックスには両関数とも `PartMissing` を返す。`Ok` と `BufferTooSmall` 以外では、有効な結果レコードの全フィールドを 0 にする。

C# の `SaberDefinitionBuffer.BuildMeshes()` は 1 回の定義ロック中に列挙し、名前を UTF-8 として復号して、形状・基本材質・同じインデックスの表面設定を各 `NamedMesh` にまとめる。

#### Etched Saber の柄を読み取る例

Etched Saber の全体作例を `scriptsaber_open_v2` で開いた `definition` と、その有効バイト数 `len` を使う。各手順で想定した以外のステータスはエラーとして扱う。 [Etched Saber の全体作例](../examples/etched-saber.scriptsaber)

1. `i = 0` から `scriptsaber_mesh_info_v1(definition, len, i, NULL, 0, &info)` を呼ぶ。`BufferTooSmall` なら `info.name_bytes` バイトのバッファを確保し、そのポインターと容量を渡して再試行する。`Ok` なら先頭 `info.name_bytes` バイトを UTF-8 として復号する。順に `body`、`rib`、`handle`、`collar` を得て、`i = 4` の `PartMissing` で終了する。`handle` は `i = 2`、`kind = 1`、`name_bytes = 6`。
2. `scriptsaber_build_mesh_v1(definition, len, 2, NULL, 0, NULL, 0, &counts)` は `BufferTooSmall` と、頂点数 132、インデックス数 384 を返す。各件数分の配列を確保し、ポインターと件数で再試行して `Ok` を確認する。
3. `scriptsaber_mesh_surface_v1(definition, len, 2, &surface)` を同じインデックスで呼ぶ。`Ok` なら `flags = 1` の UV 縞で、`stripe_axis = 1`（V）、`stripe_repeat = 12`、色は `0x00FFFFFF` と `0x00808080`。

### 表面設定

`scriptsaber_mesh_surface_v1` は定義のバイト列とその長さ、`SaberDefinition::meshes()` と同じ順序の 0 始まりメッシュインデックス（`uint32`）、結果レコードへのポインターを受け取る。メッシュが存在し、表面効果が 1 つ以上あれば `Ok` を返し、Rust の `MeshDefinition::surface()` と同じ設定値を下の形式で書き込む。メッシュが存在しない場合や、表面効果のないメッシュでは `PartMissing` を返す。結果ポインターが有効な場合、失敗時はレコードの全フィールドを 0 にする。C# の `BuildMeshes()` は各 `NamedMesh.Surface` にこの設定を保持し、表面効果がなければ `null` になる。

結果は 104 バイトで、下の各行のフィールドを記載順に並べる。色は固定 sRGB の `0x00RRGGBB`。`flags` の 1 は UV 縞、2 は色ノイズ、4 は法線ノイズ、8 は MatCap。UV 縞と色ノイズは同時には設定されない。縞の軸は U が 0、V が 1。ノイズはセイバーのローカル座標で評価し、格子間隔と法線ノイズの高さはメートル単位。MatCap の灯は記述順で、方向は +X が画面右、+Y が画面上、+Z がカメラ方向の単位ベクトル。使われないフィールドと灯の枠は 0 にする。

| 型 | フィールド順 |
| --- | --- |
| `uint32` × 9 | `flags`、縞の軸、繰り返し数、縞の色 A、縞の色 B、色ノイズのシード、法線ノイズのシード、MatCap のベース色、灯の数（0〜2） |
| `float32` × 5 | 色ノイズの格子間隔、色倍率の下限、色倍率の上限、法線ノイズの格子間隔、法線ノイズの高さ |
| 24 バイト × 2 | 灯のレコード。方向 XYZ、角度幅の余弦、強度の順で `float32` を 5 個、最後に灯の色を `uint32` で格納する。 |

### トレイル定義

`scriptsaber_trail_info_v1` は定義のバイト列とその有効バイト数、0 始まりのトレイルインデックス（`uint32`）、名前の出力ポインター（`uint8*`）、バイト容量、結果レコードへのポインターを受け取る。インデックスは `SaberDefinition::trails()` と同じく、ソースで束縛され、削除されずに残ったトレイルの順序を表す。列挙では 0 から順に呼び、`PartMissing` で終了する。

| フィールド順 | 型 |
| --- | --- |
| `name_bytes` | ポインター幅の符号なし整数 |
| `kind` | `uint32`。`stock` が 0、`plane` が 1、`line` が 2 |
| `color_srgb` | `uint32`。`0x01000000` がプレイヤー色、`0x00RRGGBB` が固定 sRGB |
| `emission`、`duration`、`opacity`、`bottom`、`top`、`z`、`width` | `float32` |
| `blend` | `uint32`。`additive` が 0、`alpha` が 1 |

結果レコードは Windows x64 で 48 バイト。`bottom`・`top` は `plane` の刃元からの Z、`z`・`width` は `line` の追跡点と太さ、`duration` は履歴時間（秒）。使わない値は 0、既定値は `duration = 0.15`、`opacity = 1`、`color = 0x01000000`、`emission = 1`、`blend = 0`。`stock` の `blend` は 0 だけを許す。名前は終端 NUL を付けずに `name_bytes` バイトの UTF-8 として書き込み、容量不足時は `BufferTooSmall` と必要バイト数を返す。範囲外のインデックスには `PartMissing` を返し、データバッファへ書き込むのは `Ok` のときだけ。`Ok` と `BufferTooSmall` 以外では、有効な結果レコードの全フィールドを 0 にする。

C# の `SaberDefinitionBuffer.ReadTrails()` は定義ロック中に列挙し、名前・種類・パラメーター・色・発光・ブレンドを `TrailDefinition` にまとめる。静的グラデーションのトレイルでは `scriptsaber_trail_gradient_v1` を呼び、2〜4 個の `{ position: float32, color_srgb: uint32 }` を受け取る。solid のトレイルには `PartMissing` を返す。色は `0x01000000` がプレイヤー色、`0x00RRGGBB` が固定 sRGB である。

`scriptsaber_trail_colors_v1` は、静的な停止色と年齢の配列から、サンプルごとの sRGB 色と Bloom アルファを返す。PC は 1 トレイル 1 フレーム分をこの API でまとめてサンプリングし、Studio Engine と同じ Rust の補間を使う。停止色の位置は 0〜1 の非減少で、等しい位置は後ろの色を優先する。

### フレームプログラム

- `scriptsaber_frame_program_v3` は定義のバイト列とその長さ、出力用のバイトバッファとその容量、結果レコードへのポインターを受け取る。結果レコードはプログラムのバイト数と、評価に必要な色更新レコード数の順で、どちらもポインター幅の符号なし整数。成功時にプログラムをコピーし、容量不足時は `BufferTooSmall` と 2 つの必要量を返す。定義に色更新がなければ、空の `on frame` も含めて `PartMissing` を返し、結果レコードの両値を 0 にする。プログラムは `SSF\x03` 形式で、メッシュ数とトレイル数をヘッダーに持つ。v2 以前のプログラムは読まない。プログラムは DLL 更新時に元ソースから開き直した定義から取り直す。
- `scriptsaber_evaluate_frame_v3` は取得したプログラムのバイト列とその長さ、片手の速度、色更新バッファとそのレコード容量、更新件数へのポインターを受け取る。速度は m/s 単位の有限かつ非負の `float32`。左右の手はそれぞれの速度で個別に評価する。1 レコードは 48 バイトで、`target_kind`（0 がメッシュ、1 がトレイル）、`target_index`、`color_kind`（0 が単色、1 がグラデーション）、`stop_count`、固定 4 枠の色 `uint32`、固定 4 枠の位置 `float32` を持つ。単色は `stop_count = 1`、グラデーションは 2〜4。色は `0x01000000` がプレイヤー色、`0x00RRGGBB` が固定 sRGB。更新はソースの記述順で、同じターゲットへの複数の更新もその順に返る。
- 更新グラデーションの位置に動的な値を使った場合、評価時に各位置を 0〜1 に収め、前の位置より小さければ前の位置にそろえる。停止色数は構文で決まるため、読み込み時に 2〜4 を検証する。
- プログラム取得・評価とも、成功時にだけデータバッファへ書き込む。評価の計算が正常に完了し、出力容量が不足する場合は `BufferTooSmall` を返す。`Ok` または `BufferTooSmall` のときに更新件数を返し、それ以外では有効な件数ポインターに 0 を書く。速度が負、NaN、無限大の場合は `InvalidArgument`。プログラムの形式が不正な場合や、算術演算の桁あふれ、非ゼロ値がゼロになるアンダーフローが発生した場合は `InvalidDefinition`。
- C# ラッパーは `ReadFrameProgram()` でプログラムを取得し、`CreateUpdateBuffer()` で色更新に必要な配列を事前に確保する。`Evaluate()` に渡した色更新配列の長さが足りない場合は、DLL を呼ぶ前に `ArgumentException` になる。
