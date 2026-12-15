//! Shared scalar type inspection for straight-line LLVM fragments.

use std::collections::BTreeMap;

pub(crate) fn llvm_instruction_result_type(template: &str) -> Option<String> {
    const SCALAR_OPS: &[&str] = &[
        "add", "sub", "mul", "udiv", "sdiv", "urem", "srem", "and", "or", "xor", "shl", "lshr",
        "ashr", "fadd", "fsub", "fmul", "fdiv", "frem",
    ];
    template.lines().rev().find_map(|line| {
        let rhs = line.split_once('=')?.1.trim();
        let mut tokens = rhs.split_whitespace();
        let opcode = tokens.next()?;
        if SCALAR_OPS.contains(&opcode) {
            // Opcode-specific flag validation is handled by LLVM itself.
            let tokens = tokens
                .skip_while(|token| {
                    matches!(
                        *token,
                        "nsw"
                            | "nuw"
                            | "exact"
                            | "disjoint"
                            | "fast"
                            | "nnan"
                            | "ninf"
                            | "nsz"
                            | "arcp"
                            | "contract"
                            | "afn"
                            | "reassoc"
                    )
                })
                .collect::<Vec<_>>();
            return llvm_type_from_tokens(&tokens, 0).map(|(ty, _)| ty);
        }
        if matches!(opcode, "icmp" | "fcmp") {
            return Some("i1".to_string());
        }
        if opcode == "load" {
            return tokens
                .next()
                .map(|token| token.trim_end_matches(',').to_string());
        }
        if matches!(
            opcode,
            "trunc"
                | "zext"
                | "sext"
                | "fptrunc"
                | "fpext"
                | "fptoui"
                | "fptosi"
                | "uitofp"
                | "sitofp"
                | "ptrtoint"
                | "inttoptr"
                | "bitcast"
                | "addrspacecast"
        ) {
            let tokens = rhs.split_whitespace().collect::<Vec<_>>();
            let to = tokens.iter().position(|token| *token == "to")?;
            return llvm_type_from_tokens(&tokens, to + 1).map(|(ty, _)| ty);
        }
        None
    })
}

pub(crate) fn llvm_placeholder_types(template: &str) -> BTreeMap<usize, String> {
    let mut result = BTreeMap::new();
    for line in template.lines() {
        let tokens = line.split_whitespace().collect::<Vec<_>>();
        let mut current_type: Option<String> = None;
        let mut index = 0;
        while index < tokens.len() {
            let clean = tokens[index].trim_matches(|ch: char| matches!(ch, '[' | ']' | ','));
            if let Some((ty, consumed)) = llvm_type_from_tokens(&tokens, index) {
                current_type = Some(ty);
                index += consumed;
                continue;
            }
            if let Some(placeholder) = clean.strip_prefix('$').and_then(|raw| raw.parse().ok()) {
                if let Some(ty) = current_type.clone() {
                    result.insert(placeholder, ty);
                }
            }
            index += 1;
        }
    }
    result
}

fn llvm_type_from_tokens(tokens: &[&str], index: usize) -> Option<(String, usize)> {
    let token = tokens
        .get(index)?
        .trim_matches(|ch: char| matches!(ch, '[' | ']' | ','));
    if token == "ptr" {
        let address_space = tokens
            .get(index + 1)
            .map(|next| next.trim_matches(|ch: char| matches!(ch, '[' | ']' | ',')))
            .filter(|next| next.starts_with("addrspace(") && next.ends_with(')'));
        return Some(match address_space {
            Some(space) => (format!("ptr {space}"), 2),
            None => ("ptr".to_string(), 1),
        });
    }
    is_llvm_scalar_type_token(token).then(|| (token.to_string(), 1))
}

fn is_llvm_scalar_type_token(token: &str) -> bool {
    matches!(token, "half" | "float" | "double")
        || token
            .strip_prefix('i')
            .is_some_and(|bits| !bits.is_empty() && bits.bytes().all(|byte| byte.is_ascii_digit()))
}
