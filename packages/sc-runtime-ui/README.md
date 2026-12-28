# @synaptic-canvas/runtime-ui

Shared client port and presentation adapters for sc-runtime UI packages. `Envelope<T>` is a generic alias over the generated `EnvelopeSuccess` and `EnvelopeFailure` schema types because the OpenAPI schema does not express a generic payload.

Failure envelopes carry the `ScError` type from `@synaptic-canvas/sc-error`, including the message, details, hints and causes. Client-side failures use the same `sc-error/1` shape.

A `fakeClient` handler can return a value or a complete `Envelope<T>`, synchronously or asynchronously. Return a failure envelope to exercise a consumer's error path.
