---
title: vmix-utility の使い方
description: vMix の準備と操作を助けるデスクトップアプリ、vmix-utility の手順書です。
---

vmix-utility は、vMix の接続管理、ショートカット URL の組み立て、Blank 入力の一括作成、Input と List の確認、マルチビューの配信をまとめたデスクトップアプリです。

このサイトでは、質問の多い Multiviewer のセットアップを中心に手順をまとめています。

## 前提

- vMix の HTTP API（8088）と TCP API（8099）を有効にしている
- vmix-utility の HTTP サーバーを有効にしている（既定 8089）
- 確認した組み合わせは vMix 30.0.0.25 Pro と vmix-utility 2.5.0

## ページ

- [Multiviewer](/multiviewer/) — マルチビューに本番・プレビューの枠、入力名、音声メーターを重ねる
- [マルチビュープリセット](/presets/) — 分割ごとのレイヤー座標
- [Stream Deck から操作する](/streamdeck/) — プラグインと、その代替

## 用語

| 用語 | 意味 |
| --- | --- |
| Blank 入力 | 背景が透明な Colour 入力。レイヤーを重ねる土台に使う |
| レイヤー | vMix の入力設定にあるレイヤー機能。番号が大きいほど手前に描かれる |
| Web Browser 入力 | vMix が URL を読み込んで映像として扱う入力 |
| Multiviewer | vmix-utility が配信する `/multiview` のページ |
| Shortcut | vMix の機能を URL で呼び出す仕組み |

## 入手

[GitHub Releases](https://github.com/MikanseiLaboratory/vmix-utility/releases/latest) から。Windows は `.msi`、macOS は `.dmg`、Linux は `.AppImage` です。
