// Create a project from every template with the built docs sandbox program, and check
// that the zip opens. Run scripts/build-sandbox.sh first.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

// Node can't fetch() file URLs, which is how the page's code finds the program.
globalThis.fetch = async (url) => new Response(readFileSync(url));
const { espal } = await import("../docs/sandbox/espal.js");
const { zip } = await import("../docs/sandbox/zip.js");

for (const { name } of espal("templates").result) {
  const answers = {};
  for (const v of espal("variables", name).result) {
    if (v.required && v.default === null) answers[v.name] = "demo";
  }
  const { files, result } = espal("new", name, JSON.stringify(answers), "/project");
  assert.deepEqual(result.warnings, [], name);
  assert.ok(files[".espal/manifest.toml"], name);

  const path = join(mkdtempSync(join(tmpdir(), "sandbox-")), "demo.zip");
  writeFileSync(path, Buffer.from(await zip(files, "demo").arrayBuffer()));
  execFileSync("unzip", ["-tq", path]);
  console.log(`ok ${name}: ${Object.keys(files).length} files`);
}
assert.throws(() => espal("new", "default", '{"project_name": "Not Valid"}', "/project"), /project_name/);
