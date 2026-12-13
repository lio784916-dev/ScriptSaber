# PC Mod のビルドと実機確認

## 配布 ZIP から導入する

配布先は [配布ページ](https://lio784916-dev.github.io/ScriptSaber/)・[導入ガイド](https://lio784916-dev.github.io/ScriptSaber/guide.html)（実体は [GitHub Releases](https://github.com/lio784916-dev/ScriptSaber/releases)）です。Windows x64 の Beat Saber 1.40.8・1.39.1・1.34.2・1.29.1 のいずれかに、[版プロファイル](../mod/GameVersions.props) の範囲の BSIPA と BeatSaberMarkupLanguage（BSML）を用意し、BSManager の **Mod** タブへ対応バージョンの Mod ZIP をドラッグ＆ドロップして Beat Saber を起動します（BSIPA の `IPA/Pending` 経由で自動配置されます）。手動で入れる場合はゲームを終了して ZIP をゲームフォルダー直下に展開し、`Plugins/ScriptSaber.dll` と `Libs/Native/scriptsaber.dll` が配置されたことを確認します。内蔵作例は本体に組み込まれているため、自作の `.scriptsaber` だけを `UserData/ScriptSaber/` に置きます。

## ソースからビルドする

Windows x64 の Beat Saber に、[版プロファイル](../mod/GameVersions.props) の依存条件を満たす BSIPA と BSML（`Plugins/BSML.dll`）を導入する。Rust の Windows MSVC ツールチェーン、.NET Framework 4.7.2 Targeting Pack、プロファイル指定の Unity Editor を用意し、PowerShell でリポジトリのルートから実行する。

```powershell
$beatSaberDir = 'C:\path\to\BSManager\BSInstances\1.40.8'
cargo build --offline --locked --release --target x86_64-pc-windows-msvc -p scriptsaber
dotnet build .\mod\ScriptSaber\ScriptSaber.csproj -c Release "-p:BeatSaberDir=$beatSaberDir"
```

`dotnet build` は `BeatSaberDir` からゲーム版を検出し、その版のプロファイルで manifest を生成する。必要に応じて Unity Hub の標準インストール先にある Editor を使い、Surface、Trail、Ui の Direct3D 11 シェーダーを `target/shaders/<Unity 版>/scriptsaber-shaders.bundle` に生成して Mod DLL に組み込む。使う Unity 版はゲーム版ごとに [版プロファイル](../mod/GameVersions.props) で決まる。手動で生成する場合は `./tools/BuildShaderBundle.ps1 -UnityVersion <Unity 版>` を実行する。生成済みのバンドルは `-p:ScriptSaberShaderBundle=<ファイルのパス>` で指定できる。

ゲームを終了してから、次のファイルを対象インスタンスへ配置する。

| リポジトリ内のファイル | ゲームディレクトリ内の配置先 |
| --- | --- |
| `target/dotnet/bin/ScriptSaber/release/ScriptSaber.dll` | `Plugins/ScriptSaber.dll` |
| `target/x86_64-pc-windows-msvc/release/scriptsaber.dll` | `Libs/Native/scriptsaber.dll` |
| `examples/` の作例など | `UserData/ScriptSaber/` 直下に任意の名前で配置 |

Windows デスクトップと PC Mod は同じネイティブ DLL を使う。ゲーム外で変更した作品や設定は、次に選択画面を開いたとき、または通常ソロを始めるときに読み直す。

## ゲーム内でセイバーを選ぶ

ソースは先頭 BOM を含む UTF-8 の生バイト数で 65,536 バイト以下とする。

メインメニュー左の Mod 一覧から **ScriptSaber** を開くと、専用画面が 3 ペインで開く。

| ペイン | 操作 |
| --- | --- |
| 左（Left） | Mod 有効・無効、**Reset（初期値）**、一覧の再読み込み、表示言語の切替 |
| 正面（Main） | **手持ち / ポインター**、3D 模型の操作案内とスイング。ソースタブでは現在の表示モードと **ステップ実行**（`<<`・`<`・`>`・`>>`）が加わる |
| 右（Right） | **Sabers（作品一覧）**、**Adjustments（調整）**、**Events（イベント）**、**Source（ソース）** の 4 タブ |

**Solo** 選曲中の **Mods → ScriptSaber** では、上部バーに Mod 有効・無効と **Reset** があり、左に模型の操作案内、右に作品一覧・調整・イベントの 3 タブがある。ソース編集はメインメニューの専用画面で行う。作品一覧で内蔵作例か `UserData/ScriptSaber/` に置いたファイルを 1 本選ぶと、選択が自動保存される。Mod を無効にすると、次の通常ソロでは Beat Saber の標準セイバーと標準トレイルでプレイし、ScriptSaber の曲中イベント処理を行わない。再び有効にすると選択中の作品が適用される。

専用画面を開くと **手持ち** になり、両手のコントローラーモデルに代わって、選択作品または Studio の表示ステップのセイバーを実寸で持てる。位置・向きにはプレイと同じゲームのコントローラー補正が効き、手を振るとトレイルを確認できる。専用画面の **ポインター** と Solo ではコントローラーを表示する。手持ちとポインターの両方で、ゲームのレーザーは手元から出る。切替は保存せず、専用画面を閉じるとコントローラーの見た目に戻る。

手持ちの `stock` には Beat Saber の標準セイバープレハブの `SaberTrail` と描画部品を使う。ゲームのトレイル強度と作品の調整を適用し、手持ちの軌跡はカスタムトレイルと同じメニューの実時間で進む。試射による部品と自作トレイルの色にはプレビューの試射履歴が反映される。

1.29.1 と 1.34.2 ではゲームが標準プレハブを読み込むまで、手持ちの `stock` だけを省略する。初回メニューで表示されない場合は、通常ソロをプレイしてから専用画面を開き直す。

専用画面と Solo の 3D 模型は、メニューの立ち位置からペインの中心に向かって水平に 55 cm、床から 1 m の位置に底面の中心を置く。初期表示では切っ先が上を向き、縮尺は最大 1/3、切っ先は床から 150 cm 以下に収まる。**再生** を押すと、停止中に表示している BPM で振り角 0° から始まる。初回は 15 BPM。**速く** は停止中なら 15 BPM で再生し、再生中なら倍速にする。**遅く** は再生中の速度を 15 BPM を下限として半分にし、15 BPM で押すと停止する。停止時は振り角が 0° に戻って軌跡が消える。

ペインを指して右スティックを左右に倒すと長軸回転し、上下で底面の中心を基準に 0.5～4 倍の範囲で拡大・縮小する。両軸のデッドゾーンは 0.2。3D 表示の案内欄でレーザーを横にドラッグしても長軸回転できる。見下ろす角度は頭を動かして変える。拡大した模型はペインに重なることがある。**両手 / 右 / 左** で表示する手を切り替え、**視点リセット** で手の選択を保持したまま初期の回転と倍率へ戻す。

**Events** には選択中のセイバーの各パーツが参照する組み込みイベントを表示する。表示された種類の有効設定を切り替え、プレビューで試射できる。`events.combo` を参照する作品では、同じタブで試射用コンボを増減し、`0` で戻せる。組み込みイベントとコンボのどちらも参照しない作品には「このセイバーにはイベントの演出がありません」と表示する。作品の切り替えで行が隠れても、その種類の有効設定は保存される。

**Source** では上部でファイル名を指定し、本文を編集する。3D モードでは正面ペインに操作案内を表示する。断面（XY または RZ）、テクスチャ、材質の球はペイン内に描く。枠内左上で現在のモードを強調し、データがあるモードはレーザーで押して切り替えられる。ステップを移動するかソースを再評価すると自動選択に戻る。**Save（保存）** は編集中の本文を確定する操作で、作品選択や調整の変更は自動保存される。[ソースの編集・表示規則](studio-architecture.md)

AI タブと File メニューのセッション TOML は、Desktop と Web の作業画面で使える。Desktop は `--beat-saber DIR` でゲーム用フォルダーを開ける。[Desktop の AI 操作](../hosts/desktop/README.md#ai-とセッション-toml)

### 共通調整

作者の `param` の有無にかかわらず、どの作品でも同じ項目を使える。

| 項目 | 効果 |
| --- | --- |
| Thickness | 部品の X・Y の太さを 50〜200% にする。自作の線トレイルの幅も同じ倍率で変える |
| Length | 刃元を基準に部品の Z の長さとトレイルの刃元からの距離を 50〜200% にする |
| Trail length | トレイルが残る時間を 50〜200% にする |
| Trail opacity | 作品の透明度設定に 0〜200% を掛ける。自作トレイルの不透明度は最大 1 |
| Trail color | 作品の単色、グラデーション、フレーム更新色を指定色で置き換える。解除すると作品の色を使う |
| Show trail | 作品が指定したトレイルを表示または非表示にする |

スライダー左端の **←** で、その項目だけを初期値に戻す。共通調整の 4 つの倍率は 100%、作者パラメーターは `param` 宣言の既定値に戻る。軌跡を作品の色に戻すには **軌跡の色** をオフにする。

`stock` を宣言した作品にもトレイルの項目を適用する。標準トレイルの色を指定した間は白い先端も指定色になる。共通調整は外観に作用し、ゲームの当たり判定やスコアは Beat Saber が元の形状で処理する。

選択・Mod の有効状態・表示言語・イベント設定・最後に再生したスイングの BPM は `UserData/ScriptSaber/runtime-state.json` に自動保存する。再起動後は停止中のテンポ表示に保存した BPM を表示する。初期状態では Mod が有効で、内蔵の先頭作例（Pro）を選ぶ。選択したファイルが消えたか無効になった場合はゲーム標準のセイバーを使う。

調整タブの共通調整と作者 `param` の変更は、親作品を保ったまま `adjusted/<親 Content ID>.scriptsaber` に自動保存する。Content ID は BOM を除き、改行を LF にそろえ、末尾に LF を 1 つだけ残した UTF-8 の SHA-256 である。派生ファイルの `meta.adjustedFrom` に親の ID を記録する。対応する派生版は起動時や一覧の再読み込み後に自動適用される。**Reset** は選択中の派生ファイルを削除して親作品へ戻し、イベントをすべて有効にして長軸回転を初期化する。スイング速度・選択タブ・表示言語は維持する。

### 調整パラメーターを試す内蔵作例

内蔵の [Pulse Reactor](../examples/pulse-reactor.scriptsaber) をゲーム内の **ScriptSaber** で選ぶと、調整タブから作者定義のパラメーターをそのまま試せる。各値を変えると次のソロプレイに自動で適用される。

| 表示名 | 型 | 変わるもの |
| --- | --- | --- |
| Blade radius | 長さ | 六角クリスタル刃の太さ |
| Guard size | 単位なし | ガードと発光フィンの拡大率 |
| Trail duration | 時間 | トレイルが残る時間 |
| Pulse speed | 速度 | 発光とトレイルグラデーションが最大化する振りの速さ |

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
```

`param` はトップレベルに最大 32 個書ける。`=` に続く既定値、`range(下限, 上限)`、`step(刻み)` は、他の名前を参照しない同じ次元の数値式とする。既定値は範囲内に置き、刻みは正で範囲の幅以下とする。型は単位なし、長さ、角度、時間、速度を扱う。`label("表示名")` を省略すると変数名を表示する。

宣言より後の数値式から名前で参照できる。たとえば箱・円柱の寸法、輪郭の座標、トレイルの時間や透明度、`.onFrame` の色更新や `when` の条件に使える。フレーム式で使える数値は単位なし・長さ・時間・速度。角度を使う計算は静的な式で行う。たとえば `finishAngle / 360deg` は角度パラメーターから 0〜1 の粗さを計算する。パラメーターは宣言の既定値で評価し、`adjust` の `param.<名前>` で上書きできる。

### 調整をソースに含める

トップレベルに `adjust` を最大 1 ブロック書ける。共通調整のキーは `thickness`、`length`、`trailLength`（各 0.5〜2.0）、`trailOpacity`（0〜2.0）、`trailColor`（`#RRGGBB`）、`showTrail`（`true` または `false`）。倍率の既定値は 1、色の省略時は作品の色、表示の既定値は `true`。各キーは 1 回だけ指定する。

```text
adjust {
    thickness = 1.1
    trailColor = #4AB6DE
    param.width = 40mm
}
```

`param.width` は宣言と同じ次元の、許容範囲内の定数式を取る。ブロックがファイル末尾にあっても、`param` の上書きは部品やトレイルの評価に先立って解決する。共通調整はメッシュとトレイルの出力に適用し、XY 断面の編集座標は元の単位と寸法を保つ。[描画・形状の再現契約](rendering-contract.md)

## 言語リファレンス

| 書きたいもの | 書き方と作例 |
| --- | --- |
| 刃と柄の形 | [名前付きの部品](#名前付きの部品を組み合わせる)、[断面の押し出し](#輪郭を押し出して先細りの刃を作る)、[円錐と回転](#円錐を回転して刃先に置く) |
| 色・模様・反射・発光 | [色と発光](#角柱の色と発光)、[材質と照明](#模様と材質の照明を組み合わせる) |
| セイバーの残像 | [標準・平面・線のトレイルとグラデーション](#トレイルを定義する) |
| 曲中に変わる色 | [手の速度](#左右の速度でリブの色を更新する)、[イベントの経過時間と分岐](#曲中イベントで色を切り替える) |
| 作者名や調整項目 | [JSON メタデータ](#メタデータを添える)、[作者定義のパラメーター](#作者が調整値を公開する)、[`adjust` ブロック](#調整をソースに含める) |

## ソロプレイでの確認

通常の外観確認は、検証専用インスタンスで FPFC のソロプレイを実行し、撮影した PC のゲーム画面と計測結果で完了とする。[TestHarness CLI](test-harness.md)

使用する座標系、形状ごとの UV、表面・色・発光の計算は、Studio での再現範囲とあわせて参照できる。 [描画・形状の再現契約](rendering-contract.md)

PC Mod の鏡面には、ゲーム同梱の `NotesReflection` を使う。メニューの模型・手持ち・材質の球とプレイ中のセイバーに同じ環境が映る。粗さが低いほど模様がはっきりし、視点を動かすと映り込みが動く。拡散は半球近似で、Cubemap を取得できない場合は鏡面にも半球近似を使う。Desktop・Web は鏡面にも半球近似を使うため、低粗さの金属の見え方が PC Mod と異なる。[反射の描画契約](rendering-contract.md#法線摂動と視点固定照明)

### 角柱の色と発光

左右の角柱を同じ緑にして発光倍率を 1.5 にするには、次のように書く。

```text
blade {
    let body = box(52mm, 32mm, 700mm).move(z = 350mm).color(#40C080).emission(1.5)
}
```

`color` を省略するか `context.playerColor` を指定すると、それぞれの手のゲーム設定色を使う。固定色は不透明な sRGB の6桁の16進数で指定する。

`emission` は描画する面の Linear RGB に掛ける一定倍率。0〜8 の整数または小数を指定でき、省略時は 1。0 では面が黒くなり、Bloom への色の寄与もなくなる。メッシュの Bloom は `material().bloom(重み)` で指定する。固定色、プレイヤー色、フレーム更新色に同じ重みが適用され、省略時は 0。[Pro](../examples/pro.scriptsaber) は `.bloom(1)` を指定する。

### 刃と柄を組み合わせる

`blade` と同じ階層に `grip` を書くと、左右それぞれに刃と柄が表示される。`box` の中心は原点なので、刃を長さの半分だけ +Z に、柄を長さの半分だけ −Z に移すと刃元（Z = 0）で接する。各メッシュの色と発光倍率を個別に指定できる。材質を省略した部品には、その手のプレイヤー色と倍率 1 が適用される。

たとえば緑の刃に次のブロックを加えると、長さ 150 mm の橙色の柄が付く。柄を省略すると刃だけを表示する。[基本作例（Pro）](../examples/pro.scriptsaber)

```text
grip {
    let body = box(65mm, 50mm, 150mm).move(z = -75mm).color(#C06030).emission(0.5)
}
```

### 輪郭を押し出して先細りの刃を作る

閉じた 2D 断面を押し出して先細りの刃を表示できる。[日本刀の作例（Crimson Katana）](../examples/crimson-katana.scriptsaber)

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

複数の部品を `blade` と `grip` に並べて 1 本のセイバーを組み立てられる。各ブロックに `let` で複数のメッシュと断面を宣言でき、`delete 名前` は先に宣言した仮メッシュを取り除く。残ったメッシュは宣言順に使われる。[SF 回転体の作例（Astral Hilt）](../examples/astral-hilt.scriptsaber) · [装飾作例（Moonflower）](../examples/moonflower.scriptsaber)

基本図形は部品原点を中心に生成する。`box(x, y, z)` は各軸の全幅を取る。`cylinder(radius, length)` と `cone(radius, length)` の軸は Z。円錐は −Z 側を閉じ、+Z 側に先端を置く。`sphere(radius)` は球、`tube(outerRadius, innerRadius, length)` は Z 軸に沿う中空円柱。Z 軸を主軸とする `torus(majorRadius, tubeRadius, axialRadius = tubeRadius)` は、中心円の半径と、管断面の半径方向・Z 方向の半径を取る。

寸法は正の有限な長さで、`param` や `let` の値も使える。位置引数に続けて名前付き引数を書ける。中空円柱は `innerRadius < outerRadius`、トーラスは `tubeRadius < majorRadius` とする。基本形状、`cubicTo`、`extrude` は名前付きの `segments` で分割数を指定できる。球の緯度は `rings`、トーラスの管断面は `tubeSegments` で指定する。範囲と既定値は[分割数と頂点数](rendering-contract.md#分割数と頂点数)を参照。次の例は刃元の細長いリング、切っ先の球、柄の中空円柱を配置する。

```text
blade {
    let body = cone(radius = 8mm, length = 700mm).move(z = 350mm)
    let ring = torus(30mm, 3mm, axialRadius = 12mm)
    let tip = sphere(radius = 5mm).move(z = 700mm)
}
grip {
    let handle = tube(outerRadius = 14mm, innerRadius = 10mm, length = 150mm).move(z = -75mm)
}
trail {}
```

`.move(x = ..., y = ..., z = ...)` は符号付きの距離を加算する。`.move(radius = 6mm, angle = 90deg, z = 12mm)` は +Y に 6 mm、+Z に 12 mm 移動する。`radius` と `angle` は一組で指定し、`z` は省略できる。`path2` の押し出しは Z = 0 から +Z へ伸びる。Etched Saber のリブは独立した円柱なので、刃の `endScale` を変更しても同じ形状と位置を保つ。

### メタデータを添える

```text
meta {
    "author": "作例作者",
    "tags": ["etched", "blue"],
    "revision": 9007199254740993
}
```

`meta` はトップレベルの任意の位置に一つ追加できます。中身は JSON オブジェクトで、配列やオブジェクトの深さは外側を 1 として最大 32 です。JSON 内のコメントや末尾カンマは構文エラーになります。宣言全体は先頭 BOM を含むソースの 65,536 バイト上限に含まれます。

外側の波括弧を含め、空白・改行・キー順・重複キー・数値やエスケープの表記を保持します。`meta {}` は空のオブジェクトを宣言します。メタデータは制作者や管理ツールが利用する情報で、セイバーの形状・色や DSL の名前解決から独立しています。PC Mod の設定キーはソースに基づくため、メタデータを編集すると変わることがあります。重複キーや単独の UTF-16 サロゲートを表すエスケープの解釈は、取り出した JSON を読む処理系に依存します。[RFC 8259](https://www.rfc-editor.org/rfc/rfc8259)

### 円錐を回転して刃先に置く

```text
let tipTilt = 22deg
blade {
    let tip = cone(32mm, 130mm)
        .move(x = 6mm, z = 640mm)
        .rotate(y = tipTilt, pivot = center)
}
```

`cone` の寸法には正の長さ、または先に宣言した数値名から始まる長さの式を使う。`.rotate()` は少なくとも一軸を `x`、`y`、`z` から選び、角度を指定する。角度には `deg` と、参照可能な `let` や `param` を含む式を使える。未指定の軸は 0 度で、一つの呼び出しは X、Y、Z の順に適用する。各操作は左から順に適用する。回転の既定中心はセイバー原点。`pivot = center` を指定すると、その時点の頂点の AABB 中心が基準になる。この例の円錐は移動後の `(6mm, 0mm, 640mm)` を中心に傾く。`.scale(2)` は全軸を、`.scale(x = 2, z = 0.5)` は指定軸をセイバー原点基準で拡大・縮小する。右手を基準に作り、左手は完成形を X 軸方向に鏡映する。[SF 回転体の作例（Astral Hilt）](../examples/astral-hilt.scriptsaber) · [形状と変換の規約](rendering-contract.md#部品の移動と回転)

`.material(名前)` は先に宣言した材質の設定をそのメッシュにコピーする。続く `.color(名前または色)`、`.emission(倍率)`、`.unlit()` はそのメッシュに適用される。色には `#RRGGBB`、名前付きの固定色、`context.playerColor` を指定できる。既定の材質は各手のプレイヤー色、発光倍率 1、照明あり、Bloom 0。光る刃などに照明を掛けず、色に発光倍率を掛けた平坦な表示にするには `.unlit()` を使う。[材質の構文](geometry-dsl.md#材質)

### 回転体・変形・複製を組み合わせる

開いた `path2(r, z)` に `.lathe()` を適用すると、Z 軸まわりの回転体になる。`.bend()` と `.twist()` は現在のメッシュの Z 範囲に沿って曲げやねじりを加える。`.flat()` は三角形ごとの面法線に切り替える。

`.radial()`、`.linear()`、`.mirror()` は複製を 1 メッシュにまとめる。同じパートに作った部品を `merge(a, b, ...)` で合わせると、結合元は消費され、先頭の材質を引き継ぐ。`.onFrame` は結合後に指定する。[v1 造形 DSL の構文と制約](geometry-dsl.md)

`blade` と `grip` を合わせて、同時に存在するメッシュは片手あたり 32 個、頂点は合計 20,000 個まで。`delete` と `merge` でメッシュ枠を回収できる。複製や `.flat()` が頂点上限を超えると、読み込み時に必要数と使用数が表示される。Studio の AI コマンドでは各メッシュの頂点数を確認でき、合計が 16,000 頂点以上で警告が出る。`trail` の生存束縛は片手あたり 32 個まで。[Studio の AI コマンド](studio-architecture.md#セッション-toml-と-ai)

### トレイルを定義する

`blade`、`grip`、`trail` はそれぞれ 1 回書く。順序は自由。`grip {}` は柄の追加部品なし、`trail {}` はトレイルなしを意味する。`stock` を束縛したときだけゲーム標準のトレイルを残す。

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

`plane` と `line` は、生成時に付けた `.onFrame` の `self.color(...)` で色を更新できる。単色には `mix` などの固定 sRGB 色式を使い、Bloom アルファは 0 になる。更新は手ごとに記述順で適用され、同じトレイルへの最後の更新が有効になる。`delete` はトレイルとハンドラを削除する。フレーム評価に失敗すると、PC はゲーム標準モデルへ戻る。

トレイルは、現在のメッシュ AABB の中心とカメラの距離が遠い順に描く。距離が等しい場合は左手、次に `trail` 内の定義順とする。`additive` と `alpha` が混在しても同じ順序を使い、1 本のトレイルの内部は古いサンプルから新しいサンプルへ描く。PC は毎フレーム `sortingOrder` を明示的に設定する。

更新にも `self.color(gradient(...))` を書ける。停止色は 2〜4 個で、`context.playerColor` を使える。位置には `saber.speed` などの動的な値を使え、評価時に 0〜1 に収め、前の位置より小さければ前の位置にそろえる。停止色ごとの Bloom アルファは、プレイヤー色なら `clamp(emission, 0, 1)`、固定色なら 0 として色と同じく補間する。

```text
trail {
    let ribbon = plane(bottom = 0mm, top = 700mm)
        .onFrame {
            let t = (saber.speed / (8m / 1s)).clamp(0, 1)
            self.color(gradient(0 context.playerColor, t #00FF00, 1 #FF0000))
        }
}
```

### 左右の速度でリブの色を更新する

`.onFrame` はメッシュ・`plane`・`line` の生成チェーンの末尾に一度だけ書ける。ハンドラは各手の速度（`saber.speed`、m/s）を読み、自身の材質色を `self.color(...)` で更新する。次の記述は 0 m/s で `ribRest`、8 m/s 以上で `ribFast` を使い、中間では sRGB の各成分を補間する。

```text
blade {
    let rib = cylinder(1.5mm, 680mm).move(y = 7mm, z = 350mm)
        .onFrame {
            let t = (saber.speed / (8m / 1s)).clamp(0, 1)
            self.color(mix(ribRest, ribFast, t))
        }
}
```

同じフレームに複数の色更新を書くと、最後の色が適用される。[イベント・速度連動の作例（Pulse Reactor）](../examples/pulse-reactor.scriptsaber)

### 曲中イベントで色を切り替える

`.onFrame` は評価中の手と曲全体の `events` を読める。次の例は刃本体に、最後に成功カットした直後は白、それから 250 ms かけて青を適用する。誤方向と誤手では橙、ボムでは赤、フルコンボ成立時は緑を使う。

```text
blade {
    let body = box(40mm, 12mm, 700mm).move(z = 350mm)
        .onFrame {
            let recovery = (events.noteCut.elapsed / 250ms).clamp(0, 1)
            let shade = match events.latest() {
                noteCut => mix(#FFFFFF, #438ACC, recovery),
                wrongDirection => #FFB040,
                wrongHand => #FFB040,
                bombCut => #FF3040,
                fullCombo => #40FF80,
                none => #438ACC,
            }
            self.color(shade)
        }
}
```

| 入力 | 範囲 |
| --- | --- |
| `events.noteCut`、`events.wrongDirection`、`events.wrongHand`、`events.bombCut` | 実際に切った手の成功カット、方向違い、手違い、ボム切断 |
| `events.fullCombo` | 曲に対する公式のフルコンボ成立 |
| `events.combo` | 曲の現在コンボ数 |
| `events.latest()` | 現在の手と曲全体の中で最後に起きた種別。未発生は `none` |

各イベントの `.elapsed` は最後の発生からの曲内秒数、`.count` は発生回数。未発生時は正の無限大と 0、発生時刻と同時の経過秒数は 0。取り逃しはコンボの変化に反映される。`events.latest()` はコンボ数の変化を数えない。同時刻なら曲全体を優先し、同順位では最後に記録した種別を選ぶ。一回のカットで両方の誤りが成立したときは切った手の方向違い、手違いの順に各 1 回記録する。

`match 値 { 種別 => 式, … }` は選んだ枝の値を返す。すべての種別を指定するか、最後に `_ => 式` で残りを扱う。各枝は同じ型を返す。数値には同じ次元が必要。色やイベント種別も返せて、他の式の引数や `let` に使える。真偽値も返せる。未発生の経過秒数を正の定数で割ると無限大のままで、`clamp`、`mix` の補間係数、グラデーション停止位置では上限に収まる。

`event 名前 = when 真偽式` を `blade`、`grip`、`trail` のブロック内に書くと、同じパーツにある宣言後のハンドラから `名前.elapsed` と `名前.count` を読める。条件は時刻付きのゲーム通知で判定し、偽から真へ変わった通知を記録する。たとえば `when events.combo > 0 && events.combo % 100 == 0` は 100 コンボごとの到達を記録する。[パーツイベントの規則と作例](part-events.md)

### 模様と材質の照明を組み合わせる

[Pulse Reactor](../examples/pulse-reactor.scriptsaber) の柄には UV 縞、ガードと装甲には色ノイズ・法線摂動・光学設定を使う。柄の `texture.stripes(along = v, repeat = 10, colors = (#DCE4F0, #465064))` は UV の V 方向に 2 色の組を 10 回繰り返す。`along = u` も指定でき、端面にもその面の UV に沿って縞が入る。

`texture.noise(scale = 1.5mm, seed = 7)` はセイバーのローカル座標に固定した 3D ノイズを宣言する。`.range(0.82, 1.0)` はノイズを表面色へ掛ける範囲を決め、`.toNormal(height = 0.08mm)` は照明に使う表面法線を変化させる。同じシードと座標から同じ模様を計算する。

| `material()` の設定 | 既定値 | 意味 |
| --- | --- | --- |
| `.metallic(値)` | 0 | 金属成分の割合 |
| `.roughness(値)` | 0.5 | ハイライトの広がり |
| `.fresnel(値)` | 0.04 | 非金属成分の正面反射率 F0 |
| `.bloom(重み)` | 0 | ゲームの Bloom に渡す重み |

4 項目はそれぞれ 0〜1 の無次元式を取り、先に宣言した `let` や `param` の数値を参照できる。`color`、`emission`、`texture`、`normalMap` を含め、各設定を一つの `material()` 内に一度ずつ書ける。`metallic`、`roughness`、`fresnel`、`normalMap` のどれかを明示すると、既定値と同じ値を指定した場合も二灯の視点固定照明が有効になる。旧 `matcap()` と `.matcap(名前)` は `material()` の光学設定へ置き換える。[描画・形状の再現契約](rendering-contract.md)

### VR 固有の懸念をヘッドセットで確認する

左右眼の描画差、立体視での奥行き、装着時の操作感など、具体的な VR 固有の懸念がある場合に限り、ヘッドセットを装着して対象の項目を手動で確認する。

- 3 ペインの文字の読みやすさと左右の見渡しやすさ、左右眼の描画差、立体視でのパネルと正面展示の奥行き。
- スティックの左右回転・上下ズームとレーザー操作での縦ドラッグの操作感。
- 正面の模型の位置と大きさ、セイバーを手持ちで振ったときの見え方と操作を妨げないこと、金属の映り込み。

ソロプレイの表示を確認する場合は、次の手順を使う。

1. BSManager の 1.40.8 を起動し、`Logs/_latest.log` で `ScriptSaber runtime ready for standard solo play and the viewer.` を確認する。
2. ソロの Standard で曲を始め、左右に 52 × 32 × 700 mm の角柱が表示されることを確認する。刃元が標準セイバーの刃元とそろい、刃先が手の前方を向き、左右それぞれに設定したセイバーカラーに従う。成功ログの `ScriptSaber applied` で始まる行には、左右へ適用したメッシュ数とプレイヤー色（`#RRGGBB`）が出る。プレビューのプレイヤー色はゲームの「デフォルトカラーを上書き」が有効なときだけ選択スキームを使い、曲中は `ColorManager`・`InitColor`・`SiraUtil` / `SaberTrail`・`_saberLight` の色更新に追従する。
3. メニューへ戻り、別の曲を始める。ファイルはプレイ開始ごとに読み直される。ファイルが見つからない場合や記述エラー時は、標準セイバーでプレイできる。記述エラーの詳細はビューワーに表示する。

Mod は曲の開始時に部品ごとの静的メッシュを左右それぞれに生成し、左手はローカル X 軸で鏡映する。色と配置の反映は既存ゲームのセイバー情報を使う。ヒット判定、スコア、コントローラー追跡は Beat Saber が担当する。

## PC Mod の構成

`mod/ScriptSaber/` は単一の Mod DLL を作る。ルートの `Plugin` が共有資材を用意し、各機能を起動・停止する。

[版プロファイル](../mod/GameVersions.props) はゲーム版ごとに Unity 版、BSIPA・BSML の依存条件、[TestHarness の検査段階](test-harness.md#testharness-の構成)（`HarnessStage` に `full` または `smoke`）を定める。

- `Host/` はカタログとファイルの永続化を扱う。`Interop/` はランタイムと ABI の接続、`Unity/` と `Shaders/` は共有の描画資材を担う。
- `Sabers/` は曲中のセイバーと手持ちプレビューを担う。`Viewer/` はメニューと展示プレビューを担い、手持ちプレビューには `Sabers/` を利用する。
- `Host/`・`Interop/`・`Unity/` は両機能から利用でき、機能側への参照を持たない。
- `Game/` に Beat Saber の版ごとの差を閉じ込め、機能側は版を意識せずに利用する。製品のルート・`Host/`・`Interop/`・`Unity/`・`Sabers/`・`Viewer/` は `Game/` を参照でき、`Game/` からそれらへの参照は禁止する。

起動時に必要なゲームのメンバーとトレイルの時計を差し替えられることを確認する。対応外の版で確認に失敗した場合は、不足をまとめてログに出し、ネイティブ DLL の読み込み・パッチ適用・メニュー登録の前に Mod を無効にする。

製品の `Game/` には次の接点がある。

- `SaberMotion` は描画用の刃の根元・先端のワールド座標と移動履歴を返す。
- `SaberColorHooks` はモデル初期化時にプレイヤー色の設定、モデル初期化の順に完了を通知する。対応版では配色変更の完了も通知する。
- `HandheldAnchor` は手持ちプレビューをメニューのレーザーと同じ基準に合わせる。
- `HandheldTrail` は手持ち用の標準トレイルのひな型を取得し、読み込み中と取得不能を区別する。
- `PointerController` は現在レーザーと UI 入力を担当するコントローラーを返す。
- `MenuRegistration` はメニューボタンと Solo タブの登録時機と登録先を提供する。

製品と TestHarness の各プロジェクトでは、直下の `Game/` にある `.cs` を全版でコンパイルする。`Game/<接点名>/` には `<版>.cs` だけを置き、ファイル名にはその実装を確認した最古のゲーム版を書く。各接点では、対象版以下で数値として最大の版のファイルを 1 つコンパイルする。該当する実装がない場合や、接点内に規則外のファイルや下位フォルダーがある場合はビルドエラーになる。
