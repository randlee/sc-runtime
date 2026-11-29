# Sourced through BASH_ENV by the Justfile so `bash -lc` sc-lint steps use the
# repository's Python. A macOS login shell runs path_helper, which can put
# /usr/bin/python3 (3.9) ahead of Homebrew. Only that case is changed, and only
# Homebrew's python-only bin (python3, pip3; never cargo) is prepended, so a
# test's own PATH prefixes such as stub tools keep their precedence. The
# .sc-lint venv is not used: it lacks packages the generation tests need
# (jsonschema).
# Hand edit outside sc-lint's managed Justfile template until sc-lint adopts it.
_sc_py=/opt/homebrew/opt/python@3/bin
if [ "$(command -v python3 2>/dev/null)" = /usr/bin/python3 ] && [ -x "$_sc_py/python3" ]; then
  PATH="$_sc_py:$PATH"
  export PATH
fi
unset _sc_py
