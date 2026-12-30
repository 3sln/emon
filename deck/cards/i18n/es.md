---
title: "emon: PDF e imágenes de entrada. HTML semántico de salida."
summary: "Conversión de documentos de código abierto"
tags: [i18n, "Español"]
slug: i18n/es
---

# PDF e imágenes de entrada. HTML semántico de salida.

*Esta traducción se hizo con una máquina.* (OpenAI, 2026-10)

Diseñado para extraer datos. Orden de lectura, encabezados, tablas con celdas combinadas, notas al pie y figuras: con la página, la ubicación y la confianza de cada nodo.

**Local por diseño. Sin subir archivos. Licencia MIT.**

- [Pruébenlo en su navegador](?c=demos/convert)
- [Instalar](?c=getting-started) (EN)

## Lo que ofrece la extracción de texto plano.

Una fila de espacios no indica a qué año pertenece una cifra. El HTML semántico sí.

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

## Conserven el significado de la página.

- **Orden de lectura recuperado.** Las columnas se convierten en un orden de lectura continuo. Los encabezados forman el esquema del documento.
- **Tablas que siguen siendo tablas.** Encabezados combinados, filas sin líneas y tablas que continúan en varias páginas. Celdas reales, sin depender de espacios alineados.
- **Las notas en su lugar.** Las notas al pie se enlazan con sus llamadas. Los encabezados y pies de página repetidos quedan fuera del cuerpo.
- **Las imágenes se convierten en texto.** Tesseract lee escaneos e imágenes. emon combina OCR con la capa de texto existente.
- **Más que palabras.** Figuras, leyendas, sellos y firmas se convierten en nodos distintos, con imágenes opcionales.
- **Cada nodo tiene evidencia.** Página, región, origen y confianza calibrada. Un registro documenta lo que se descartó.

## Los mismos bytes en todas partes.

Una especificación kin, generada en cuatro lenguajes. Cada integración produce una salida idéntica byte por byte, y las verificaciones lo garantizan.

Rust · Go · Java · C# · JavaScript / WASM · C · babashka · CLI

## Pruébenlo con sus propios archivos.

La demo se ejecuta en su navegador con WebAssembly. No se sube nada. [Abrir la demo en el navegador](?c=demos/convert)

## Su lenguaje. El mismo Model.

Empiecen con un PDF creado en formato digital. Añadan pdfium y Tesseract cuando necesiten renderizado de páginas y OCR.

| | | |
|---|---|---|
| [CLI](?c=cli) (EN) | `emon convert report.pdf -o report.html` | Descarguen el archivo para su plataforma desde GitHub Releases. |
| [Rust](?c=hosts/rust) (EN) | `cargo add emon@0.0.0-dev` | Edición Rust 2021. |
| [Go](?c=hosts/go) (EN) | `go get github.com/3sln/emon/go@v0.0.0-dev` | Sin dependencias de terceros en Go. |
| [Java](?c=hosts/java) (EN) | `com.3sln:emon:0.0.0-dev (Maven)` | JDK 22 o posterior. |
| [C#](?c=hosts/csharp) (EN) | `dotnet add package Emon --version 0.0.0-dev` | .NET 8 o posterior. |
| [JavaScript](?c=hosts/js) (EN) | `npm install @3sln/emon@0.0.0-dev` | Node 22 o posterior; manejo de excepciones de WebAssembly en navegadores. |
| [Dart / Flutter](?c=hosts/dart) (EN) | `dart pub add emon_core:0.0.0-dev` | Dart 3.10+ / Flutter 3.38+ |
| [C](?c=hosts/c) (EN) | `cc example.c -Iinclude -Llib -lemon -o example` | Descarguen el archivo de la biblioteca C desde GitHub Releases. |
| [babashka](?c=hosts/pod) (EN) | `emon-pod` | Descarguen el archivo de emon-pod desde GitHub Releases. |

[Descargar de GitHub Releases](https://github.com/3sln/emon/releases)

## Planificar. Responder. Convertir.

Documento → planificar (El motor solicita) → responder (pdfium · Tesseract) → Model → HTML · JSON

La conversión es una función pura de la entrada y las respuestas. El motor solicita rangos de bytes, el renderizado de una página o una lectura OCR; la integración atiende cada solicitud.

Registren esas respuestas como una transcripción y reprodúzcanlas. El núcleo es una especificación kin generada en Rust, Go, Java y C#.

[Exploren el Model](?c=model) (EN)

## Software libre. Para que construyan sobre él.

emon tiene licencia MIT. Gracias a pdfium por el renderizado de páginas y a Tesseract por OCR. Sin telemetría, cookies ni solicitudes a terceros.

[Leer la licencia](https://github.com/3sln/emon/blob/main/LICENSE) · [Avisos de terceros](https://github.com/3sln/emon/blob/main/THIRD_PARTY_NOTICES.md)
