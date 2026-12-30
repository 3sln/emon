---
title: "emon: 输入 PDF 和图像。 输出语义化 HTML。"
summary: "开源文档转换"
tags: [i18n, "简体中文"]
slug: i18n/zh-hans
---

# 输入 PDF 和图像。 输出语义化 HTML。

*此翻译由机器生成。* (OpenAI, 2026-10)

为抓取而生。提取阅读顺序、标题、含合并单元格的表格、脚注和插图，并为每个节点保留页码、位置和置信度。

**本地处理，无需上传，MIT 许可。**

- [在浏览器中试用](?c=demos/convert)
- [安装](?c=getting-started) (EN)

## 纯文本提取能给你的结果。

一串空格无法说明数字属于哪一年，语义化 HTML 可以。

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

## 保留页面的含义。

- **还原阅读顺序。** 将分栏还原为连续的阅读顺序，将标题组织成文档大纲。
- **让表格依然是表格。** 跨列的表头、无框线的行、跨页的表格。输出真正的单元格，而非用空格对齐。
- **让注释放在正确的位置。** 脚注与其标记相互关联，页眉页脚与正文分离。
- **让图像变成文字。** Tesseract 识别扫描件和图像，emon 将 OCR 结果与现有文本层融合。
- **不止于文字。** 将插图、题注、印章和签名提取为独立节点，并可按需附带图像资源。
- **每个节点都有依据。** 保留页码、区域、来源和经过校准的置信度，并用记录簿记下被丢弃的内容。

## 各处输出，逐字节一致。

一份 kin 规范，生成四种语言的实现。所有宿主均输出逐字节一致的结果，并由检查关卡持续验证。

Rust · Go · Java · C# · JavaScript / WASM · C · babashka · CLI

## 用你自己的文件试试。

演示通过 WebAssembly 在浏览器内运行，不上传任何内容。 [打开浏览器演示](?c=demos/convert)

## 你的语言，相同的 Model。

从原生数字 PDF 开始，需要页面渲染和 OCR 时再添加 pdfium 与 Tesseract。

| | | |
|---|---|---|
| [CLI](?c=cli) (EN) | `emon convert report.pdf -o report.html` | 从 GitHub Releases 下载适用于你的平台的归档文件。 |
| [Rust](?c=hosts/rust) (EN) | `cargo add emon@0.0.0-dev` | Rust 2021 版本。 |
| [Go](?c=hosts/go) (EN) | `go get github.com/3sln/emon/go@v0.0.0-dev` | 无第三方 Go 依赖。 |
| [Java](?c=hosts/java) (EN) | `com.3sln:emon:0.0.0-dev (Maven)` | JDK 22 或更新版本。 |
| [C#](?c=hosts/csharp) (EN) | `dotnet add package Emon --version 0.0.0-dev` | .NET 8 或更新版本。 |
| [JavaScript](?c=hosts/js) (EN) | `npm install @3sln/emon@0.0.0-dev` | Node 22 或更新版本；浏览器需支持 WebAssembly 异常处理。 |
| [Dart / Flutter](?c=hosts/dart) (EN) | `dart pub add emon_core:0.0.0-dev` | Dart 3.10+ / Flutter 3.38+ |
| [C](?c=hosts/c) (EN) | `cc example.c -Iinclude -Llib -lemon -o example` | 从 GitHub Releases 下载 C 库归档文件。 |
| [babashka](?c=hosts/pod) (EN) | `emon-pod` | 从 GitHub Releases 下载 emon-pod 归档文件。 |

[从 GitHub Releases 下载](https://github.com/3sln/emon/releases)

## 规划、响应、转换。

文档 → 规划 (引擎提出请求) → 响应 (pdfium · Tesseract) → Model → HTML · JSON

转换是输入及应答的纯函数。引擎请求字节范围、页面渲染或 OCR 识别，由宿主逐一满足。

将应答记录为可重放的转录。核心是一份 kin 规范，可生成 Rust、Go、Java 和 C# 实现。

[了解 Model](?c=model) (EN)

## 自由软件，任你构建。

emon 采用 MIT 许可证。感谢 pdfium 提供页面渲染、Tesseract 提供 OCR。无遥测、无 Cookie、无第三方请求。

[阅读许可证](https://github.com/3sln/emon/blob/main/LICENSE) · [第三方声明](https://github.com/3sln/emon/blob/main/THIRD_PARTY_NOTICES.md)
