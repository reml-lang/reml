// compiler に依存しない最小 Core module。
const header = [0, 97, 115, 109, 1, 0, 0, 0];
const text = (value) => [...new TextEncoder().encode(value)];
const name = (value) => [text(value).length, ...text(value)];
const section = (id, payload) => [id, ...uleb(payload.length), ...payload];

function uleb(value) {
  const bytes = [];
  do {
    const low = value & 127;
    value = Math.floor(value / 128);
    bytes.push(low | (value ? 128 : 0));
  } while (value);
  return bytes;
}

export function coreModule({ trap = false, imported = false, padding = 0, exitStatus = 0 } = {}) {
  const types = section(1, [2, 96, 0, 1, 127, 96, 1, 127, 1, 127]);
  const imports = imported ? section(2, [1, ...name("host"), ...name("ambient"), 0, 0]) : [];
  const functions = section(3, [2, 0, 1]);
  const globals = section(6, [1, 127, 0, 65, 0, 11]);
  const offset = imported ? 1 : 0;
  const exports = section(7, [3, ...name("reml_core_entry_v1"), 0, offset,
    ...name("identity"), 0, offset + 1, ...name("value"), 3, 0]);
  const entry = trap ? [0, 0, 11] : [0, 65, exitStatus, 11];
  const identity = [0, 32, 0, 11];
  const code = section(10, [2, entry.length, ...entry, identity.length, ...identity]);
  const custom = padding ? section(0, [0, ...new Uint8Array(padding)]) : [];
  return new Uint8Array([...header, ...types, ...imports, ...functions, ...globals,
    ...exports, ...code, ...custom]);
}
