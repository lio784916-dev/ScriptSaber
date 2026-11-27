# Windows DLL と C# の接続

Windows x64 の Rust MSVC ツールチェーン、Visual Studio の C++ ビルドツール、.NET 8 SDK を用意し、リポジトリのルートで実行する。コンソールテストは、生成した DLL と角柱サンプルを実行ディレクトリへコピーして読み込む。

```powershell
cargo build --offline --locked --release --target x86_64-pc-windows-msvc
dotnet run --project tests/InteropSmoke/InteropSmoke.csproj --configuration Release
```

テストは `Open` と `Build` を経由し、52 × 32 × 700 mm の角柱、刃元 Z=0 と刃先 Z=0.7 m、位置付き診断、容量不足時の再呼び出し、C# のバッファ再利用を確認する。材質については固定色と発光倍率、旧定義の既定値、不正な値の拒否、並行呼び出しで同じ定義のメッシュと材質を得られることも確認する。別の場所にビルドした DLL を使う場合は、`-p:ScriptSaberNativeDll=C:\path\to\scriptsaber_core.dll` で指定できる。

## 所有権

`SaberDefinitionBuffer` は解析済み定義を不透明なバイト列として保持し、その有効範囲を `Build` に渡す。形式の解釈と検証は Rust が行う。DLL を更新した場合は元のソースから開き直す。失敗した `Open` の後も、直前に開けた定義を使える。

C# が定義・診断・メッシュの出力バッファを確保する。配列を固定する期間は各 DLL 呼び出し中に限る。Rust は呼び出し内の一時メモリを管理し、渡されたアドレスを呼び出しの終了時に手放す。

C# ラッパーは同じ定義や出力バッファへの操作を直列化する。呼び出し側は `Open` が返るまでソース配列の内容を維持する。メッシュを参照する間は、呼び出し側で同じ出力先への `Build` とメッシュの利用を直列化する。次の `Build` 以降も以前の結果が必要な場合は配列を複製する。

## ABI v1

- `scriptsaber_open_v1` は UTF-8 ソースを受け取り、成功時は定義バッファに書き込む。構文や寸法のエラー時は別の診断バッファに UTF-8 のメッセージを書き込み、メタデータに元ソースの 0 始まりのバイト位置と、1 始まりの行・列を返す。文字列の範囲はバイト数で指定する。
- `scriptsaber_build_v1` は定義の有効範囲を受け取る。頂点は位置 XYZ、法線 XYZ、UV の順に並べた 8 個の `float32`。インデックスは `uint32`。位置はメートル単位で、表面の巻き順は時計回り。
- `scriptsaber_material_v1` は同じ定義から材質を読み、C# が用意した 8 バイトの領域に色指定（`uint32`）と発光倍率（`float32`）を順に返す。`0x01000000` はその手のプレイヤー色、`0x00RRGGBB` は固定 sRGB 色。C# の `Build(mesh, out material)` は同じ定義のロック中に材質とメッシュを取得する。
- `scriptsaber_build_part_v1` と `scriptsaber_part_material_v1` は部品番号で対象を選ぶ。0 は刃、1 は柄。メッシュと材質の出力形式はそれぞれ既存の刃用関数と同じ。柄を省略した定義から柄を取得すると `PartMissing` を返す。C# の `Build(blade, handle, out bladeMaterial, out handleMaterial)` は同じ定義から各部品を読み、柄の省略を `handleMaterial == null` で表す。
- 容量不足時は `BufferTooSmall` と必要なサイズを返す。出力が複数ある場合も容量をすべて確認してから書き込む。必要サイズの単位は定義・診断がバイト数、メッシュが頂点数とインデックス数。C# は不足した配列を拡張して同じ入力で再呼び出しする。
- 呼び出し規約は C ABI。ポインター以外の長さ・容量・結果メタデータのフィールドはポインター幅の符号なし整数で、ステータスは符号付き 32 ビット整数。長さ・容量がゼロなら対応するポインターに null を渡せる。結果メタデータのポインターは必須。非空の範囲は型に合うアラインメントと有効な領域を持ち、入力・全出力・結果メタデータは互いに重ならない範囲を指す。

| 値 | ステータス | 結果 |
| --- | --- | --- |
| 0 | `Ok` | データを書き込んだ |
| 1 | `BufferTooSmall` | 必要なサイズを結果メタデータに返した |
| 2 | `InvalidSource` | ソースの診断メッセージと位置を返した |
| 3 | `InvalidDefinition` | 渡された定義の形式または内容が不正 |
| 4 | `InvalidArgument` | ポインターまたは範囲の引数が不正 |
| 5 | `InternalError` | Rust コアで内部エラーが発生 |
| 6 | `PartMissing` | 指定された任意部品が定義にない |
