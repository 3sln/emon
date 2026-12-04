#!/bin/sh
set -eu
package=$(cd "$(dirname "$0")" && pwd)
jdk="${EMON_JDK:-${JAVA_HOME:-}}"
if [ -n "$jdk" ]; then
    javac="$jdk/bin/javac"
    java="$jdk/bin/java"
else
    javac=javac
    java=java
fi
work=$(mktemp -d "${TMPDIR:-/tmp}/emon-java-financial.XXXXXX")
trap 'rm -rf "$work"' EXIT
sources="$package/src/main/java/emon/marks/financial"
tests="$package/src/test/java/emon/marks/financial"
if [ -n "${EMON_JAVA_CLASSES:-}" ]; then
    "$javac" --release 22 -Xlint:all -Werror -encoding UTF-8 -d "$work" -cp "$EMON_JAVA_CLASSES" \
        "$sources"/*.java "$package/historical/FinancialMarkPack.java" "$tests"/*.java
    "$java" -cp "$work:$EMON_JAVA_CLASSES" emon.marks.financial.AdapterTest "$package/../../../samples/invoice.pdf"
else
    "$javac" --release 22 -Xlint:all -Werror -encoding UTF-8 -d "$work" \
        "$sources/Blake2s32.java" "$sources/CaseFold.java" "$package/historical/FinancialMarkPack.java" \
        "$sources/FinancialEmbedding.java" "$sources/LabelFeatures.java" "$sources/ManifestJson.java" \
        "$tests/EmbeddingTest.java" "$tests/PackTest.java"
fi
"$java" -cp "$work" emon.marks.financial.PackTest "$@"
