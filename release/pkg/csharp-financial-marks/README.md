# Emon financial marks for .NET

> **Discontinued.** This page is historical. See the [Rust interpretation preview](../../../docs/interpretation.md) for the current approach.

The optional .NET 8+ NuGet package `Emon.Marks.Financial` bundles a verified
`emon-label-embedding/1` projection and depends on the corresponding Emon SDK.
Configure include and exclude terms for each output tag.

```csharp
using System.Collections.Generic;
using emon.FinancialMarks;

var recognizer = FinancialEmbeddingRecognizer.CreateDefault(
    new Dictionary<string, FinancialEmbeddingRule> {
        ["total"] = new(new[] { new FinancialEmbeddingTerm("Total due", 0.90) },
                        new[] { new FinancialEmbeddingTerm("Tax total", 0.88) }),
    });
var marked = recognizer.Annotate(model, "financial");
```

Each tag is evaluated against the printed candidate text. It matches when any
include term reaches its cutoff and every exclude term falls below its cutoff.
`MatchLabels(text)` returns all matching tags for a single isolated label.
For an explicit projection, use `FinancialEmbedding.Load(manifest, weights)`
and pass it to `FinancialEmbeddingRecognizer.Create(embedding, mark)`.

The annotator discovers printed labels in headings, paragraphs, cells, terms and definitions. It
refreshes marks from the configured source in the document body and preserves
other sources' marks. Emon's native serializers render the marked Model as JSON
and HTML. Spans count Unicode scalars.

The scorer uses the bundled kin Unicode tables.

## Local verification

Set `EmonCoreProject` to a staged Emon SDK project containing
`Model.WithMarks`. The test runner has no external test dependencies.

```sh
pkg=release/pkg/csharp-financial-marks
dotnet run --project "$pkg/test/Emon.Marks.Financial.Tests.csproj" \
  -p:EmonCoreProject="$staged_core/Emon.csproj" -- "$PWD"
```

Set `EMON_FINANCIAL_PACK` to a historical classifier pack directory for
optional checkout-only replay. To test on a newer installed SDK, target the staged core
and the optional projects to the same framework using `EmonTargetFramework`.
A build against a published Emon core uses `EmonCoreVersion` in place of
`EmonCoreProject`.

## Local staging

Package the optional library from an external shared model directory
and a matching Emon core package in the configured NuGet feed:

```sh
dotnet pack "$pkg/Emon.Marks.Financial.csproj" -c Release -o "$feed" \
  -p:EmonCoreVersion="$version" -p:Version="$version" \
  -p:EmonFinancialPackDir="$financial_pack"
```
