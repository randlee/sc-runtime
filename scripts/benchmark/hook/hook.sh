#!/bin/bash
set -eu
IFS= read -r input || :
printf '%s' "$input" | /usr/bin/jq -c '{n: (.n + 1)}'
