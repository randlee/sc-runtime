import sqlite3
from pathlib import Path
from types import SimpleNamespace

import pytest
from python_example import Objects, handle


class Logger:
    def __init__(self) -> None:
        self.messages: list[str] = []

    def info(self, message: str) -> None:
        self.messages.append(message)


def app() -> tuple[Objects, SimpleNamespace, Logger]:
    cache = SimpleNamespace(value=7)
    logger = Logger()
    return (
        {"cache": cache, "config": {"greeting": "hi"}, "logger": logger},
        cache,
        logger,
    )


def test_config_live_cache_and_logging_without_connection() -> None:
    objects, cache, logger = app()
    assert handle({"name": "Ada"}, None, objects) == {
        "greeting": "hi Ada; rows=0",
        "count": 7,
    }
    cache.value = 9
    assert handle({"name": "Ada"}, None, objects)["count"] == 9
    assert logger.messages == ["python example", "python example"]


def test_sqlite_select_and_read_only_connection(tmp_path: Path) -> None:
    database = tmp_path / "application.sqlite"
    with sqlite3.connect(database) as writer:
        writer.execute("CREATE TABLE widgets (id TEXT, name TEXT)")
        writer.execute("INSERT INTO widgets VALUES ('one', 'seeded')")
    objects, _, logger = app()
    connection = sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)
    try:
        assert handle({"name": "Ada"}, connection, objects) == {
            "greeting": "hi Ada; rows=1",
            "count": 7,
        }
        with pytest.raises(
            sqlite3.OperationalError, match="attempt to write a readonly database"
        ):
            connection.execute("INSERT INTO widgets VALUES ('two', 'forbidden')")
        assert connection.execute("SELECT COUNT(*) FROM widgets").fetchone() == (1,)
        assert logger.messages == ["python example"]
    finally:
        connection.close()
