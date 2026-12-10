---
title: Shortcut Generator
description: vMixのShortcut URLを組み立てて確認する画面です。
draft: true
sidebar:
  order: 3
---

![Shortcut Generatorの画面](/images/guide-shortcut-generator.png)

## この画面でできること

vMixのAPIを呼び出すShortcut URLを組み立てる画面です。接続先のvMixとFunction名、クエリパラメータを指定すると、指定した機能を実行するURLとScriptを生成します。 TRYボタンからの直接実行にも対応しています。

:::caution
StreamDeckからvMixを制御する場合、[vMix Remoteプラグイン](/streamdeck/)を推奨しています。
:::

## 操作項目

| 項目 | 説明 |
| --- | --- |
| `vMixの接続を選択` | 対象となるvMixの接続先を選びます。 |
| `Inputの種別で絞り込み` | 一覧に表示する入力を種別で絞り込みます。 |
| `Function名` | 呼び出すFunctionを入力するか、右の候補から選びます。 |
| `クエリパラメータ`（`Key` / `Value` / `+ 追加`） | URLに付与するパラメータを追加します。 |
| `クエリを適用` | クエリパラメータを適用します。 |
| コピーアイコン | 生成されたShortcut URLをコピーします。 |
| `TRY!` | 生成されたURLを実行します。 |
