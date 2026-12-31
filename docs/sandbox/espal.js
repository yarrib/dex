// Runs espal.wasm (crates/espal-sandbox, built by scripts/build-sandbox.sh) with an
// in-memory file system. Nothing is sent anywhere.
import { WASI, File, Directory, OpenFile, PreopenDirectory, ConsoleStdout } from "./wasi/index.js";

const program = await WebAssembly.compile(
  await (await fetch(new URL("espal.wasm", import.meta.url))).arrayBuffer(),
);

/** Run one command. Returns its result and the files it wrote as {path: bytes}. */
export function espal(...args) {
  const out = [];
  const err = [];
  const root = new PreopenDirectory("/", new Map([["project", new Directory(new Map())]]));
  const wasi = new WASI(["espal", ...args], [], [
    new OpenFile(new File([])),
    ConsoleStdout.lineBuffered((line) => out.push(line)),
    ConsoleStdout.lineBuffered((line) => err.push(line)),
    root,
  ], { debug: false });
  const instance = new WebAssembly.Instance(program, { wasi_snapshot_preview1: wasi.wasiImport });
  if (wasi.start(instance) !== 0) throw new Error(err.join("\n"));

  const files = {};
  const collect = (folder, prefix) => {
    for (const [name, item] of folder.contents) {
      if (item instanceof Directory) collect(item, `${prefix}${name}/`);
      else files[prefix + name] = item.data;
    }
  };
  collect(root.dir.contents.get("project"), "");
  return { result: JSON.parse(out.join("\n")), files };
}
