# pyright: strict
"""Render one template file with the sc-compose Python wheel.

Scripts and tests render through `render()` instead of running the
`sc-compose render` CLI: no var files, no stdout parsing, and the template's
own directory is the confining root, so the result never depends on the
caller's working directory. The wheel and the CLI are the same version, in the
`sc-compose >=` range in the package manifest.
"""
from __future__ import annotations

from pathlib import Path
from typing import Any, Mapping, TypeVar

import sc_compose

class RenderError(Exception):
    """A checked-render failure returned by sc-compose."""

    def __init__(self, error: sc_compose.ScError):
        self.error = error
        super().__init__(error.message, error.code)


_Rendered = TypeVar("_Rendered")


def _checked(value: _Rendered | sc_compose.ScError) -> _Rendered:
    if isinstance(value, sc_compose.ScError):
        raise RenderError(value)
    return value


def render(template: str | Path, variables: Mapping[str, Any]) -> str:
    """The rendered text, newline-terminated as `sc-compose render` prints it.

    Always strict (`--strict`); there is no lenient render. A referenced
    variable that is missing or undeclared returns a typed `ScError`, wrapped as
    `RenderError` for callers. Checked JSON rendering returns typed errors too.
    """
    path = Path(template).resolve()
    mode = _checked(sc_compose.ComposeMode.file(str(path)))
    policy = _checked(sc_compose.ComposePolicy.create(strict_undeclared_variables=True))
    request = _checked(sc_compose.ComposeRequest.create(
        str(path.parent), mode, vars_input=dict(variables), policy=policy))
    result = _checked(sc_compose.compose_file(request))
    text = result.rendered_text
    return text if text.endswith("\n") else text + "\n"


def error_text(exc: BaseException) -> str:
    """The sc-compose diagnostic (`ERR_...: ... | location=...`) of a `RenderError`.

    The wrapper keeps the sc-compose error's typed code and message in the
    same diagnostic shape the CLI prints.
    """
    if isinstance(exc, RenderError):
        message = exc.error.message
        code = exc.error.code
    else:
        return str(exc)
    if isinstance(code, str) and code.startswith("ERR_") and not message.startswith(code):
        return f"{code}: {message}"
    return message
