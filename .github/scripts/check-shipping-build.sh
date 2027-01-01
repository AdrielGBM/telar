#!/usr/bin/env bash
# Checks that a shipping build carries nothing of the panels the devtools show.
#
# `apps/sandbox` is the app checked because it uses `telar-navigate`, which registers a panel wherever a stack is
# shown, and remote data, which has one for each cache, because it binds commands, which have one for each surface,
# and because it starts background tasks.
# Without `telar-devtools` all of them compile to nothing: the `panels` feature of `telar` is off, and no word of any
# panel is in the module. The words are first looked for in a
# development build, where they have to be, so the check cannot pass by looking for ones that no panel says any more.
set -uo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/../.." || exit 1

# What a panel says and nothing else does, by whose it is.
declare -A WORDS=(
  [navigation]="waiting for the guard"
  ["remote data"]="nothing says how to write it"
  [shortcuts]="No command is bound where a key would find it now"
  ["background tasks"]="Work already under way on a thread is not interrupted"
)
TARGET="wasm32-unknown-unknown"
failed=0

fail() {
  echo "::error::$1"
  failed=1
}

turns_panels_on() {
  cargo tree -p sandbox --no-default-features -e normal,features "$@" | grep -q 'telar feature "panels"'
}

if ! turns_panels_on --target "$TARGET" --features sandbox/web-dom,sandbox/telar-devtools; then
  fail "\`cargo tree\` no longer shows telar's \`panels\` in a build with the devtools, so this check cannot tell a build without it."
fi
if turns_panels_on --target "$TARGET" --features sandbox/web-dom; then
  fail "A shipping page turns telar's \`panels\` on: only \`telar-devtools\` may name it."
fi
if turns_panels_on --features sandbox/desktop; then
  fail "A shipping desktop build turns telar's \`panels\` on: only \`telar-devtools\` may name it."
fi

cargo run -q -p cargo-telar -- transpile || exit 1
module() {
  local directory="$1"
  shift
  cargo build -q -p sandbox --lib --target "$TARGET" --no-default-features "$@" || exit 1
  echo "target/$TARGET/$directory/sandbox.wasm"
}
WITH=$(module debug --features sandbox/web-dom,sandbox/telar-devtools) || exit 1
for panel in "${!WORDS[@]}"; do
  if ! grep -qaF "${WORDS[$panel]}" "$WITH"; then
    fail "\"${WORDS[$panel]}\" is in no build with the devtools: name here words that the panel of $panel says."
  fi
done
SHIPPED=$(module web --profile web --features sandbox/web-dom) || exit 1
for panel in "${!WORDS[@]}"; do
  if grep -qaF "${WORDS[$panel]}" "$SHIPPED"; then
    fail "The shipping page carries the panel of $panel (\"${WORDS[$panel]}\")."
  fi
done

((failed)) && exit 1
echo "A shipping build carries nothing of the devtools' panels."
