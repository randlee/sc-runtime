import type { ScError1ErrorDocument } from "./generated.js";

/** An sc-error/1 document (json2ts names it from the schema title). [REQ-SET-0002] */
export type ScError = ScError1ErrorDocument;

const CODE = /^[A-Z][A-Z0-9_]*([.][A-Z][A-Z0-9_]*)*$/;
const SEVERITIES = new Set(["error", "warning", "info"]);

function isObject(v: unknown): v is Record<string, unknown> {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

function isCauseLink(v: unknown): boolean {
  if (!isObject(v)) return false;
  if ("schema" in v) return isScError(v);
  if (typeof v.message !== "string") return false;
  if ("kind" in v && typeof v.kind !== "string") return false;
  if ("os_error" in v && v.os_error !== null && !Number.isInteger(v.os_error)) return false;
  return true;
}

/** True exactly when `value` is valid against schema/error-1.json. [REQ-SET-0002] */
export function isScError(value: unknown): value is ScError {
  if (!isObject(value)) return false;
  const v = value;
  return (
    v.schema === "sc-error/1" &&
    typeof v.code === "string" && CODE.test(v.code) &&
    typeof v.class === "string" &&
    typeof v.severity === "string" && SEVERITIES.has(v.severity) &&
    typeof v.message === "string" &&
    isObject(v.details) &&
    Array.isArray(v.hints) && v.hints.every((h) => typeof h === "string") &&
    Array.isArray(v.cause) && v.cause.every(isCauseLink)
  );
}
