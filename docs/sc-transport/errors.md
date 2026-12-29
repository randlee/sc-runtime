# Transport error codes

Fallible transport APIs return `sc_error::Error`. Use `TransportError::of(&error)`
or a generated constant in `sc_transport::codes` to identify the declared error.
`TransportCause` is attached as the error's source; recovery text is in its hints.

| Code | Class | Meaning |
|---|---|---|
| `APP.INVALID_NAME` | `INVALID_INPUT` | Application name fails validation. |
| `TRANSPORT.INVALID_ENDPOINT` | `INVALID_INPUT` | Endpoint text cannot be parsed. |
| `TRANSPORT.MISSING_TCP_PORT` | `INVALID_INPUT` | Windows default endpoint needs a port. |
| `TRANSPORT.INSTANCE_ROOT_UNAVAILABLE` | `INVALID_INPUT` | Per-user base directory is unavailable. |
| `DAEMON.NOT_RUNNING` | `UNAVAILABLE` | Endpoint is missing or refuses the connection. |
| `TRANSPORT.RESPONSE_DECODE` | `INTERNAL` | Response does not deserialize as the requested type. |
| `TRANSPORT.TIMED_OUT` | `UNAVAILABLE` | Connect or request deadline elapsed. |
| `TRANSPORT.REQUEST` | `UNAVAILABLE` | Other client failure. |
| `TRANSPORT.BIND` | `UNAVAILABLE` | Listener binding failed. |
| `TRANSPORT.ENDPOINT_BUSY` | `CONFLICT` | Another listener holds the endpoint lock. |
| `TRANSPORT.NOT_A_SOCKET` | `INVALID_INPUT` | Existing path is not a socket. |
| `TRANSPORT.UNSUPPORTED_ENDPOINT` | `INVALID_INPUT` | Platform cannot bind this endpoint. |

This list is checked against the catalog (REQ-RUN-0714, D16).
