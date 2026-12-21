import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { spawnSync } from "node:child_process";

const dir = await mkdtemp(join(tmpdir(), "ui-schema-"));
try {
  const output = join(dir, "envelope.ts");
  const generated = spawnSync(
    "npx",
    [
      "openapi-typescript",
      "schema/envelope.openapi.json",
      "-o",
      output,
      "--root-types",
      "--root-types-no-schema-prefix",
    ],
    { stdio: "inherit" },
  );
  if (generated.status !== 0) process.exit(generated.status ?? 1);
  const formatted = spawnSync("npx", ["prettier", "--write", output], {
    stdio: "inherit",
  });
  if (formatted.status !== 0) process.exit(formatted.status ?? 1);
  const [expected, actual] = await Promise.all([
    readFile(output),
    readFile("src/generated/envelope.ts"),
  ]);
  if (!expected.equals(actual)) {
    console.error("Generated envelope types are stale");
    process.exitCode = 1;
  }
} finally {
  await rm(dir, { recursive: true, force: true });
}
