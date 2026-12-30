---
title: "emon: Des PDF et des images en entrée. Du HTML sémantique en sortie."
summary: "Conversion de documents en code ouvert"
tags: [i18n, "Français"]
slug: i18n/fr
---

# Des PDF et des images en entrée. Du HTML sémantique en sortie.

*Cette traduction a été réalisée automatiquement.* (OpenAI, 2026-10)

Conçu pour l’extraction de données. Ordre de lecture, titres, tableaux à cellules fusionnées, notes de bas de page et figures — avec la page, la position et la confiance de chaque nœud.

**Local par conception. Aucun envoi. Licence MIT.**

- [Essayer dans votre navigateur](?c=demos/convert)
- [Installer](?c=getting-started) (EN)

## Ce que donne l’extraction de texte brut.

Une suite d’espaces n’indique pas à quelle année un nombre appartient. Le HTML sémantique le peut.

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

## Préservez le sens de la page.

- **L’ordre de lecture retrouvé.** Les colonnes deviennent un ordre de lecture continu. Les titres dessinent le plan du document.
- **Des tableaux qui restent des tableaux.** En-têtes fusionnés, lignes sans bordures et tableaux sur plusieurs pages. De vraies cellules, sans dépendre d’espaces alignés.
- **Des notes à leur place.** Les notes de bas de page renvoient à leurs appels. Les en-têtes et pieds de page récurrents restent hors du corps.
- **Les images deviennent du texte.** Tesseract lit les numérisations et les images. emon combine l’OCR avec la couche de texte existante.
- **Bien plus que des mots.** Figures, légendes, sceaux et signatures deviennent des nœuds distincts, avec des images facultatives.
- **Chaque nœud a ses preuves.** Page, zone, source et confiance calibrée. Un registre consigne les éléments écartés.

## Les mêmes octets partout.

Une spécification kin, générée dans quatre langages. Chaque intégration produit une sortie identique à l’octet près, vérifications à l’appui.

Rust · Go · Java · C# · JavaScript / WASM · C · babashka · CLI

## Essayez avec vos propres fichiers.

La démo s’exécute dans votre navigateur avec WebAssembly. Rien n’est envoyé. [Ouvrir la démo dans le navigateur](?c=demos/convert)

## Votre langage. Le même Model.

Commencez par un PDF créé au format numérique. Ajoutez pdfium et Tesseract pour le rendu des pages et l’OCR.

| | | |
|---|---|---|
| [CLI](?c=cli) (EN) | `emon convert report.pdf -o report.html` | Téléchargez l’archive pour votre plateforme depuis GitHub Releases. |
| [Rust](?c=hosts/rust) (EN) | `cargo add emon@0.0.0-dev` | Édition Rust 2021. |
| [Go](?c=hosts/go) (EN) | `go get github.com/3sln/emon/go@v0.0.0-dev` | Aucune dépendance Go tierce. |
| [Java](?c=hosts/java) (EN) | `com.3sln:emon:0.0.0-dev (Maven)` | JDK 22 ou version ultérieure. |
| [C#](?c=hosts/csharp) (EN) | `dotnet add package Emon --version 0.0.0-dev` | .NET 8 ou version ultérieure. |
| [JavaScript](?c=hosts/js) (EN) | `npm install @3sln/emon@0.0.0-dev` | Node 22 ou version ultérieure ; gestion des exceptions WebAssembly dans les navigateurs. |
| [Dart / Flutter](?c=hosts/dart) (EN) | `dart pub add emon_core:0.0.0-dev` | Dart 3.10+ / Flutter 3.38+ |
| [C](?c=hosts/c) (EN) | `cc example.c -Iinclude -Llib -lemon -o example` | Téléchargez l’archive de la bibliothèque C depuis GitHub Releases. |
| [babashka](?c=hosts/pod) (EN) | `emon-pod` | Téléchargez l’archive emon-pod depuis GitHub Releases. |

[Télécharger depuis GitHub Releases](https://github.com/3sln/emon/releases)

## Planifier. Répondre. Convertir.

Document → planifier (Le moteur demande) → répondre (pdfium · Tesseract) → Model → HTML · JSON

La conversion est une fonction pure de l’entrée et des réponses. Le moteur demande des plages d’octets, un rendu de page ou une lecture OCR ; l’intégration répond à chaque demande.

Enregistrez ces réponses dans une transcription et rejouez-les. Le noyau est une spécification kin générée en Rust, Go, Java et C#.

[Explorer le Model](?c=model) (EN)

## Du logiciel libre. À vous de construire.

emon est sous licence MIT. Merci à pdfium pour le rendu des pages et à Tesseract pour l’OCR. Sans télémétrie, cookies ni requêtes à des tiers.

[Lire la licence](https://github.com/3sln/emon/blob/main/LICENSE) · [Mentions relatives aux tiers](https://github.com/3sln/emon/blob/main/THIRD_PARTY_NOTICES.md)
