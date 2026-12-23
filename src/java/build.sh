#!/bin/sh
# Compiles the helper to helper.jar, which goes into the program. Needs a JDK 17 or newer (JAVA_HOME or PATH).
# Java 11 class files run in every CubeMX 6; the fixed date makes the same source give the same file.
set -e
cd "$(dirname "$0")"
bin="${JAVA_HOME:+$JAVA_HOME/bin/}"
out=$(mktemp -d)
"${bin}javac" --release 11 -encoding UTF-8 -Xlint:-options -d "$out" MxHelper.java Attach.java
printf 'Premain-Class: MxHelper\nAgent-Class: MxHelper\n' > "$out/m.txt"
(cd "$out" && "${bin}jar" --create --file helper.jar --manifest m.txt --date 2026-01-01T00:00:00Z ./*.class)
mv "$out/helper.jar" "${1:-helper.jar}"
