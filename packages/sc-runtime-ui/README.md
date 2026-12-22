# @synaptic-canvas/runtime-ui

Shared client port and presentation adapters for sc-runtime UI packages. `Envelope<T>` is a generic alias over the generated `EnvelopeSuccess` and `EnvelopeFailure` schema types because the OpenAPI schema does not express a generic payload.

A `fakeClient` handler can return a value or a complete `Envelope<T>`, synchronously or asynchronously. Return a failure envelope to exercise a consumer's error path.
