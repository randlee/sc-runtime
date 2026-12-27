// Dev-only agreement test: isScError and ajv (2020-12) over a fixed corpus. [D46 T1]
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { Ajv2020 } from "ajv/dist/2020.js";
import { isScError, type ScError } from "../index.js";

const schema = JSON.parse(readFileSync(new URL("../../schema/error-1.json", import.meta.url), "utf8"));
const validate = new Ajv2020({ strict: false }).compile(schema);

const base = (): ScError => ({
  schema: "sc-error/1", code: "STO.CONFLICT", class: "CONFLICT", severity: "error",
  message: "m", details: { k: [1, null, { a: true }] }, hints: ["h"], cause: [],
});
const nested = (): ScError => ({ ...base(), cause: [{ message: "io", kind: "NotFound", os_error: 2 }, base()] });

const valid: [string, unknown][] = [
  ["minimal", base()],
  ["nested cause", nested()],
  ["cause os_error null", { ...base(), cause: [{ message: "x", os_error: null }] }],
  ["cause message only", { ...base(), cause: [{ message: "x" }] }],
  ["extra key", { ...base(), extra: 1 }],
  ["deep recursion", { ...base(), cause: [nested()] }],
];

// Each invalid case differs from a valid one in exactly one key.
const without = (k: keyof ScError) => { const o: Record<string, unknown> = base(); delete o[k]; return o; };
const invalid: [string, unknown][] = [
  ...(["schema", "code", "class", "severity", "message", "details", "hints", "cause"] as const)
    .map((k): [string, unknown] => [`missing ${k}`, without(k)]),
  ["wrong schema", { ...base(), schema: "sc-error/2" }],
  ["lowercase code", { ...base(), code: "sto.conflict" }],
  ["trailing dot code", { ...base(), code: "STO." }],
  ["class number", { ...base(), class: 1 }],
  ["bad severity", { ...base(), severity: "fatal" }],
  ["message null", { ...base(), message: null }],
  ["details array", { ...base(), details: [] }],
  ["details null", { ...base(), details: null }],
  ["hint number", { ...base(), hints: [1] }],
  ["cause object", { ...base(), cause: {} }],
  ["cause link no message", { ...base(), cause: [{ kind: "x" }] }],
  ["cause link kind number", { ...base(), cause: [{ message: "x", kind: 1 }] }],
  ["cause link os_error float", { ...base(), cause: [{ message: "x", os_error: 1.5 }] }],
  ["cause link with schema", { ...base(), cause: [{ message: "x", schema: "sc-error/1" }] }],
  ["nested doc bad severity", { ...base(), cause: [{ ...base(), severity: "fatal" }] }],
  ["array", []],
  ["null", null],
  ["string", "sc-error/1"],
];

for (const [name, doc] of valid) {
  test(`valid: ${name}`, () => {
    assert.equal(validate(doc), true, JSON.stringify(validate.errors));
    assert.equal(isScError(doc), true);
  });
}
for (const [name, doc] of invalid) {
  test(`invalid: ${name}`, () => {
    assert.equal(validate(doc), false);
    assert.equal(isScError(doc), false);
  });
}
