import type { ScError } from "@synaptic-canvas/sc-error";
import type { Envelope } from "../src/client.js";
import type { EnvelopeFailure as GeneratedFailure } from "../src/generated/envelope.js";

// REQ-UI-0002: the failure branch is assignable to the published error type.
declare const failure: Extract<Envelope<unknown>, { ok: false }>;
const error: ScError = failure.error;
void error;

// D17: generated and canonical error types are assignable in both directions.
declare const generated: GeneratedFailure["error"];
const generatedAsCanonical: ScError = generated;
const canonicalAsGenerated: GeneratedFailure["error"] = error;
void generatedAsCanonical;
void canonicalAsGenerated;
