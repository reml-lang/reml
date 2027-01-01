const cryptoModules = ["crypto", "identity", "random"];
const baseModules = ["builtin", "intrinsics", "runtime"];
const stdlibModules = [
  "errors", "collections", "text", "math", "time", "parse", "io", "path", "net",
  "cli", "system", "concurrency", "encode", "db", "interop", "platform",
  "observability", "testing", ...cryptoModules,
];

export function stdlibSpecTarget(qualifiedName) {
  const [root, module] = qualifiedName.split(".");
  if (root === "base") {
    return baseModules.includes(module)
      ? { path: `libraries/base/${module}/reference.md`, label: `base.${module}` }
      : { path: "libraries/base/README.md", label: "土台のライブラリ" };
  }
  if (root !== "std") return null;
  if (!stdlibModules.includes(module)) {
    return { path: "libraries/std/stdlib-overview.md", label: "標準ライブラリの概要" };
  }
  const directory = cryptoModules.includes(module) ? "crypto-identity" : module;
  return { path: `libraries/std/${directory}/reference.md`, label: `std.${module}` };
}

export function namespaceSpecTarget(namespace) {
  switch (namespace) {
    case "module":
    case "import":
      return { path: "spec/source/modules.md", label: "モジュールと名前解決" };
    case "type":
    case "variant":
    case "constructor":
      return { path: "spec/values/values-and-types.md", label: "値と型" };
    case "trait":
      return { path: "spec/values/traits.md", label: "トレイト" };
    case "value":
      return { path: "spec/control/bindings-and-ownership.md", label: "束縛と所有権" };
    case "effect":
      return { path: "spec/control/effects.md", label: "効果と Capability" };
    case "test":
      return { path: "spec/boundaries/tests.md", label: "第一級テスト" };
    default:
      return null;
  }
}

export const docsSpecMappingSamples = {
  stdlib: ["base", ...baseModules.map((name) => `base.${name}`), "std", ...stdlibModules.map((name) => `std.${name}`)],
  namespaces: ["module", "import", "type", "trait", "variant", "constructor", "value", "effect", "test"],
};
