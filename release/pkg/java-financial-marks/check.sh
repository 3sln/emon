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
root=$(cd "$package/../../.." && pwd)
classes="${EMON_JAVA_CLASSES:-$root/.cache/emon-java/classes}"
if [ -z "${EMON_JAVA_CLASSES:-}" ]; then
    "$root/kin/scripts/emon-java-build" >/dev/null
fi
"$javac" --release 22 -Xlint:all -Werror -encoding UTF-8 -d "$work" -cp "$classes" \
    "$sources"/*.java "$package"/historical/*.java "$tests"/*.java
"$java" -cp "$work:$classes" emon.marks.financial.AdapterTest "$root/samples/invoice.pdf"
"$java" -Demon.labelFixture="$root/test/marks/label-features.txt" -cp "$work:$classes" emon.marks.financial.PackTest "$@"
