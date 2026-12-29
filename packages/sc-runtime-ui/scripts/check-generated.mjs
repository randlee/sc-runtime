import { execFileSync } from "node:child_process";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

function run(bin, args) {
  const script = fileURLToPath(
    new URL(`../node_modules/${bin}`, import.meta.url),
  );
  execFileSync(process.execPath, [script, ...args], { stdio: "inherit" });
}

const committed = "src/generated/envelope.ts";
const dir = process.argv.includes("--write")
  ? undefined
  : await mkdtemp(join(tmpdir(), "ui-schema-"));
try {
  const output = dir ? join(dir, "envelope.ts") : committed;
  run("openapi-typescript/bin/cli.js", [
    "schema/envelope.openapi.json",
    "-o",
    output,
    "--root-types",
    "--root-types-no-schema-prefix",
  ]);
  run("prettier/bin/prettier.cjs", ["--write", output]);
  if (dir) {
    const [expected, actual] = await Promise.all([
      readFile(output),
      readFile(committed),
    ]);
    if (!expected.equals(actual))
      throw new Error("Generated envelope types are stale");
    run("typescript/bin/tsc", ["--noEmit", "-p", "tsconfig.type-tests.json"]);
  }
} finally {
  if (dir) await rm(dir, { recursive: true, force: true });
}
