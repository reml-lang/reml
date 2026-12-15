//! Formats snapshot records and their existing byte representation without retaining input, validation, or code generation state.
use super::{BackendDiffSnapshot, BackendFunctionRecord};
use crate::codegen::GeneratedFunction;

impl BackendFunctionRecord {
    /// Builds a diff record from a generated function.
    pub(super) fn from_generated(func: &GeneratedFunction) -> Self {
        Self {
            name: func.name.clone(),
            return_layout: func.layout.description.clone(),
            calling_conv: func.calling_conv.clone(),
            attributes: func.attributes.clone(),
            lowered_calls: func
                .lowered_calls
                .iter()
                .map(|call| call.describe())
                .collect(),
            branch_plans: func.branch_plans.clone(),
            basic_blocks: func
                .basic_blocks
                .iter()
                .map(|block| block.describe_llvm())
                .collect(),
            llvm_blocks: func
                .llvm_blocks
                .iter()
                .map(|block| block.describe())
                .collect(),
            llvm_instruction_debug_expr_ids: func
                .located_llvm_blocks
                .iter()
                .flat_map(|block| {
                    block
                        .instrs
                        .iter()
                        .map(|instr| instr.debug_expr_id)
                        .chain(std::iter::once(block.terminator_debug_expr_id))
                })
                .collect(),
            llvm_ir: func.llvm_ir.clone(),
        }
    }
}

impl BackendDiffSnapshot {
    /// Escapes quotation marks for a JSON string.
    fn quote(value: &str) -> String {
        value.replace('\\', "\\\\").replace('"', "\\\"")
    }

    /// Formats a JSON array as a string.
    fn array_of_strings(values: &[String], indent: &str) -> String {
        let mut buf = String::new();
        buf.push('[');
        if !values.is_empty() {
            buf.push('\n');
            for (idx, value) in values.iter().enumerate() {
                buf.push_str(indent);
                buf.push_str("  \"");
                buf.push_str(&Self::quote(value));
                buf.push('"');
                if idx + 1 != values.len() {
                    buf.push(',');
                }
                buf.push('\n');
            }
            buf.push_str(indent);
        }
        buf.push(']');
        buf
    }

    /// Formats a function record as a JSON object.
    fn function_record_json(&self, record: &BackendFunctionRecord, indent: &str) -> String {
        let mut buf = String::new();
        buf.push_str("{\n");
        Self::write_record_identity(&mut buf, record, indent);
        Self::write_record_lists(&mut buf, record, indent);
        Self::write_record_ir(&mut buf, record, indent);
        buf
    }
    fn write_record_identity(buf: &mut String, record: &BackendFunctionRecord, indent: &str) {
        buf.push_str(indent);
        buf.push_str("  \"name\": \"");
        buf.push_str(&Self::quote(&record.name));
        buf.push_str("\",\n");
        buf.push_str(indent);
        buf.push_str("  \"return_layout\": \"");
        buf.push_str(&Self::quote(&record.return_layout));
        buf.push_str("\",\n");
        buf.push_str(indent);
        buf.push_str("  \"calling_conv\": \"");
        buf.push_str(&Self::quote(&record.calling_conv));
        buf.push_str("\",\n");
    }

    fn write_record_lists(buf: &mut String, record: &BackendFunctionRecord, indent: &str) {
        buf.push_str(indent);
        buf.push_str("  \"attributes\": ");
        buf.push_str(&Self::array_of_strings(
            &record.attributes,
            &(indent.to_string() + "  "),
        ));
        buf.push_str(",\n");
        buf.push_str(indent);
        buf.push_str("  \"ffi_calls\": ");
        buf.push_str(&Self::array_of_strings(
            &record.lowered_calls,
            &(indent.to_string() + "  "),
        ));
        buf.push_str(",\n");
        buf.push_str(indent);
        buf.push_str("  \"match_branches\": ");
        buf.push_str(&Self::array_of_strings(
            &record.branch_plans,
            &(indent.to_string() + "  "),
        ));
        buf.push_str(",\n");
        buf.push_str(indent);
        buf.push_str("  \"basic_blocks\": ");
        buf.push_str(&Self::array_of_strings(
            &record.basic_blocks,
            &(indent.to_string() + "  "),
        ));
        buf.push_str(",\n");
        buf.push_str(indent);
        buf.push_str("  \"llvm_blocks\": ");
        buf.push_str(&Self::array_of_strings(
            &record.llvm_blocks,
            &(indent.to_string() + "  "),
        ));
        buf.push_str(",\n");
    }

    fn write_record_ir(buf: &mut String, record: &BackendFunctionRecord, indent: &str) {
        buf.push_str(indent);
        buf.push_str("  \"llvm_ir\": \"");
        buf.push_str(&Self::quote(&record.llvm_ir));
        buf.push_str("\"\n");
        buf.push('\n');
        buf.push_str(indent);
        buf.push('}');
    }

    /// Returns the log as JSON.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::BackendDiffSnapshot;
    ///
    /// let snapshot = BackendDiffSnapshot {
    ///     module_name: "demo".to_string(),
    ///     target_triple: "x86_64-unknown-linux-gnu".to_string(),
    ///     backend_abi: "system_v".to_string(),
    ///     data_layout: "e-m:e".to_string(),
    ///     windows_toolchain: None,
    ///     llvm_decls: vec![],
    ///     llvm_globals: vec![],
    ///     functions: vec![],
    ///     diagnostics: vec![],
    ///     lowering_diagnostics: vec![],
    ///     audit_entries: vec![],
    ///     bridge_metadata: vec![],
    ///     c_abi_source: None,
    ///     passed: true,
    /// };
    /// let json = snapshot.to_pretty_json();
    /// assert!(json.contains("\"module\""));
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned value.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - It is immutable through shared references and can be shared safely between threads.
    pub fn to_pretty_json(&self) -> String {
        let mut buf = String::new();
        buf.push_str("{\n");
        Self::write_target_header(&mut buf, self);
        Self::write_module_symbols(&mut buf, self);
        Self::write_functions(&mut buf, self);
        Self::write_diagnostics(&mut buf, self);
        Self::write_status(&mut buf, self);
        buf
    }
    fn write_target_header(buf: &mut String, snapshot: &Self) {
        buf.push_str("  \"module\": \"");
        buf.push_str(&Self::quote(&snapshot.module_name));
        buf.push_str("\",\n");
        buf.push_str("  \"target_triple\": \"");
        buf.push_str(&Self::quote(&snapshot.target_triple));
        buf.push_str("\",\n");
        buf.push_str("  \"backend_abi\": \"");
        buf.push_str(&Self::quote(&snapshot.backend_abi));
        buf.push_str("\",\n");
        buf.push_str("  \"data_layout\": \"");
        buf.push_str(&Self::quote(&snapshot.data_layout));
        buf.push_str("\",\n");
        if let Some(toolchain) = &snapshot.windows_toolchain {
            buf.push_str("  \"windows_toolchain\": \"");
            buf.push_str(&Self::quote(toolchain));
            buf.push_str("\",\n");
        }
    }

    fn write_module_symbols(buf: &mut String, snapshot: &Self) {
        buf.push_str("  \"llvm_decls\": ");
        buf.push_str(&Self::array_of_strings(&snapshot.llvm_decls, "  "));
        buf.push_str(",\n");
        buf.push_str("  \"llvm_globals\": ");
        buf.push_str(&Self::array_of_strings(&snapshot.llvm_globals, "  "));
        buf.push_str(",\n");
    }

    fn write_functions(buf: &mut String, snapshot: &Self) {
        buf.push_str("  \"functions\": [\n");
        for (index, function) in snapshot.functions.iter().enumerate() {
            buf.push_str("    ");
            buf.push_str(&snapshot.function_record_json(function, "    "));
            if index + 1 != snapshot.functions.len() {
                buf.push(',');
            }
            buf.push('\n');
        }
        buf.push_str("  ],\n");
    }

    fn write_diagnostics(buf: &mut String, snapshot: &Self) {
        buf.push_str("  \"diagnostics\": ");
        buf.push_str(&Self::array_of_strings(&snapshot.diagnostics, "  "));
        buf.push_str(",\n");
        buf.push_str("  \"lowering_diagnostics\": ");
        buf.push_str(
            &serde_json::to_string_pretty(&snapshot.lowering_diagnostics)
                .unwrap_or_else(|_| "[]".to_string()),
        );
        buf.push_str(",\n");
        buf.push_str("  \"audit_entries\": ");
        buf.push_str(&Self::array_of_strings(&snapshot.audit_entries, "  "));
        buf.push_str(",\n");
        buf.push_str("  \"bridge_metadata\": ");
        buf.push_str(&Self::array_of_strings(&snapshot.bridge_metadata, "  "));
        buf.push_str(",\n");
    }

    fn write_status(buf: &mut String, snapshot: &Self) {
        buf.push_str("  \"passed\": ");
        buf.push_str(if snapshot.passed { "true" } else { "false" });
        buf.push('\n');
        buf.push('}');
    }
}
