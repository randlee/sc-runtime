# Sourced through BASH_ENV by the Justfile so `bash -lc` sc-lint steps use the
# repository's Python. A macOS login shell runs path_helper, which can put
# /usr/bin/python3 (3.9) ahead of Homebrew. Only that case is changed, and only
# the venv's bin (python, pip, sc-lint tools; never cargo) is prepended, so a
# test's own PATH prefixes such as stub tools keep their precedence.
# Hand edit outside sc-lint's managed Justfile template until sc-lint adopts it.
if [ "$(command -v python3 2>/dev/null)" = /usr/bin/python3 ] \
  && [ -n "${SC_RUNTIME_ROOT:-}" ] && [ -x "$SC_RUNTIME_ROOT/.sc-lint/venv/bin/python3" ]; then
  PATH="$SC_RUNTIME_ROOT/.sc-lint/venv/bin:$PATH"
  export PATH
fi
