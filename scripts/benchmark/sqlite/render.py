"""Render the SQLite JSON campaign and report index."""

import html
import json


def campaign_html(payload: dict, json_name: str, sample_name: str) -> str:
    return (
        '<!doctype html><html lang="en"><meta charset="utf-8"><title>SQLite benchmark</title><h1>SQLite benchmark</h1><p>Full campaign JSON: <a href="'
        + html.escape(json_name)
        + '">'
        + html.escape(json_name)
        + '</a>; <a href="'
        + html.escape(sample_name)
        + '">raw samples</a>.</p><pre>'
        + html.escape(json.dumps(payload, indent=2, ensure_ascii=False))
        + "</pre></html>\n"
    )


def index_html(names: list[str]) -> str:
    links = []
    for name in sorted(names, reverse=True):
        twin = name.replace(".campaign.json", ".html")
        links.append(f'<li><a href="{html.escape(twin)}">{html.escape(name)}</a></li>')
    return (
        '<!doctype html><html lang="en"><meta charset="utf-8"><title>SQLite benchmark history</title><h1>SQLite benchmark history</h1><ul>'
        + "".join(links)
        + '</ul><p><a href="historical/index.html">Historical SQLite campaign</a></p></html>\n'
    )
