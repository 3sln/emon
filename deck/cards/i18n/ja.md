---
title: "emon: PDF と画像を入力。 意味構造のある HTML を出力。"
summary: "オープンソースの文書変換"
tags: [i18n, "日本語"]
slug: i18n/ja
---

# PDF と画像を入力。 意味構造のある HTML を出力。

*この翻訳は機械翻訳です。* (OpenAI, 2026-10)

スクレイピングのために。読む順序、見出し、結合セルを持つ表、脚注、図を抽出し、すべてのノードにページ、位置、信頼度を付与します。

**ローカルで完結。アップロード不要。MIT ライセンス。**

- [ブラウザーで試す](?c=demos/convert)
- [インストール](?c=getting-started) (EN)

## プレーンテキスト抽出で得られるもの。

空白の並びだけでは、数値がどの年に属するかはわかりません。意味構造のある HTML なら伝えられます。

`pdftotext -layout`:

```text
Product         2024             2025
           Units  Revenue   Units  Revenue
Alpha      1000   $20,000   1100   $23,000
Beta       1120   $21,311   1190   $24,197
```

emon:

```html
<thead>
  <tr>
    <th rowspan="2">Product</th>
    <th colspan="2">2024</th>
    <th colspan="2">2025</th>
  </tr>
</thead>
```

## ページの意味を、そのままに。

- **読む順序を、復元。** 段組みから連続した読む順序を復元。見出しから文書のアウトラインを生成します。
- **表を、表のままに。** 複数列にまたがる見出し、罫線のない行、ページをまたぐ表。空白で位置を合わせるのではなく、本当のセルを出力します。
- **注記を、あるべき場所に。** 脚注を参照記号に結び付けます。各ページに繰り返されるヘッダーとフッターは本文から分離します。
- **画像から文字へ。** Tesseract がスキャンと画像を読み取ります。emon は OCR の結果と既存のテキスト層を統合します。
- **文字だけでは伝わらない構造も。** 図、キャプション、印章、署名を独立したノードとして抽出。画像アセットも任意で出力できます。
- **すべてのノードに根拠を。** ページ、領域、情報源、較正済みの信頼度。除外した内容も台帳に記録します。

## どこでも、同じバイト列。

1 つの kin 仕様から 4 言語のコードを生成します。どのホストでも出力はバイト単位で一致し、検証ゲートがその一致を保証します。

Rust · Go · Java · C# · JavaScript / WASM · C · babashka · CLI

## ご自身のファイルで、お試しください。

デモは WebAssembly によりブラウザー内で動作します。何もアップロードされません。 [ブラウザーデモを開く](?c=demos/convert)

## 好きな言語で。同じ Model を。

まずはデジタル生成の PDF から。ページ描画や OCR が必要になったら、pdfium と Tesseract を追加できます。

| | | |
|---|---|---|
| [CLI](?c=cli) (EN) | `emon convert report.pdf -o report.html` | お使いのプラットフォーム用のアーカイブを GitHub Releases からダウンロードしてください。 |
| [Rust](?c=hosts/rust) (EN) | `cargo add emon@0.0.0-dev` | Rust 2021 エディション。 |
| [Go](?c=hosts/go) (EN) | `go get github.com/3sln/emon/go@v0.0.0-dev` | Go のサードパーティ依存関係はありません。 |
| [Java](?c=hosts/java) (EN) | `com.3sln:emon:0.0.0-dev (Maven)` | JDK 22 以降。 |
| [C#](?c=hosts/csharp) (EN) | `dotnet add package Emon --version 0.0.0-dev` | .NET 8 以降。 |
| [JavaScript](?c=hosts/js) (EN) | `npm install @3sln/emon@0.0.0-dev` | Node 22 以降。ブラウザーでは WebAssembly の例外処理への対応が必要です。 |
| [Dart / Flutter](?c=hosts/dart) (EN) | `dart pub add emon_core:0.0.0-dev` | Dart 3.10+ / Flutter 3.38+ |
| [C](?c=hosts/c) (EN) | `cc example.c -Iinclude -Llib -lemon -o example` | C ライブラリーのアーカイブを GitHub Releases からダウンロードしてください。 |
| [babashka](?c=hosts/pod) (EN) | `emon-pod` | emon-pod のアーカイブを GitHub Releases からダウンロードしてください。 |

[GitHub Releases からダウンロード](https://github.com/3sln/emon/releases)

## 計画。応答。変換。

文書 → 計画 (エンジンが要求) → 応答 (pdfium · Tesseract) → Model → HTML · JSON

変換は、入力と応答だけで決まる純粋関数です。エンジンがバイト範囲、ページ描画、OCR の読み取りを要求し、ホストが各要求に応答します。

応答をトランスクリプトとして記録し、再生できます。コアは 1 つの kin 仕様で、Rust、Go、Java、C# に生成されます。

[Model を詳しく見る](?c=model) (EN)

## 自由なソフトウェア。あなたの開発の土台に。

emon は MIT ライセンスです。ページ描画を担う pdfium と OCR を担う Tesseract に感謝します。テレメトリー、Cookie、サードパーティへのリクエストはありません。

[ライセンスを読む](https://github.com/3sln/emon/blob/main/LICENSE) · [サードパーティのライセンス表記](https://github.com/3sln/emon/blob/main/THIRD_PARTY_NOTICES.md)
