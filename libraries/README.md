# Libraries

[日本語](README.ja.md)

Use the [standard API index](../docs/reference/stdlib-api/README.md) to find features available in Reml. Each provider maintains its implementations and tests.

| Provider | Contents |
| --- | --- |
| [Base library](base/README.md) | Declarations and reference for `base`, which the standard library is built on |
| [Standard library](std/README.md) | `std` declarations, implementations, examples, and tests. Review the [compatibility and maintenance criteria](std/maintenance.md) before making changes. |
| [Official packages](packages/) | Reml code for [3D scenes](packages/reml-3d/README.md), [glTF loading](packages/reml-gltf/README.md), [games](packages/reml-game/), and [audio](packages/reml-sound/README.md) |
| [Official plugins](plugins/official-plugins-overview.md) | Extensions and their requirements |
| [External libraries](vendor/README.md) | Origins, versions, and build steps for the `vendor` libraries used for audio, drawing, accessibility, and text layout |
| [Native libraries](native/README.md) | Components written in C, [origins and versions](native/sync/README.md), licenses, and tests |

See [parsing](std/parse/README.md) for results by execution mode. For audio, review the [standard operations and capabilities](std/audio/reference.md) and [tests that need no device](std/audio/README.md).
