(module
  (memory (export "memory") 1)
  (func (export "reml_plugin_abi_version") (result i32)
    i32.const 1)
  (func (export "plugin.echo") (param i32 i32) (result i32)
    local.get 1)
)
