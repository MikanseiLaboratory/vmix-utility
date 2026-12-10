---
title: Stream Deck から操作する
description: vmix-utility の機能を Stream Deck から呼ぶときの選び方。推奨は専用プラグインです。
---

vMix の操作を Stream Deck に割り当てる方法は3つあります。迷ったら専用プラグインを使ってください。押した結果がキーに返るため、現場での取り違えが減ります。

## 推奨: vMix Remote for Stream Deck

vMix の入力とミックスを一覧から選んでキーに割り当てるプラグインです。vMix 側に Shortcut を登録する必要がなく、キーの表示も vMix の状態に追従します。複数の vMix を登録して切り替えられます。

| 項目 | 要件 |
| --- | --- |
| 配布 | [GitHub Releases](https://github.com/MikanseiLaboratory/streamdeck-studiocoast-vmix/releases/latest) の `.streamDeckPlugin` |
| Stream Deck | 7.1 以降 |
| vMix | 22 以降。設定 → Web Controller → TCP API を有効化（8099） |
| OS | Windows 10 / 11（64bit）、macOS 13 以降 |

最初のキーを置くと `127.0.0.1:8099` が候補に表示されます。別 PC の vMix は IP アドレスで追加してください。接続できないときはキーが Connecting のままになります。原因はインスタンスのカードに表示され、`%APPDATA%\Elgato\StreamDeck\logs\dev.mikanseilaboratory.vmix.log` にも出力されます。

## 代替1: Website アクション

Stream Deck 標準の Website アクションに、vMix の Shortcut URL を貼り付ける方法です。URL は vmix-utility の Shortcut Generator で組み立てられます。

決まった1つの動作を1つのキーに割り当てるだけなら、これで十分です。押した結果はキーに返らず、長押しやダブルクリックは設定できません。URL を開くのは Stream Deck が動いている PC のブラウザです。vMix が別 PC にある場合は、Stream Deck 側の PC から到達できるアドレスを入力してください。

## 代替2: Advanced HTTP プラグイン

HTTP リクエストを送信するプラグインから、vMix の API を直接呼び出す方法です。

```text
http://192.168.3.10:8088/api/?Function=Cut
http://192.168.3.10:8088/api/?Function=OverlayInput1&Input=3
http://192.168.3.10:8088/api/?Function=StartRecording
```

1つのキーで複数のリクエストを送りたいときや、既存の Shortcut を流用したいときに向いています。状態の取得は自分で組む必要があります。

## どれを使うか

| やりたいこと | 選ぶもの |
| --- | --- |
| 入力の切り替えや、録画・配信の開始・停止をキーに割り当てたい | 専用プラグイン |
| いま本番に出ている入力をキーの表示で確認したい | 専用プラグイン |
| 本番系と予備系の vMix を切り替えたい | 専用プラグイン |
| 決まった URL を開くだけで済ませたい | Website アクション |
| 専用プラグインにない API を呼び出したい、複数のリクエストをまとめたい | Advanced HTTP プラグイン |

## ポート

| ポート | 用途 | 有効にする場所 |
| --- | --- | --- |
| 8088 | vMix の HTTP API | vMix の設定 → Web Controller |
| 8099 | vMix の TCP API（専用プラグインが使用） | vMix の設定 → Web Controller |
| 8089 | vmix-utility の HTTP サーバー（Multiviewer の配信） | vmix-utility の設定 → HTTPサーバー |

Multiviewer の配信と Blank 入力の一括作成は vmix-utility 本体の機能です。アプリが動いていないと HTTP サーバーも動作しないため、イベント中は常駐させてください。

:::caution
いずれの API にも認証がありません。不特定の端末がつながるネットワークでは、操作系のポートを外部に出さないでください。
:::
