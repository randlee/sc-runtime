#!/usr/bin/env bash
# Run a command with the sc-compose CLI on PATH. When sc-compose is absent
# (for example on the release-preflight runner), install the pinned,
# checksum-verified release binary into a temporary directory first.
set -euo pipefail

SC_COMPOSE_VERSION="1.10.1"

if command -v sc-compose >/dev/null 2>&1; then
  installed="$(sc-compose --version)"
  if ! python3 - "$installed" <<'PY'
import re
import sys

match = re.fullmatch(r"sc-compose (\d+)\.(\d+)\.(\d+)([-+].+)?", sys.argv[1])
if match is None:
    raise SystemExit(1)
release = tuple(map(int, match.group(1, 2, 3)))
suffix = match.group(4) or ""
raise SystemExit(not (release > (1, 10, 1) or release == (1, 10, 1) and not suffix.startswith("-")))
PY
  then
    echo "with_sc_compose: sc-compose 1.10.1 or newer is required; found $installed" >&2
    exit 1
  fi
fi

if ! command -v sc-compose >/dev/null 2>&1; then
  case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) triple="x86_64-unknown-linux-gnu" ;;
    Linux-aarch64) triple="aarch64-unknown-linux-gnu" ;;
    *) echo "with_sc_compose: sc-compose not on PATH and no pinned binary for $(uname -s)-$(uname -m)" >&2; exit 1 ;;
  esac
  dir="$(mktemp -d)"
  trap 'rm -rf "$dir"' EXIT
  archive="sc-compose_${SC_COMPOSE_VERSION}_${triple}.tar.gz"
  base="https://github.com/randlee/sc-compose/releases/download/v${SC_COMPOSE_VERSION}"
  curl -fsSL -o "$dir/$archive" "$base/$archive"
  curl -fsSL -o "$dir/checksums.txt" "$base/checksums.txt"
  expected="$(awk -v file="$archive" '$2 == file { print $1; exit }' "$dir/checksums.txt")"
  test -n "$expected"
  echo "${expected}  $dir/$archive" | sha256sum -c - >&2
  mkdir -p "$dir/sc-compose"
  tar xzf "$dir/$archive" -C "$dir/sc-compose" --strip-components=1
  "$dir/sc-compose/bin/sc-compose" --version | grep -Fx "sc-compose ${SC_COMPOSE_VERSION}" >&2
  export PATH="$dir/sc-compose/bin:$PATH"
fi

"$@"
