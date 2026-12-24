"""Helper for sc-script Python endpoints (REQ-SCR-0009). Standard library only.

A Python endpoint is a function ``handler(input, host) -> dict``. ``host`` has
one method per host operation (``METHODS``); the same handler runs against the
daemon (``serve``) and against ``FakeHost`` in tests.

Wire protocol (worker <-> sc-script Python engine), the shapes this package chose:

* JSON-RPC 2.0, one UTF-8 JSON object per line. The worker reads stdin and
  writes stdout; nothing else may be written to stdout.
* host -> worker request ``run``::

    {"jsonrpc":"2.0","id":<int|str>,"method":"run",
     "params":{"endpoint":str,"path":str,"hash":str,"input":<json>}}

  ``hash`` is the hex SHA-256 of the script source (opaque to the worker).
* worker -> host request, while a ``run`` is open, for every method in
  ``METHODS`` except ``log``: ``{"jsonrpc":"2.0","id":"w<n>","method":m,
  "params":{...}}`` with exactly one object param, the same object
  ``GuardedHost::dispatch`` takes. Worker ids are strings ``"w1"``, ``"w2"``...
  so they never collide with host ids. The worker blocks until the reply
  with that id arrives; calls are strictly sequential.
* ``log`` is a notification (no ``id``, no reply):
  ``{"jsonrpc":"2.0","method":"log","params":{"level","message","fields"}}``.
* host -> worker reply: ``{"jsonrpc":"2.0","id":"w<n>","result":<json>}`` or
  ``{"jsonrpc":"2.0","id":"w<n>","error":{"code","message","data":{"kind"}}}``.
  An error reply raises ``HostError`` in the script.
* worker -> host run response: ``{"jsonrpc":"2.0","id":<run id>,
  "result":[<object>]}``, a list of exactly one object (the handler's return
  value, which must be a dict). If the handler raises or returns a non-dict:
  ``"error":{"code":-32000,"message":<text>,"data":{"kind":"script"}}``.
  A ``HostError`` that escapes the handler is reported with its own kind.
* Unknown method from the host: error code -32601. Malformed line: -32700.

Value vocabulary (same as ``GuardedHost::dispatch``): filter terms
``{"col","op","value"}`` with op in eq ne lt le gt ge in like is_null
is_not_null; order ``[[col,"asc"|"desc"]]``; blob is a list of byte ints;
bools are stored as 0/1; transaction steps are ``{"op":"insert"|"upsert"|
"delete"|"delete_where"|"query",...}``.
"""

from ._host import METHODS, Host, HostBase, HostError, serve
from ._fake import FakeHost

__all__ = ["METHODS", "FakeHost", "Host", "HostBase", "HostError", "serve"]
