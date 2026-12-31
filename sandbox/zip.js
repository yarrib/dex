// A small .zip writer. Files are stored uncompressed, which every unzip tool reads.

const CRC = Uint32Array.from({ length: 256 }, (_, n) => {
  for (let i = 0; i < 8; i++) n = n & 1 ? (n >>> 1) ^ 0xedb88320 : n >>> 1;
  return n;
});

function crc32(bytes) {
  let crc = ~0;
  for (const byte of bytes) crc = CRC[(crc ^ byte) & 255] ^ (crc >>> 8);
  return ~crc >>> 0;
}

/** Fields as [size in bytes, value] pairs, little-endian. */
function record(...fields) {
  const view = new DataView(new ArrayBuffer(fields.reduce((sum, [size]) => sum + size, 0)));
  let at = 0;
  for (const [size, value] of fields) {
    if (size === 2) view.setUint16(at, value, true);
    else view.setUint32(at, value, true);
    at += size;
  }
  return new Uint8Array(view.buffer);
}

/** Zip {path: bytes} under one top folder. */
export function zip(files, folder) {
  const now = new Date();
  const time = (now.getHours() << 11) | (now.getMinutes() << 5) | (now.getSeconds() >> 1);
  const date = ((now.getFullYear() - 1980) << 9) | ((now.getMonth() + 1) << 5) | now.getDate();
  const body = [];
  const index = [];
  let offset = 0;
  for (const [path, data] of Object.entries(files)) {
    const name = new TextEncoder().encode(`${folder}/${path}`);
    // Version needed, flags (names are UTF-8), method (stored), time, date, crc, sizes, name.
    const entry = [[2, 20], [2, 0x800], [2, 0], [2, time], [2, date], [4, crc32(data)],
      [4, data.length], [4, data.length], [2, name.length], [2, 0]];
    const header = record([4, 0x04034b50], ...entry);
    body.push(header, name, data);
    // Made by Unix, so the file mode in the high half of the attributes is used: rw-r--r--.
    index.push(record([4, 0x02014b50], [2, (3 << 8) | 20], ...entry, [2, 0], [2, 0], [2, 0],
      [4, 0o100644 * 0x10000], [4, offset]), name);
    offset += header.length + name.length + data.length;
  }
  const size = index.reduce((sum, part) => sum + part.length, 0);
  const count = Object.keys(files).length;
  const end = record([4, 0x06054b50], [2, 0], [2, 0], [2, count], [2, count], [4, size], [4, offset], [2, 0]);
  return new Blob([...body, ...index, end], { type: "application/zip" });
}
