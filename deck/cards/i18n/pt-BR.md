---
title: "emon: PDF e imagens na entrada. HTML semântico na saída."
summary: "Conversão de documentos de código aberto"
tags: [i18n, "Português (Brasil)"]
slug: i18n/pt-br
---

# PDF e imagens na entrada. HTML semântico na saída.

*Esta tradução foi feita por máquina.* (OpenAI, 2026-10)

Feito para extração de dados. Ordem de leitura, títulos, tabelas com células mescladas, notas de rodapé e figuras — com a página, a posição e a confiança de cada nó.

**Local por natureza. Sem envio de arquivos. Licença MIT.**

- [Experimente no seu navegador](?c=demos/convert)
- [Instalar](?c=getting-started) (EN)

## O que a extração de texto simples oferece.

Uma linha de espaços não diz a que ano um número pertence. O HTML semântico diz.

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

## Preserve o significado da página.

- **Ordem de leitura recuperada.** As colunas se tornam uma ordem de leitura contínua. Os títulos formam a estrutura do documento.
- **Tabelas que continuam sendo tabelas.** Cabeçalhos mesclados, linhas sem bordas e tabelas que continuam em várias páginas. Células reais, sem depender de espaços alinhados.
- **Notas no lugar certo.** As notas de rodapé se vinculam às suas chamadas. Cabeçalhos e rodapés recorrentes ficam fora do corpo.
- **Imagens viram texto.** O Tesseract lê digitalizações e imagens. O emon combina OCR com a camada de texto existente.
- **Mais que palavras.** Figuras, legendas, selos e assinaturas se tornam nós distintos, com imagens opcionais.
- **Cada nó tem evidências.** Página, região, origem e confiança calibrada. Um registro documenta o que foi descartado.

## Os mesmos bytes em todo lugar.

Uma especificação kin, gerada em quatro linguagens. Cada integração produz uma saída idêntica byte a byte, e as verificações garantem isso.

Rust · Go · Java · C# · JavaScript / WASM · C · babashka · CLI

## Teste com seus próprios arquivos.

A demo roda no seu navegador com WebAssembly. Nada é enviado. [Abrir a demo no navegador](?c=demos/convert)

## Sua linguagem. O mesmo Model.

Comece com um PDF criado em formato digital. Adicione pdfium e Tesseract quando precisar de renderização de páginas e OCR.

| | | |
|---|---|---|
| [CLI](?c=cli) (EN) | `emon convert report.pdf -o report.html` | Baixe o arquivo para sua plataforma pelo GitHub Releases. |
| [Rust](?c=hosts/rust) (EN) | `cargo add emon@0.0.0-dev` | Edição Rust 2021. |
| [Go](?c=hosts/go) (EN) | `go get github.com/3sln/emon/go@v0.0.0-dev` | Sem dependências de terceiros em Go. |
| [Java](?c=hosts/java) (EN) | `com.3sln:emon:0.0.0-dev (Maven)` | JDK 22 ou mais recente. |
| [C#](?c=hosts/csharp) (EN) | `dotnet add package Emon --version 0.0.0-dev` | .NET 8 ou mais recente. |
| [JavaScript](?c=hosts/js) (EN) | `npm install @3sln/emon@0.0.0-dev` | Node 22 ou mais recente; tratamento de exceções de WebAssembly nos navegadores. |
| [Dart / Flutter](?c=hosts/dart) (EN) | `dart pub add emon_core:0.0.0-dev` | Dart 3.10+ / Flutter 3.38+ |
| [C](?c=hosts/c) (EN) | `cc example.c -Iinclude -Llib -lemon -o example` | Baixe o arquivo da biblioteca C pelo GitHub Releases. |
| [babashka](?c=hosts/pod) (EN) | `emon-pod` | Baixe o arquivo do emon-pod pelo GitHub Releases. |

[Baixar pelo GitHub Releases](https://github.com/3sln/emon/releases)

## Planejar. Atender. Converter.

Documento → planejar (O mecanismo solicita) → atender (pdfium · Tesseract) → Model → HTML · JSON

A conversão é uma função pura da entrada e das respostas. O mecanismo solicita intervalos de bytes, uma página renderizada ou uma leitura OCR; a integração atende a cada solicitação.

Registre essas respostas como uma transcrição e reproduza-as. O núcleo é uma especificação kin gerada em Rust, Go, Java e C#.

[Explore o Model](?c=model) (EN)

## Software livre. Para você criar a partir dele.

O emon tem licença MIT. Agradecemos ao pdfium pela renderização de páginas e ao Tesseract pelo OCR. Sem telemetria, cookies ou solicitações a terceiros.

[Ler a licença](https://github.com/3sln/emon/blob/main/LICENSE) · [Avisos de terceiros](https://github.com/3sln/emon/blob/main/THIRD_PARTY_NOTICES.md)
