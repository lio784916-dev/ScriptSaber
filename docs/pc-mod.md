# PC Mod のビルドと実機確認

対象は Windows x64 の Beat Saber 1.40.8、BSIPA 4.3.6、BeatSaberMarkupLanguage (BSML) 1.12.5。BSML は対象インスタンスに導入する。Rust の Windows MSVC ツールチェーン、.NET Framework 4.7.2 Targeting Pack、Direct3D 11 向けシェーダーをビルドする Unity Editor 2022.3.22f1 を使用する。PowerShell でリポジトリのルートから実行する。

```powershell
$beatSaberDir = 'C:\path\to\BSManager\BSInstances\1.40.8'
cargo build --offline --locked --release --target x86_64-pc-windows-msvc
dotnet build .\mod\ScriptSaber\ScriptSaber.csproj -c Release "-p:BeatSaberDir=$beatSaberDir"
```

通常のインストール先に Unity Editor があれば、`dotnet build` が必要に応じて `ScriptSaber/Surface` と `ScriptSaber/Trail` を 1 つのシェーダーバンドルへ生成し、Mod DLL に組み込む。Unity の場所が異なる場合は、先に `tools/BuildShaderBundle.ps1 -UnityPath <Unity.exe>` を実行する。生成済みのバンドルは `-p:ScriptSaberShaderBundle=<ファイルのパス>` でも指定できる。

ゲームを終了してから、次のファイルを対象インスタンスへ配置する。

| リポジトリ内のファイル | ゲームディレクトリ内の配置先 |
| --- | --- |
| `target/dotnet/bin/ScriptSaber/release/ScriptSaber.dll` | `Plugins/ScriptSaber.dll` |
| `target/dotnet/bin/ScriptSaber/release/scriptsaber_core.dll` | `Libs/Native/scriptsaber_core.dll` |
| `examples/` の作例など | `UserData/ScriptSaber/` 直下に任意の名前で配置 |

## ゲーム内でセイバーを選ぶ

1. `Solo` の選曲画面を開き、左側の `Mods` → `ScriptSaber` を選ぶ。
2. `Saber` の矢印でファイルを選ぶ。ファイルを追加した直後は `Refresh files` で一覧を更新する。`Standard saber` を選ぶとゲーム標準のセイバーに戻る。
3. 作者が公開した `param` があれば、`Parameter` の矢印で項目を切り替え、`−` と `+` で刻み分ずつ調整する。`Reset` は表示中の項目を作者の既定値に戻す。
4. `Apply` で保存する。選択と調整値は次の通常ソロプレイに反映し、ゲームを再起動しても復元する。

`ScriptSaber` タブを開いている間は、操作中の手のポインター本体に選択中のカスタムセイバーを表示する。レーザーはそのまま操作に使える。セイバーの切り替えと調整値は保存前でも表示に反映され、別のタブに移ると通常のポインターに戻る。

保存先は `UserData/ScriptSaber/settings.json`。選択はファイル名で保存し、調整値は内容の識別子（Content ID）で管理する。Content ID は BOM を除き、改行を LF にそろえ、末尾に LF を 1 つだけ残した UTF-8 の SHA-256 である。元の `.scriptsaber` に調整値を書き戻さない。選択の保存前は従来どおり `active.scriptsaber` を読み込む。選択したファイルが消えたか無効になった場合はゲーム標準のセイバーを表示する。

### 全 5 型を試す作例

[parameter-lab.scriptsaber](../examples/parameter-lab.scriptsaber) を `UserData/ScriptSaber/` に置き、選曲画面の左側の `Mods` → `ScriptSaber` で選ぶ。各パラメーターの値を変えて `Apply` を押すと、次のソロプレイで違いを確認できる。

| 表示名 | 型 | 変わるもの |
| --- | --- | --- |
| Trail opacity | 単位なし | トレイルの透明度 |
| Blade width | 長さ | 刃の幅 |
| Light angle | 角度 | MatCap の光の方位 |
| Trail duration | 時間 | トレイルが残る時間 |
| Color speed | 速度 | 刃が最も明るい水色に達する振りの速さ |

### 作者が調整値を公開する

```text
param width = 30mm range(20mm, 60mm) step(5mm) label("Blade width")
param tail = 150ms range(60ms, 300ms) step(15ms) label("Trail duration")

blade {
    let body = box(width, 24mm, 700mm).move(z = 350mm)
}
grip {}
trail {
    let ribbon = plane(bottom = 0mm, top = 700mm, duration = tail)
}
on frame {}
```

`param` はトップレベルに最大 32 個書ける。`=` に続く既定値、`range(下限, 上限)`、`step(刻み)` は、他の名前を参照しない同じ次元の数値式とする。既定値は範囲内に置き、刻みは正で範囲の幅以下とする。型は単位なし、長さ、角度、時間、速度を扱う。`label("表示名")` を省略すると変数名を表示する。

宣言より後の数値式から名前で参照できる。たとえば箱・円柱の寸法、輪郭の座標、トレイルの時間や透明度、`on frame` の色更新に使える。角度パラメーターは MatCap の灯の `angle`、`tilt`、`width` に使える。PC Mod は保存時に変更後の値で定義を開き直し、範囲外の値や、構文・形状の診断が出る変更を拒否する。Studio で開いた場合は宣言の既定値で評価する。

## ソロプレイでの確認

通常の外観確認は、検証専用インスタンスで FPFC のソロプレイを実行し、撮影した PC のゲーム画面と計測結果で完了とする。[TestHarness CLI](test-harness.md)

使用する座標系、形状ごとの UV、表面・色・発光の計算は、Studio での再現範囲とあわせて参照できる。 [描画・形状の再現契約](rendering-contract.md)

### 角柱の色と発光

左右の角柱を同じ緑にして発光倍率を 1.5 にするには、次のように書く。[サンプルファイル](../examples/blade-and-grip.scriptsaber)

```text
blade {
    let body = box(52mm, 32mm, 700mm).move(z = 350mm).color(#40C080).emission(1.5)
}
```

`color` を省略するか `context.playerColor` を指定すると、それぞれの手のゲーム設定色を使う。固定色は不透明な sRGB の6桁の16進数で指定する。

`emission` はゲームの描画色空間で刃の表面の RGB にかける一定倍率。0〜8 の整数または小数を指定でき、省略時は 1。0 では面が黒くなり、1 より大きくすると明るくなる。最終的な画面の明るさや光のにじみは、ゲームのポストエフェクトにも依存する。トレイルも同じ `color` と `emission` の規則を使い、省略時はその手のプレイヤー色になる。

プレイヤー色は倍率 1 で従来どおり白い芯と左右色のにじみを保つ。FPFC の検証環境では、倍率を 1 から 1.5 に上げても、すでに白く飽和した芯は同じ白になる。固定色では刃の面に指定色が見えるよう、ゲームの Bloom に渡すアルファを 0 にして不透明に描く。

### 刃と柄を組み合わせる

`blade` と同じ階層に `grip` を書くと、左右それぞれに刃と柄が表示される。`box` の中心は原点なので、刃を長さの半分だけ +Z に、柄を長さの半分だけ −Z に移すと刃元（Z = 0）で接する。各メッシュの色と発光倍率を個別に指定できる。材質を省略した部品には、その手のプレイヤー色と倍率 1 が適用される。

たとえば緑の刃に次のブロックを加えると、長さ 150 mm の橙色の柄が付く。柄を省略すると刃だけを表示する。[刃と柄を含むサンプル](../examples/blade-and-grip.scriptsaber)

```text
grip {
    let body = box(65mm, 50mm, 150mm).move(z = -75mm).color(#C06030).emission(0.5)
}
```

### 輪郭を押し出して先細りの刃を作る

Etched Saber の刃を表示できる。[動作する刃の作例](../examples/etched-blade.scriptsaber)

```text
let etchedSteel = material().color(#A4ADB9).emission(1.15)

blade {
    let section = path2(-20mm, 0mm)
        .cubicTo(control1 = (-15mm, 8mm), control2 = (15mm, 8mm), end = (20mm, 0mm))
        .lineTo(0mm, -5mm)
        .close()

    let body = section.extrude(700mm, endScale = 0.15).material(etchedSteel)
}
```

`path2` で XY 平面上の描き始めを指定し、`cubicTo` と `lineTo` で輪郭を描く。`close()` は終点を始点につなぐ。チェーンの呼び出しは左から右へ評価する。`extrude` は刃元の輪郭を +Z へ押し出し、両端を閉じる。`endScale` は先端の輪郭を XY 原点を基準に一様に拡大縮小する倍率で、0 より大きく 1 以下を指定できる。省略時は 1 で、刃元と刃先は同じ断面になる。この例では刃元 40 × 11 mm、刃先 6 × 1.65 mm になる。

三次ベジェ曲線は 24 分割し、1 断面のサンプル点は最大 512 個。同じ断面を複数の押し出しに使える。

### 名前付きの部品を組み合わせる

Etched Saber の全体作例は、刃本体とリブを `blade`、柄と口金を `grip` に記述する。各ブロックに `let` で複数のメッシュと断面を宣言できる。`delete guide` は先に宣言した仮メッシュを取り除く。残ったメッシュは宣言順に使われる。[動作する全体作例](../examples/etched-saber.scriptsaber)

`box(x, y, z)` と `cylinder(半径, 長さ)` の中心はセイバーのローカル原点で、円柱の軸は Z。`.move(x = ..., y = ..., z = ...)` に符号付きの距離を渡すと、指定した軸だけ移動する。`path2` の押し出しは Z = 0 から +Z へ伸びる。リブは独立した円柱なので、刃の `endScale` を変更しても同じ形状と位置を保つ。

`.material(名前)` は先に宣言した材質の設定をそのメッシュにコピーする。続く `.color(名前または色)` や `.emission(倍率)` の変更はそのメッシュに適用される。色には `#RRGGBB`、名前付きの固定色、`context.playerColor` を指定できる。既定の材質は各手のプレイヤー色と発光倍率 1。

`blade` と `grip` を合わせて、同時に存在するメッシュは片手あたり 32 個、頂点は合計 20,000 個まで。`delete` で取り除いたメッシュは、それ以降の上限計算から外れる。`trail` の生存束縛は片手あたり 32 個まで。

### トレイルを定義する

`blade`、`grip`、`trail`、`on frame` の 4 ブロックはすべて必須で、それぞれ 1 回だけ書く。順序は自由。`grip {}` と `on frame {}` は空でよいが、`trail {}` は「その手のトレイルを表示しない」を意味する。`stock` を束縛したときだけゲーム標準のトレイルを残す。

```text
trail {
    let standard = stock
}
```

```text
trail {
    let ribbon = plane(bottom = 0mm, top = 700mm, color = #40C080, emission = 1.5)
    let tipLine = line(z = 700mm, width = 8mm, duration = 150ms)
}
```

`stock` はメソッドチェーンを書けない定数で、1 手に 1 個だけ束縛できる。`plane` はスイング面に沿う厚み 0 のリボンで、`bottom` と `top` は刃元からの Z（`bottom >= 0`、`top > bottom`）。`line` はカメラに正対する一定幅の線で、`z` は追跡点の刃元からの Z、`width` はワールド単位の太さ（`0 < width <= 100mm`）。引数は名前付きで順序は自由。

PC の `plane` と `line` は、セイバーの位置と向きの履歴を補間し、画面で曲がりが目立つ区間に頂点を足す。先頭は現在の刃に合わせ、追跡が途切れた区間では帯を分ける。

`duration` は履歴を残す時間（既定 150ms、`0 < duration <= 2s`）、`opacity` は 0〜1（既定 1）、`color` は既定 `context.playerColor`、`emission` は 0〜8（既定 1）、`blend` は `additive`（既定）か `alpha`。`additive` は色を加算し、`alpha` は `coverage = newness * opacity` をアルファとして上に重ねる。Bloom はどちらも加算で、`alpha` では `bloom_alpha * coverage` を加える。`stock` に `blend` は書けない。トレイルは常に古い側へ向かって `opacity` から 0 へ線形にフェードする。`trail` 内でも `delete 名前` で束縛を解除できる。

`color` には静的なグラデーションも書ける。位置は 0 が新しい側、1 が古い側で、2〜4 個の停止色を前の位置以上に並べる。

```text
trail {
    let ribbon = plane(
        bottom = 0mm,
        top = 700mm,
        color = gradient(0 context.playerColor, 0.5 #00FF00, 1 #FF0000)
    )
}
```

停止色は固定 sRGB または `context.playerColor`。色は既存の sRGB の `mix` と同じ規則でサンプルし、Bloom アルファも停止色ごとの規則（プレイヤー色は `clamp(emission, 0, 1)`、固定色は 0）で補間する。位置が等しい場合は後ろの停止色を優先する。最初と最後の位置は 0 と 1 でなくてもよく、範囲外の年齢は端の色へクランプする。1 個・5 個以上・範囲外・減少は読み込みエラー。`stock` はグラデーションを使えない。

`on frame` では `plane` と `line` のトレイル色を `trail.名前.color(...)` で更新できる。`stock`、未宣言、削除済み、`on frame` より後に宣言されたトレイルは読み込みエラーになる。単色の更新色は固定 sRGB だけで、`context.playerColor` は使えない。`mix` は使える。更新色の Bloom アルファは 0 になり、更新は手ごと・記述順に適用され、同じトレイルへの複数の更新は最後が勝つ。単色とグラデーションは合成しない。フレーム評価で例外が発生した場合、PC はゲーム標準モデルへ戻る。

トレイルは、現在のメッシュ AABB の中心とカメラの距離が遠い順に描く。距離が等しい場合は左手、次に `trail` 内の定義順とする。`additive` と `alpha` が混在しても同じ順序を使い、1 本のトレイルの内部は古いサンプルから新しいサンプルへ描く。PC は毎フレーム `sortingOrder` を明示的に設定する。

更新にも `color(gradient(...))` を書ける。停止色は 2〜4 個で、`context.playerColor` を使える。位置には `saber.speed` などの動的な値を使え、評価時に 0〜1 に収め、前の位置より小さければ前の位置にそろえる。停止色ごとの Bloom アルファは、プレイヤー色なら `clamp(emission, 0, 1)`、固定色なら 0 として色と同じく補間する。

```text
trail {
    let ribbon = plane(bottom = 0mm, top = 700mm)
}

on frame {
    let t = (saber.speed / (8m / 1s)).clamp(0, 1)
    trail.ribbon.color(mix(#2050FF, #FFD040, t))
    trail.ribbon.color(gradient(0 context.playerColor, t #00FF00, 1 #FF0000))
}
```

### 左右の速度でリブの色を更新する

`on frame` では `saber.speed` を各手のゲーム内速度（m/s）として読み、`blade.rib` と `blade.body` の材質色を更新できる。次の記述は 0 m/s で `ribRest`、8 m/s 以上で `ribFast` を使い、中間では sRGB の各成分を補間する。

```text
on frame {
    let t = (saber.speed / (8m / 1s)).clamp(0, 1)
    blade.rib.color(mix(ribRest, ribFast, t))
}
```

全体作例は同じ `t` を使って `blade.body` も `bodyRest` から `bodyFast` へ更新する。刃本体は静止時の濃い青から、8 m/s 以上で明るい水色になる。更新対象は先に宣言した名前付きメッシュで、同じフレームに複数の更新を書いたときは記述順に適用する。`.color(...)` は対象部品の色だけを変える。[動作する全体作例](../examples/etched-saber.scriptsaber)

### 模様と MatCap を組み合わせる

Etched Saber の全体作例では、各手の速度に合わせて刃本体とリブの両方を着色する。刃全体は静止時の濃い青から、8 m/s 以上で明るい水色になる。振った跡には `trail { let standard = stock }` で束縛した Beat Saber 標準のトレイルが出る。[Etched Saber の全体作例](../examples/etched-saber.scriptsaber)

柄には `texture.stripes`、鋼材には `texture.noise` と二灯の `matcap` を使う。`stripes(along = v, repeat = 12, colors = (#FFFFFF, #808080))` は UV の V 方向に 2 色の組を 12 回繰り返す。`along = u` も指定でき、端面にもその面の UV に沿って縞が入る。

`texture.noise(scale = 1.5mm, seed = 7)` はセイバーのローカル座標に固定した 3D ノイズを宣言する。`.range(0.82, 1.0)` はノイズを表面色へ掛ける範囲を決め、`.toNormal(height = 0.08mm)` は MatCap の照明に使う表面法線を変化させる。同じシードと座標から同じ模様を計算する。

`matcap()` にはベース色と最大 2 灯を指定できる。角度は画面の右が 0°、上が 90°、傾きはカメラ方向が 0°。各灯は `intensity`、`color`、光の広がりを指定する `width` を持つ。全体作例は実行時に模様を計算するため、画像ファイルを用意せずに読み込める。[Etched Saber の全体作例](../examples/etched-saber.scriptsaber)

### VR 固有の懸念をヘッドセットで確認する

左右眼の描画差、立体視での奥行き、装着時の操作感など、具体的な VR 固有の懸念がある場合に限り、ヘッドセットを装着して対象の項目を手動で確認する。

1. BSManager の 1.40.8 を起動し、`Logs/_latest.log` で `ScriptSaber ready to build saber meshes with the Rust core in standard solo play.` を確認する。
2. ソロの Standard で曲を始め、左右に 52 × 32 × 700 mm の角柱が表示されることを確認する。刃元が標準セイバーの刃元とそろい、刃先が手の前方を向き、左右それぞれに設定したセイバーカラーに従う。成功ログの `ScriptSaber applied` で始まる行には、生成した部品名と頂点数が出る。
3. メニューへ戻り、別の曲を始める。ファイルはプレイ開始ごとに読み直される。ファイルが見つからない場合や記述エラー時は、標準セイバーでプレイできる。記述エラーのログには行、列、0 始まりのバイト位置が入る。

Mod は曲の開始時に部品ごとの静的メッシュを生成し、それぞれ左右で共有する。色と配置の反映は既存ゲームのセイバー情報を使う。ヒット判定、スコア、コントローラー追跡は Beat Saber が担当する。
