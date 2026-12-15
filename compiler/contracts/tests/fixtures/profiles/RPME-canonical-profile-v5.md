# reml.canonical / 5

| entry | role | canonical | compatibility |
| --- | --- | --- | --- |
| `attribute.callconv` | `AttributeName` | `callconv` |  |
| `attribute.dsl-export.requires-capabilities` | `AttributeArgumentName` | `requires_capabilities` |  |
| `call.inherent.associated-function` | `InherentAssociatedFunctionCall` | `Type.function(...)` |  |
| `call.inherent.method` | `InherentMethodCall` | `receiver.method(...)` |  |
| `call.trait.associated-function` | `TraitAssociatedFunctionCall` | `Trait.function(...)` |  |
| `call.trait.method` | `TraitMethodCall` | `Trait.method(receiver, ...)` |  |
| `declaration.module-owned` | `DeclarationOwnership` | `module path + simple declaration` |  |
| `formatter.status.canonical` | `FormatterResultStatus` | `canonical` |  |
| `formatter.status.failed` | `FormatterResultStatus` | `failed` |  |
| `formatter.status.normalization-only` | `FormatterResultStatus` | `normalization_only` |  |
| `formatter.status.unchanged` | `FormatterResultStatus` | `unchanged` |  |
| `import.static-items.grouped` | `StaticItemImport` | `use module.path.{item, item as alias}` |  |
| `path.anchor.builtin` | `PathAnchor` | `std` | builtin |
| `path.anchor.package` | `PathAnchor` | `package(Alias)` |  |
| `path.anchor.root` | `PathAnchor` | `package` | root |
| `path.anchor.self` | `PathAnchor` | `self` |  |
| `path.anchor.super` | `PathAnchor` | `super` |  |
| `path.effect.operation` | `EffectOperationSeparator` | `perform effect.path::operation(args)` |  |
| `path.generic-type.owner` | `GenericTypeOwner` | `type(Generic<Type>).item` | type(Type)::item |
| `path.module.descend` | `ModuleDescendSeparator` | `.` |  |
| `path.runtime.member` | `RuntimeMemberSeparator` | `.` |  |
| `path.static.slot` | `StaticSlotSeparator` | `.` | ::, :: |
| `path.witness.owner` | `WitnessOwner` | `via(Trait for Type)::item` |  |
| `profile.mode.default` | `ProfileMode` | `default` |  |
| `syntax.assignment.reassignment` | `AssignmentOperator` | `=` |  |
| `syntax.effect.invocation` | `EffectInvocationKeyword` | `perform` |  |
| `syntax.match.guard` | `MatchGuardKeyword` | `when` |  |
| `syntax.record.literal-field` | `RecordLiteralFieldSeparator` | `:` |  |
| `type.c-ptr-diff` | `BuiltinTypeName` | `CPtrDiff` |  |
| `type.c-size` | `BuiltinTypeName` | `CSize` |  |
| `type.float` | `BuiltinTypeName` | `Float` |  |
| `type.float32` | `BuiltinTypeName` | `Float32` |  |
| `type.float64` | `BuiltinTypeName` | `Float64` |  |
| `type.int` | `BuiltinTypeName` | `Int` |  |
| `type.int16` | `BuiltinTypeName` | `Int16` |  |
| `type.int32` | `BuiltinTypeName` | `Int32` |  |
| `type.int64` | `BuiltinTypeName` | `Int64` |  |
| `type.int8` | `BuiltinTypeName` | `Int8` |  |
| `type.memory-address` | `BuiltinTypeName` | `MemoryAddress` |  |
| `type.memory-layout` | `BuiltinTypeName` | `MemoryLayout<T>` |  |
| `type.memory-offset` | `BuiltinTypeName` | `MemoryOffset` |  |
| `type.memory-size` | `BuiltinTypeName` | `MemorySize` |  |
| `type.str` | `BuiltinTypeName` | `Str` |  |
| `type.uint` | `BuiltinTypeName` | `UInt` |  |
| `type.uint16` | `BuiltinTypeName` | `UInt16` |  |
| `type.uint32` | `BuiltinTypeName` | `UInt32` |  |
| `type.uint64` | `BuiltinTypeName` | `UInt64` |  |
| `type.uint8` | `BuiltinTypeName` | `UInt8` |  |

## manual / semantic migration

- `compat.declaration.conductor` (`DeclarationOwnership`): `conductor name { ... }`
- `compat.path.implicit-domain` (`PathAnchor`): `use module.path`
- `compat.path.leading-colons` (`PathAnchor`): `::`
- `compat.path.module-import-anchor` (`PathAnchor`): `module self.path`
- `compat.path.module-leading-colons` (`PathAnchor`): `module ::path`
