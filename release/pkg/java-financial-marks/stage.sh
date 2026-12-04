#!/bin/sh
set -eu
package=$(cd "$(dirname "$0")" && pwd)
if [ "$#" -ne 5 ]; then
    echo "usage: $0 SHARED_PACK_DIR OUTPUT_DIR ADDON_VERSION CORE_VERSION CORE_JAR" >&2
    exit 2
fi

pack=$(cd "$1" && pwd)
out=$2
version=$3
core_version=$4
core=$(cd "$(dirname "$5")" && pwd)/$(basename "$5")
for v in "$version" "$core_version"; do
    case "$v" in
        ""|.|..|*[!A-Za-z0-9._-]*)
            echo "invalid Maven version: $v" >&2
            exit 2
            ;;
    esac
done

jdk="${EMON_JDK:-${JAVA_HOME:-}}"
if [ -n "$jdk" ]; then
    javac="$jdk/bin/javac"
    javadoc="$jdk/bin/javadoc"
    jar="$jdk/bin/jar"
    java="$jdk/bin/java"
else
    javac=javac
    javadoc=javadoc
    jar=jar
    java=java
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/emon-java-financial-stage.XXXXXX")
trap 'rm -rf "$work"' EXIT
sources="$package/src/main/java/emon/marks/financial"
name="emon-marks-financial-$version"
mkdir -p "$work/classes/META-INF" "$work/classes/emon/marks/financial/pack" "$work/outputs" "$work/test"
cp "$package/LICENSE" "$work/classes/META-INF/LICENSE"
cp "$pack/manifest.json" "$pack/weights.i8" "$work/classes/emon/marks/financial/pack/"
"$javac" --release 22 -Xlint:all -Werror -encoding UTF-8 -cp "$core" -d "$work/classes" "$sources"/*.java
"$javadoc" --release 22 -quiet -notimestamp -Xdoclint:none -encoding UTF-8 -cp "$core" -d "$work/docs" "$sources"/*.java

"$jar" --create --date=1980-01-02T00:00:00Z --file "$work/outputs/$name.jar" -C "$work/classes" .
"$jar" --create --date=1980-01-02T00:00:00Z --file "$work/outputs/$name-sources.jar" \
    -C "$package/src/main/java" . -C "$work/classes" META-INF
"$jar" --create --date=1980-01-02T00:00:00Z --file "$work/outputs/$name-javadoc.jar" -C "$work/docs" .

classpath="$work/outputs/$name.jar:$core"
"$javac" --release 22 -Xlint:all -Werror -encoding UTF-8 -cp "$classpath" -d "$work/test" "$package/smoke/Main.java"
"$java" -cp "$work/test:$classpath" Main "$package/../../../samples/invoice.pdf"

python3 - "$package/pom.xml" "$work/outputs/$name.pom" "$version" "$core_version" <<'PY'
from pathlib import Path
import hashlib
import sys
import xml.etree.ElementTree as ET

template, output, version, core_version = sys.argv[1:]
pom = ET.parse(template)
ns = {"m": "http://maven.apache.org/POM/4.0.0"}
ET.register_namespace("", ns["m"])
pom.find("./m:version", ns).text = version
pom.find("./m:dependencies/m:dependency/m:version", ns).text = core_version
pom.write(output, encoding="utf-8", xml_declaration=True)
for artifact in list(Path(output).parent.iterdir()):
    data = artifact.read_bytes()
    for algorithm in ("sha1", "sha256", "md5"):
        digest = hashlib.new(algorithm, data).hexdigest()
        artifact.with_name(f"{artifact.name}.{algorithm}").write_text(digest + "\n")
PY

destination="$out/maven/com/3sln/emon-marks-financial/$version"
mkdir -p "$destination"
cp "$work/outputs/"* "$destination/"
printf '%s\n' "$destination"
