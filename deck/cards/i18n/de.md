---
title: "emon: PDF und Bilder hinein. Semantisches HTML heraus."
summary: "Dokumentkonvertierung als Open Source"
tags: [i18n, "Deutsch"]
slug: i18n/de
---

# PDF und Bilder hinein. Semantisches HTML heraus.

*Diese Übersetzung wurde maschinell erstellt.* (OpenAI, 2026-10)

Für die Datenextraktion entwickelt. Lesereihenfolge, Überschriften, Tabellen mit verbundenen Zellen, Fußnoten und Abbildungen — mit Seite, Position und Konfidenz jedes Knotens.

**Von Grund auf lokal. Keine Uploads. MIT-Lizenz.**

- [Im Browser ausprobieren](?c=demos/convert)
- [Installieren](?c=getting-started) (EN)

## Was reine Textextraktion liefert.

Eine Reihe von Leerzeichen zeigt nicht, zu welchem Jahr eine Zahl gehört. Semantisches HTML schon.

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

## Die Bedeutung der Seite erhalten.

- **Lesereihenfolge wiederhergestellt.** Spalten werden zu einer durchgehenden Lesereihenfolge. Überschriften ergeben eine Dokumentgliederung.
- **Tabellen bleiben Tabellen.** Verbundene Kopfzellen, Zeilen ohne Linien und Tabellen über mehrere Seiten. Echte Zellen statt ausgerichteter Leerzeichen.
- **Notizen am richtigen Ort.** Fußnoten verweisen auf ihre Verweiszeichen. Wiederkehrende Kopf- und Fußzeilen bleiben außerhalb des Haupttexts.
- **Bilder werden zu Text.** Tesseract liest Scans und Bilder. emon verbindet OCR mit der vorhandenen Textebene.
- **Mehr als Wörter.** Abbildungen, Beschriftungen, Siegel und Unterschriften werden zu eigenen Knoten, auf Wunsch mit Bilddateien.
- **Jeder Knoten ist belegt.** Seite, Bereich, Quelle und kalibrierte Konfidenz. Ein Protokoll hält fest, was verworfen wurde.

## Überall dieselben Bytes.

Eine kin-Spezifikation, in vier Sprachen generiert. Jeder Host liefert bytegleiche Ausgaben; die Prüfungen stellen das sicher.

Rust · Go · Java · C# · JavaScript / WASM · C · babashka · CLI

## Mit Ihren eigenen Dateien ausprobieren.

Die Demo läuft mit WebAssembly in Ihrem Browser. Nichts wird hochgeladen. [Browser-Demo öffnen](?c=demos/convert)

## Ihre Sprache. Dasselbe Model.

Beginnen Sie mit einem digital erstellten PDF. Ergänzen Sie pdfium und Tesseract, wenn Sie Seitendarstellung und OCR benötigen.

| | | |
|---|---|---|
| [CLI](?c=cli) (EN) | `emon convert report.pdf -o report.html` | Laden Sie das Archiv für Ihre Plattform von GitHub Releases herunter. |
| [Rust](?c=hosts/rust) (EN) | `cargo add emon@0.0.0-dev` | Rust-Edition 2021. |
| [Go](?c=hosts/go) (EN) | `go get github.com/3sln/emon/go@v0.0.0-dev` | Keine Go-Abhängigkeiten von Drittanbietern. |
| [Java](?c=hosts/java) (EN) | `com.3sln:emon:0.0.0-dev (Maven)` | JDK 22 oder neuer. |
| [C#](?c=hosts/csharp) (EN) | `dotnet add package Emon --version 0.0.0-dev` | .NET 8 oder neuer. |
| [JavaScript](?c=hosts/js) (EN) | `npm install @3sln/emon@0.0.0-dev` | Node 22 oder neuer; WebAssembly-Ausnahmebehandlung im Browser. |
| [Dart / Flutter](?c=hosts/dart) (EN) | `dart pub add emon_core:0.0.0-dev` | Dart 3.10+ / Flutter 3.38+ |
| [C](?c=hosts/c) (EN) | `cc example.c -Iinclude -Llib -lemon -o example` | Laden Sie das Archiv der C-Bibliothek von GitHub Releases herunter. |
| [babashka](?c=hosts/pod) (EN) | `emon-pod` | Laden Sie das emon-pod-Archiv von GitHub Releases herunter. |

[Von GitHub Releases herunterladen](https://github.com/3sln/emon/releases)

## Planen. Beantworten. Konvertieren.

Dokument → planen (Die Engine fragt an) → beantworten (pdfium · Tesseract) → Model → HTML · JSON

Die Konvertierung ist eine reine Funktion der Eingabe und der Antworten. Die Engine fordert Bytebereiche, eine gerenderte Seite oder ein OCR-Ergebnis an; der Host beantwortet jede Anfrage.

Zeichnen Sie diese Antworten als Transkript auf und spielen Sie sie erneut ab. Der Kern ist eine kin-Spezifikation, generiert in Rust, Go, Java und C#.

[Model erkunden](?c=model) (EN)

## Freie Software. Zum Weiterentwickeln.

emon steht unter der MIT-Lizenz. Dank an pdfium für die Seitendarstellung und Tesseract für OCR. Keine Telemetrie, keine Cookies, keine Anfragen an Dritte.

[Lizenz lesen](https://github.com/3sln/emon/blob/main/LICENSE) · [Hinweise zu Drittanbietern](https://github.com/3sln/emon/blob/main/THIRD_PARTY_NOTICES.md)
