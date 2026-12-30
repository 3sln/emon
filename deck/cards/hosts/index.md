---
title: Hosts
summary: One emon, every language. Pick a host and see how it opens, converts, and connects pdfium and OCR.
tags: [hosts, overview]
slug: hosts
---

# Hosts

The emon core is one kin specification generated into Rust, Go, Java and C#. The browser (WebAssembly), the C library, the babashka pod and the CLI are the Rust build, and Dart is a pure-Dart API over the C library. Replaying the same input and recorded responses gives identical bytes across hosts.

| Host | Install | Requirement | Card |
|---|---|---|---|
| CLI | archive from [GitHub Releases](https://github.com/3sln/emon/releases) | pdfium and Tesseract bundled | [Command line](?c=cli) |
| Rust | `cargo add emon@0.0.0-dev` | Rust 2021 edition | [Rust](?c=hosts/rust) |
| Go | `go get github.com/3sln/emon/go@v0.0.0-dev` | no third-party Go dependencies; cgo for pdfium and OCR adapters | [Go](?c=hosts/go) |
| Java | Maven `com.3sln:emon:0.0.0-dev` | JDK 22 or newer | [Java](?c=hosts/java) |
| C# | `dotnet add package Emon --version 0.0.0-dev` | .NET 8 or newer | [C#](?c=hosts/csharp) |
| JavaScript | `npm install @3sln/emon@0.0.0-dev` | Node 22+; WebAssembly exception handling in browsers | [JavaScript](?c=hosts/js) |
| Dart and Flutter | `emon_core`, `emon`, `emon_flutter` | Dart 3.10 / Flutter 3.38 or newer | [Dart](?c=hosts/dart) |
| C | `emon-c-<version>-<triple>.tar.gz` from Releases | pdfium and Tesseract bundled | [C](?c=hosts/c) |
| babashka | `emon-pod-<version>-<triple>.tar.gz` from Releases | pdfium and Tesseract bundled | [babashka pod](?c=hosts/pod) |

Every host takes the same [options](?c=options), returns the same [Model](?c=model), and reports failures under the same stable error names. A born-digital PDF needs only the package; scans, images and figure assets need a renderer (pdfium) and an [OCR engine](?c=ocr), which the library hosts take as ports and the CLI, C library and pod bundle.

Quickstarts for all of them are on one card: [Getting started](?c=getting-started). The full API index of each host is in [docs/hosts/](https://github.com/3sln/emon/tree/main/docs/hosts).
