# ScriptSaber

**セイバーはテキスト一本。仕様は公開。実装はオープンソース。制作方法は自由。**

ScriptSaber は、Beat Saber のカスタムセイバーを **自己完結した単一のプレーンテキストファイル** として記述・配布・利用するための、オープンな記述言語と PC 版 Beat Saber 向け Mod を開発するプロジェクトです。

> **Status: 構想・設計フェーズ（Draft）**
> 現在はプロジェクト構想の整理および仕様設計の段階です。言語仕様・拡張子・ライセンス等は今後確定していきます。

## 特徴

- **単一テキストで完結**：3D モデル、画像、AssetBundle、DLL などのバイナリや外部参照を一切含めず、ソーステキストそのものを最終配布形式とします。
- **Unity / Blender 不要**：セイバーの制作にも利用にも、専用制作キットや 3D モデラーを要求しません。テキストエディター、AI、任意のツールで自由に制作できます。
- **宣言的な独自 DSL ＋ SVG パス**：OpenSCAD 風の宣言的構文と 2D 輪郭用の SVG Path 記法を取り入れ、基本形状やプロファイル生成（回転体・押し出し・スイープ・ロフト）で安全かつ軽量にメッシュを生成します。
- **Pure C# による処理系と長期保守性**：言語の解釈と形状生成エンジンを Unity 非依存の Pure C# で完結させ、自動テストと Git / AI による継続保守を前提とした構造を目指します。
- **ゲームプレイへの非干渉**：外観の変更のみを目的とし、当たり判定やスコア計算などのゲームプレイロジックは変更しません。

## 記述イメージ（仮）

以下は開発中の構想イメージであり、確定した文法ではありません。

```text
saber "Crystal" version 1.0 {
    author = "Example"
    license = "CC-BY-4.0"

    param bladeRadius = 8mm
    param ringCount = 5

    material light {
        color = player.color
        emission = 1.5
    }

    material metal {
        color = #B8C0D0
        metallic = 0.9
        roughness = 0.25
    }

    part blade {
        prism sides=6 radius=bladeRadius length=1m
        material = light
    }

    part handle {
        cylinder radius=14mm length=180mm
        material = metal
    }

    part rings {
        repeat ringCount step=30mm {
            ring radius=15mm thickness=2mm
            material = metal
        }
    }

    trail {
        duration = 120ms
        opacity = 0.35
        color = player.color
        fade = exponential
    }
}
```

## ドキュメント

- [PC 版 Mod で角柱の色と発光を指定する](docs/pc-mod.md#角柱の色と発光) · [動作する DSL サンプル](examples/green-prism.scriptsaber)
- [刃と柄に個別の形状・材質を指定する](docs/pc-mod.md#刃と柄を組み合わせる) · [2 部品の DSL サンプル](examples/blade-and-handle.scriptsaber)
- [Etched Saber の先細りの刃を作る](docs/pc-mod.md#輪郭を押し出して先細りの刃を作る) · [動作する刃の作例](examples/etched-blade.scriptsaber)
- [Etched Saber の部品を組み合わせる](docs/pc-mod.md#名前付きの部品を組み合わせる) · [動作する静的な作例](examples/etched-saber-static.scriptsaber)
- [Etched Saber のリブの色を左右の速度で変える](docs/pc-mod.md#左右の速度でリブの色を更新する) · [動作する速度連動の作例](examples/etched-saber-motion.scriptsaber)
- [Etched Saber の模様と MatCap を組み合わせる](docs/pc-mod.md#模様と-matcap-を組み合わせる) · [動作する全体作例](examples/design/etched-saber.scriptsaber)
- [プロジェクト構想書 (`docs/concept.md`)](docs/concept.md) — 背景、確定要件、アーキテクチャ、設計思想、ロードマップの詳細

## 今後の予定

1. **PoC**：PC 版 Beat Saber で、Pure C# で生成した単純なメッシュをセイバーとして表示する。
2. **最小言語仕様の策定と実装**：単一テキストの読み込み、構文検証、基本形状、材質、左右カラーの実装。
3. **初期実用版**：トレイル、エラー復帰、安全性・性能上限、仕様書、再現可能なビルド環境の整備。
4. **表現力の拡張**：SVG パスによるプロファイル生成、反復、プロシージャル模様等の追加。

## ライセンス

未決定（MIT または Apache-2.0 を候補として検討中）。
