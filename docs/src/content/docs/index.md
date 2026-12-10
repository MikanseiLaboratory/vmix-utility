---
title: vmix-utility の使い方
description: vMix の準備と操作を助けるデスクトップアプリ、vmix-utility の手順書です。
---

vmix-utility は、vMix の接続管理や Shortcut URL の組み立てを行うデスクトップアプリです。Blank 入力の一括作成、Input と List の確認、Multiviewer の配信にも対応しています。

このサイトでは、質問の多い Multiviewer のセットアップを中心に手順をまとめています。

## 前提

- vMix の HTTP API（8088）と TCP API（8099）を有効にしておきます。
- vmix-utility の HTTP サーバーを有効にしておきます（既定 8089）。
- 確認した組み合わせは、vMix 30.0.0.25 Pro と vmix-utility 2.5.0 です。

## ページ

- [Multiviewer](/multiviewer/) — マルチビューに本番・プレビューの枠、入力名、音声メーターを重ねる手順
- [マルチビュープリセット](/presets/) — 分割ごとのレイヤー座標
- [Stream Deck から操作する](/streamdeck/) — 専用プラグインとその代替手段

## 用語

| 用語 | 意味 |
| --- | --- |
| Blank 入力 | 背景が透明な Colour 入力です。レイヤーを重ねる土台に使います。 |
| レイヤー | vMix の入力設定にあるレイヤー機能です。番号が大きいほど手前に描かれます。 |
| Web Browser 入力 | vMix が URL を読み込んで映像として扱う入力です。 |
| Multiviewer | vmix-utility が配信する `/multiview` のページです。 |
| Shortcut | vMix の機能を URL で呼び出す仕組みです。 |

## 入手

[GitHub Releases](https://github.com/MikanseiLaboratory/vmix-utility/releases/latest) から入手できます。Windows は `.msi`、macOS は `.dmg`、Linux は `.AppImage` です。
