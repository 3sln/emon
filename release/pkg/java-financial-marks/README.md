# Java financial marks

> **Discontinued.** This page is historical. See the [Rust interpretation preview](../../../docs/interpretation.md) for the current approach.

The optional `com.3sln:emon-marks-financial` package bundles a verified
`emon-label-embedding/1` projection and depends on the corresponding
`com.3sln:emon` SDK. Configure include and exclude terms for each output tag.

```java
import emon.marks.financial.FinancialEmbeddingRecognizer;
import emon.marks.financial.FinancialEmbeddingRecognizer.Rule;
import emon.marks.financial.FinancialEmbeddingRecognizer.Term;
import java.util.List;
import java.util.Map;

var recognizer = FinancialEmbeddingRecognizer.createDefault(Map.of(
    "total", new Rule(List.of(new Term("Total due", 0.90)),
                      List.of(new Term("Tax total", 0.88)))));
var marked = recognizer.adapter("financial").annotate(model);
```

Each tag is evaluated against the printed candidate text. It matches when any
include term reaches its cutoff and every exclude term falls below its cutoff.
`recognize(text)` returns all matching tags for a single isolated label.
For an explicit projection, load its directory using
`FinancialEmbedding.load(path)` and pass it to
`FinancialEmbeddingRecognizer.create(embedding, mark)`.

The adapter discovers printed labels in headings, paragraphs, cells, terms and definitions. It
refreshes marks from the configured source in the document body and preserves
other sources' marks. Emon's native serializers render the marked Model as JSON
and HTML. Use `adapter.recognizeAll(nodeId, start, label)` with an isolated
candidate. The start offset counts Unicode scalars.

## Local staging

Use JDK 22 or newer. Pass the shared pack, the destination, the add-on version,
the published core version to declare, and a matching core JAR for local
compilation and testing.

```sh
release/pkg/java-financial-marks/stage.sh \
  /path/to/shared-pack /path/to/out ADDON_VERSION CORE_VERSION /path/to/emon.jar
```

The script stages the JAR, POM, sources, Javadoc and checksums under
`OUT/maven/com/3sln/emon-marks-financial/ADDON_VERSION`. The test runs against the
staged JAR and its classpath resources. Local scorer checks can also run from a
checkout with `release/pkg/java-financial-marks/check.sh`.
