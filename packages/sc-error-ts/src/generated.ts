export interface ScError1ErrorDocument {
  schema: "sc-error/1";
  code: string;
  class: string;
  severity: "error" | "warning" | "info";
  message: string;
  /**
   * Structured values including null, booleans, JSON numbers, strings, arrays and objects with arbitrary keys.
   */
  details: {
    [k: string]: unknown;
  };
  hints: string[];
  cause: (
    | ScError1ErrorDocument
    | {
        message: string;
        kind?: string;
        os_error?: number | null;
        [k: string]: unknown;
      }
  )[];
  [k: string]: unknown;
}
