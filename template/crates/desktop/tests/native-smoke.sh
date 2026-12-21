#!/usr/bin/env bash
set -euo pipefail

if [[ ${1:-} == install ]]; then
    sudo apt-get update
    driver_package=""
    for candidate in webkitgtk-webdriver webkit2gtk-driver; do
        if LC_ALL=C apt-cache policy "$candidate" | awk '$1 == "Candidate:" && $2 != "(none)" { found = 1 } END { exit !found }'; then
            driver_package=$candidate
            break
        fi
    done
    if [[ -z $driver_package ]]; then
        echo "DESKTOP.WEBKIT_DRIVER_MISSING: no installable WebKitGTK WebDriver package found" >&2
        exit 1
    fi
    sudo apt-get install -y libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev xvfb xauth "$driver_package" strace
    cargo install tauri-driver --version 2.2.0 --locked
    exit
fi

for tool in strace timeout xvfb-run tauri-driver WebKitWebDriver; do
    if ! command -v "$tool" >/dev/null; then
        echo "DESKTOP.SMOKE_TOOL_MISSING: $tool; run native-smoke.sh install" >&2
        exit 1
    fi
done
cargo build -p {{project-name}}-desktop
target_dir=$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')
export SC_DESKTOP_BINARY="$target_dir/debug/{{project-name}}-desktop"
# tauri-driver emits no readiness event; trace the drivers' actual listen calls.
# --seccomp-bpf stops tracees only on the traced calls, so tracing doesn't slow
# the desktop app's daemon start (an untuned strace -f made it take ~26 s).
exec timeout 1800s xvfb-run -a python3 "$(dirname "$0")/smoke_driver.py"
