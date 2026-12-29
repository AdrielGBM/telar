#!/usr/bin/env bash
# Rebuilds classes.dex from java/, for a change to the activity; the dex is checked in so building an app needs no JDK.
# API 26 is `OLDEST_ANDROID` of src/runner/android.rs: a dex for a newer one is of a format that version does not load.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
android_jar="$ANDROID_HOME/platforms/android-35/android.jar"
d8="$ANDROID_HOME/build-tools/35.0.0/d8"

classes="$(mktemp -d)"
trap 'rm -rf "$classes"' EXIT

cd "$here"
mapfile -t sources < <(find java -name '*.java' | LC_ALL=C sort)
javac --release 11 -classpath "$android_jar" -Xlint:all -Werror -implicit:none -d "$classes" "${sources[@]}"

mapfile -t compiled < <(find "$classes" -name '*.class' | LC_ALL=C sort)
"$d8" --release --min-api 26 --lib "$android_jar" --output "$classes" "${compiled[@]}"
cp "$classes/classes.dex" "$here/classes.dex"
