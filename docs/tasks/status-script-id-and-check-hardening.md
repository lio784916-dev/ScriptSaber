---
phase: now
---

# T151: `tools/Status.ps1` の次発番導出と `-Check` 検証の堅牢化

## 目的

タスク管理の SSoT 導出ツールである [Status.ps1](../../tools/Status.ps1) について、Git 履歴からの次発番誤検出・未コミット新規タスクとの衝突・`-Check` の取りこぼしを塞ぐ。

## 背景と現状の事実

- [Status.ps1](../../tools/Status.ps1) の次発番導出は `git log -p --unified=0 -- docs/tasks` の任意の `^[+-]#\s+T(\d+):` 行に一致するため、タスク本文中の例示やコードフェンス内の記述で次発番が恒久的に跳ぶ恐れがある。
- フロントマター欠落・未終了の未コミット新規タスクファイルは `Parse-TaskFile` で一覧から除外され最大値計算にも入らないため、ローカル作業中に次発番がそのファイルの見出し ID と衝突し得る。また通常表示で `Task Issues` が `Next ID` より下に出るため見落としやすい。
- `-Check` のファイル列挙は `docs/tasks` 直下の通常ファイルのみで、サブディレクトリや隠しファイルの `.md` を検出しない。ID 形式検査も `T(\d+)` のみで `T0` / `T1` / `T001` を許容し、`order` の負数・重複も検査していない。
- [ci.yml](../../.github/workflows/ci.yml) は既定の shallow clone であり、`-Check` も Git 履歴を読む前に終了するため、完了済み（削除済み）タスク ID の誤再利用は CI では検出できない。

## やること・受け入れ条件

- [ ] [Status.ps1](../../tools/Status.ps1) の次発番導出で、コードフェンス内や本文中の例示に引っ張られにくい方法へ改める（あわせてフロントマター不備の未コミットファイルにある見出し ID も最大値計算または警告で衝突を防げるようにする）
- [ ] `-Check` で `docs/tasks` 配下のサブディレクトリ／隠し `.md` の混入を検出できるようにし、ID 形式（例：`T01` 以上の正整数・ゼロ埋め規約）や `order` 検証の要否を [タスク運用](../tasks/README.md) の契約と揃える
- [ ] 完了済みタスク ID の再利用を CI でも検査するか（`fetch-depth` や開いているタスク自身の履歴との区別コストを含む）の採否を決め、導入する場合は `-Check` と [ci.yml](../../.github/workflows/ci.yml) を更新する
- [ ] `./tools/Status.ps1`・`./tools/Status.ps1 -Check`・`./tools/Status.ps1 -Json` および文書リンク検査を通す
