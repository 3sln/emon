---
title: "emon: PDF와 이미지를 넣으면. 시맨틱 HTML이 나옵니다."
summary: "오픈 소스 문서 변환"
tags: [i18n, "한국어"]
slug: i18n/ko
---

# PDF와 이미지를 넣으면. 시맨틱 HTML이 나옵니다.

*이 번역은 기계 번역입니다.* (OpenAI, 2026-10)

스크래핑을 위해 만들었습니다. 읽기 순서, 제목, 병합 셀이 있는 표, 각주, 그림과 함께 모든 노드의 페이지, 위치, 신뢰도를 제공합니다.

**로컬에서 처리합니다. 업로드가 없습니다. MIT 라이선스입니다.**

- [브라우저에서 사용해 보기](?c=demos/convert)
- [설치](?c=getting-started) (EN)

## 일반 텍스트 추출로 얻는 결과.

공백만으로는 숫자가 어느 연도에 속하는지 알 수 없습니다. 시맨틱 HTML은 알려줍니다.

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

## 페이지의 의미를 그대로 보존하세요.

- **읽기 순서를 복원합니다.** 여러 단을 연속된 읽기 순서로 복원하고 제목으로 문서 개요를 구성합니다.
- **표를 표답게 유지합니다.** 열을 가로지르는 머리글, 선 없는 행, 페이지를 넘는 표. 공백으로 정렬하는 대신 실제 셀로 출력합니다.
- **주석을 제자리에.** 각주를 해당 참조 기호에 연결합니다. 반복되는 머리글과 바닥글은 본문과 분리합니다.
- **이미지를 텍스트로.** Tesseract가 스캔과 이미지를 읽습니다. emon은 OCR 결과와 기존 텍스트 레이어를 병합합니다.
- **단어 그 이상의 구조.** 그림, 캡션, 인장, 서명을 개별 노드로 추출하며 이미지 자산을 선택적으로 포함할 수 있습니다.
- **모든 노드에는 근거가 있습니다.** 페이지, 영역, 출처, 보정된 신뢰도를 제공합니다. 제외한 내용은 원장에 기록합니다.

## 어디서나 동일한 바이트.

하나의 kin 명세에서 네 언어의 코드를 생성합니다. 모든 호스트가 바이트 단위로 동일한 결과를 출력하며 검증 게이트가 이를 확인합니다.

Rust · Go · Java · C# · JavaScript / WASM · C · babashka · CLI

## 직접 만든 파일로 확인해 보세요.

데모는 WebAssembly로 브라우저에서 실행됩니다. 아무것도 업로드하지 않습니다. [브라우저 데모 열기](?c=demos/convert)

## 여러분의 언어로. 동일한 Model.

디지털 원본 PDF로 시작하세요. 페이지 렌더링과 OCR이 필요하면 pdfium과 Tesseract를 추가하세요.

| | | |
|---|---|---|
| [CLI](?c=cli) (EN) | `emon convert report.pdf -o report.html` | GitHub Releases에서 사용하는 플랫폼용 아카이브를 다운로드하세요. |
| [Rust](?c=hosts/rust) (EN) | `cargo add emon@0.0.0-dev` | Rust 2021 에디션. |
| [Go](?c=hosts/go) (EN) | `go get github.com/3sln/emon/go@v0.0.0-dev` | 타사 Go 의존성이 없습니다. |
| [Java](?c=hosts/java) (EN) | `com.3sln:emon:0.0.0-dev (Maven)` | JDK 22 이상. |
| [C#](?c=hosts/csharp) (EN) | `dotnet add package Emon --version 0.0.0-dev` | .NET 8 이상. |
| [JavaScript](?c=hosts/js) (EN) | `npm install @3sln/emon@0.0.0-dev` | Node 22 이상. 브라우저에서는 WebAssembly 예외 처리가 필요합니다. |
| [Dart / Flutter](?c=hosts/dart) (EN) | `dart pub add emon_core:0.0.0-dev` | Dart 3.10+ / Flutter 3.38+ |
| [C](?c=hosts/c) (EN) | `cc example.c -Iinclude -Llib -lemon -o example` | GitHub Releases에서 C 라이브러리 아카이브를 다운로드하세요. |
| [babashka](?c=hosts/pod) (EN) | `emon-pod` | GitHub Releases에서 emon-pod 아카이브를 다운로드하세요. |

[GitHub Releases에서 다운로드](https://github.com/3sln/emon/releases)

## 계획하고, 처리하고, 변환합니다.

문서 → 계획 (엔진이 요청) → 요청 처리 (pdfium · Tesseract) → Model → HTML · JSON

변환은 입력과 응답으로 결정되는 순수 함수입니다. 엔진이 바이트 범위, 페이지 렌더링 또는 OCR 인식을 요청하면 호스트가 각 요청을 처리합니다.

응답을 기록하여 재생할 수 있습니다. 코어는 하나의 kin 명세이며 Rust, Go, Java, C#으로 생성됩니다.

[Model 살펴보기](?c=model) (EN)

## 자유 소프트웨어. 여러분의 도구를 만드는 토대.

emon은 MIT 라이선스로 제공됩니다. 페이지 렌더링을 제공하는 pdfium과 OCR을 제공하는 Tesseract에 감사드립니다. 원격 측정, 쿠키, 타사 요청이 없습니다.

[라이선스 읽기](https://github.com/3sln/emon/blob/main/LICENSE) · [타사 고지](https://github.com/3sln/emon/blob/main/THIRD_PARTY_NOTICES.md)
