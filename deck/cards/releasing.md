---
title: Releasing
summary: How a version bump on main becomes a verified GitHub release and registry packages.
tags: [releasing, maintainers]
slug: releasing
---

# Releasing

`version.edn` is the single release input. Change it on `main` (`bb version bump minor`, `patch`, `major`, or `bb version set X.Y.Z`), and `release.yml` verifies that exact commit in full, creates the tag `vX.Y.Z` and a GitHub release with generated notes and verified archives, then publishes to crates.io, npm, NuGet, Maven and Go, and dispatches the pub.dev run for the Dart packages. Nothing is tagged or published until full verification passes and the archives are checked against `SHA256SUMS`.

The full procedure, including registry setup and secrets, is [docs/releasing.md](https://github.com/3sln/emon/blob/main/docs/releasing.md).

## Retries and dry runs

A manual dispatch is a dry run by default:

```sh
gh workflow run release.yml --ref main -f version=X.Y.Z                  # dry run
gh workflow run release.yml --ref main -f version=X.Y.Z -f dry_run=false # publish missing targets
gh workflow run release.yml --ref main -f version=X -f only=npm,nuget -f dry_run=false
```

`only` takes a comma list of `assets,crates,npm,nuget,maven,go,pub`. Each registry skips a version it already has, so retries are safe. Never move a released tag: fix a defect on `main` and release a new patch.

Prereleases such as `X.Y.Z-preview.N` use GitHub's prerelease flag and npm's `next` tag, and are ordinary pre-release versions elsewhere.

## Packages

| Registry | Packages |
|---|---|
| crates.io | `emon`, `emon-financial-marks` |
| npm | `@3sln/emon`, `@3sln/pdfium-wasm`, `@3sln/emon-ppocr`, `@3sln/emon-marks`, `@3sln/emon-marks-financial` |
| NuGet | `Emon`, `Emon.Marks.Financial` |
| Maven Central | `com.3sln:emon`, `com.3sln:emon-marks-financial` |
| Go | `github.com/3sln/emon/go` (tag `go/vX.Y.Z`) |
| pub.dev | `emon_core`, the `emon_ocr_*` adapters, `emon`, `emon_flutter`, `emon_marks`, `emon_marks_financial` |

npm and NuGet use Trusted Publishing, with no stored token.

## Archives

The release carries, for each desktop triple, the CLI archive and its `.sha256`, the optional PP-OCR add-on, the C bundle (also for the Android and iOS triples) and, on Unix, the babashka pod; plus `emon-dart-<v>.tar.gz` and the financial marks downloads with `financial-marks-SHA256SUMS`. The OCR adapter libraries ride inside the C bundles: Tesseract in every one, Apple Vision on macOS and iOS, Windows.Media.Ocr on Windows.

Local checks before a release: `bb version --self-test`, `bb release-ops --self-test`, `bb release-audit`, `bb docs --check`, `bb ci core` and `bb package --check`. Never run a real `bb publish` locally.
