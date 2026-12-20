#!/usr/bin/env bash
set -euo pipefail

if [[ ${1:-} == install ]]; then
    sudo apt-get update
    sudo apt-get install -y libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev xvfb xauth webkitgtk-webdriver
    cargo install tauri-driver --version 2.2.0 --locked
    exit
fi

cargo build -p {{project-name}}-desktop
target_dir=$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')
export SC_DESKTOP_BINARY="$target_dir/debug/{{project-name}}-desktop"
exec xvfb-run -a bash -s <<'BASH'
set -euo pipefail
tauri-driver --native-driver /usr/bin/WebKitWebDriver &
driver_pid=$!
trap 'kill "$driver_pid" || true' EXIT
for port in 4445 4444; do
    curl --fail --silent --show-error --retry 20 --retry-all-errors --retry-delay 1 --max-time 5 "http://127.0.0.1:$port/status"
done
node --test ui/test/desktop.spec.ts
BASH
