"""Application code: input, a plain driver connection, and named app objects."""

import sqlite3
from typing import Protocol, TypedDict, cast


class Cache(Protocol):
    @property
    def value(self) -> int: ...


class Logger(Protocol):
    def info(self, message: str) -> None: ...


class Config(TypedDict):
    greeting: str


class Objects(TypedDict):
    cache: Cache
    config: Config
    logger: Logger


class Request(TypedDict):
    name: str


class Response(TypedDict):
    greeting: str
    count: int


def handle(
    input: Request, conn: sqlite3.Connection | None, objects: Objects
) -> Response:
    rows = 0
    if conn is not None:
        row = cast(tuple[int], conn.execute("SELECT COUNT(*) FROM widgets").fetchone())
        rows = row[0]
    objects["logger"].info("python example")
    return {
        "greeting": f"{objects['config']['greeting']} {input['name']}; rows={rows}",
        "count": objects["cache"].value,
    }
