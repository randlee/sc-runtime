# Sourced through BASH_ENV by the Justfile so `bash -lc` sc-lint steps use the
# repository's Python. A macOS login shell runs path_helper, which can put
# /usr/bin/python3 (3.9) ahead of Homebrew. Hand edit outside sc-lint's managed
# Justfile template until sc-lint adopts it upstream.
[ -d /opt/homebrew/bin ] && PATH="/opt/homebrew/bin:$PATH"
if [ -n "${SC_RUNTIME_ROOT:-}" ] && [ -x "$SC_RUNTIME_ROOT/.sc-lint/venv/bin/python3" ]; then
  PATH="$SC_RUNTIME_ROOT/.sc-lint/venv/bin:$PATH"
fi
export PATH
