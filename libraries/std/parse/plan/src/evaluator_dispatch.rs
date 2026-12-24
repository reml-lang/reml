//! Evaluation setup and declarative node dispatch. Node handlers implement semantics and decide when recovery applies.

use crate::{
    backtracking, observe_trace, recovery_block::BlockRecoverySpec, CallbackHost, Evaluator,
    NodeId, PlanNode, RecoverySpec, Reply,
};

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_inner(&mut self, node: NodeId, start: usize, depth: usize) -> Reply {
        let index = match self.prepare_node(node, start, depth) {
            Ok(index) => index,
            Err(reply) => return reply,
        };
        self.dispatch_node(node, index, start, depth)
    }
    pub(super) fn prepare_node(
        &mut self,
        node: NodeId,
        start: usize,
        depth: usize,
    ) -> Result<usize, Reply> {
        self.step(start, depth)?;
        if self.limits.public_limits.is_some() {
            self.metrics.ast_node_count = self.metrics.ast_node_count.saturating_add(1);
            if self.metrics.ast_node_count > self.limits.max_ast_nodes {
                return Err(self.budget_failure(
                    "parser.budget.ast_nodes",
                    "max_ast_nodes",
                    self.metrics.ast_node_count,
                    start,
                ));
            }
        }
        let Some(index) = node.index() else {
            return Err(self.resource("parse.plan.node_out_of_bounds", start));
        };
        if self.observation_active {
            observe_trace(node, self.plan.nodes[index].operation_name(), start, depth);
        }

        Ok(index)
    }
    fn dispatch_node(&mut self, node: NodeId, index: usize, start: usize, depth: usize) -> Reply {
        match &self.plan.nodes[index] {
            PlanNode::RuleRef { rule } => self.eval_rule_ref(rule, start, depth),
            PlanNode::Literal { text } => self.eval_text_literal(text, start),
            PlanNode::NestedDelimited { open, close } => {
                self.eval_nested_delimited(open, close, start)
            }
            PlanNode::Identifier => self.eval_identifier(start),
            PlanNode::LineComment { prefix } => self.eval_line_comment(prefix, start),
            PlanNode::BlockComment { open, close } => {
                self.eval_block_comment(open, close, start)
            }
            PlanNode::CaseInsensitiveLiteral { text } => {
                self.eval_case_insensitive_literal(text, start)
            }
            PlanNode::ByteAny => self.eval_byte_range(0, u8::MAX, "byte", start),
            PlanNode::ByteLiteral { byte } => {
                self.eval_byte_range(*byte, *byte, format!("byte 0x{byte:02x}"), start)
            }
            PlanNode::ByteRange { min, max } => {
                self.eval_byte_range(*min, *max, format!("byte 0x{min:02x}..0x{max:02x}"), start)
            }
            PlanNode::TakeBytes { length } => self.eval_take_bytes(*length, start),
            PlanNode::Unsigned { width, endian } => self.eval_unsigned(*width, *endian, start),
            PlanNode::Signed { width, endian } => self.eval_signed(*width, *endian, start),
            PlanNode::UnsignedWide { width, endian } => {
                self.eval_unsigned_wide(*width, *endian, start)
            }
            PlanNode::BitFields {
                widths,
                order,
                require_zero_padding,
            } => self.eval_bit_fields(widths, *order, *require_zero_padding, start),
            PlanNode::BitPattern {
                bytes,
                width,
                order,
            } => self.eval_bit_pattern(bytes, *width, *order, start),
            PlanNode::Varint { max_bytes, output } => self.eval_varint(*max_bytes, *output, start),
            PlanNode::ZigZag { max_bytes } => self.eval_zig_zag(*max_bytes, start),
            PlanNode::Magic { bytes } => self.eval_magic(bytes, start),
            PlanNode::Crc32 {
                payload_length,
                endian,
            } => self.eval_crc32(*payload_length, *endian, start),
            PlanNode::RemainingBytes => self.eval_remaining_bytes(start),
            PlanNode::LengthPrefixed {
                prefix_width,
                endian,
                max_length,
                child,
            } => {
                self.eval_length_prefixed(*prefix_width, *endian, *max_length, *child, start, depth)
            }
            PlanNode::Integer { radix, output } => self.eval_integer(*radix, *output, start),
            PlanNode::Float => self.eval_float(start),
            PlanNode::IntegerAuto => self.eval_integer_auto(start),
            PlanNode::StringLiteral { kind } => self.eval_string_literal(kind, start),
            PlanNode::CharLiteral => self.eval_char_literal(start),
            PlanNode::Item => self.eval_item(start),
            PlanNode::CharSet { chars, negated } => self.eval_char_set(chars, *negated, start),
            PlanNode::Satisfy { callback, expected } => {
                self.eval_satisfy(callback, expected, start)
            }
            PlanNode::TokenAny => self.eval_token_any(start),
            PlanNode::TokenKind { kind } => self.eval_token_kind(*kind, start),
            PlanNode::TokenLexeme { text } => self.eval_token_lexeme(text, start),
            PlanNode::TokenViewAny => self.eval_token_view_any(start),
            PlanNode::TokenViewKind { kind } => self.eval_token_view_kind(*kind, start),
            PlanNode::TokenViewLexeme { text } => self.eval_token_view_lexeme(text, start),
            PlanNode::TokenDecode { child, callback } => {
                self.eval_token_decode(*child, callback, start, depth)
            }
            PlanNode::TokenPosition => self.eval_token_position(start),
            PlanNode::Boundary { kind } => self.eval_text_boundary(*kind, start),
            PlanNode::LineEnding => self.eval_line_ending(start),
            PlanNode::Column => self.eval_column(start),
            PlanNode::Indent { column, relation } => self.eval_indent(*column, *relation, start),
            PlanNode::Layout { profile } => self.configure_layout(profile, start),
            PlanNode::LayoutToken { profile, token } => {
                self.eval_layout_token(profile, token, start)
            }
            PlanNode::Peek => self.eval_peek(start),
            PlanNode::Whitespace { class, min } => self.eval_whitespace(*class, *min, start),
            PlanNode::TakeText { bytes } => self.eval_take_text(*bytes, start),
            PlanNode::TakeCodepoints { count } => self.eval_take_codepoints(*count, start),
            PlanNode::TakeWhile { callback, min } => self.eval_take_while(callback, *min, start),
            PlanNode::Till { end } => self.eval_till(*end, start, depth),
            PlanNode::SyncTo { sync } => self.eval_sync_to(*sync, start, depth),
            PlanNode::Grapheme => self.eval_grapheme(start),
            PlanNode::UnicodeClass { value, ranges, .. } => {
                self.eval_unicode_class(value, ranges, start)
            }
            PlanNode::ForbidBidiControls => self.eval_forbid_bidi_controls(start),
            PlanNode::Position => self.eval_position(start),
            PlanNode::Value { value } => Reply::success(value.clone(), start, start),
            PlanNode::Fail { diagnostic } => {
                Reply::failure(diagnostic.as_ref().clone(), start, start)
            }
            PlanNode::Constant { index } => {
                Reply::success(self.plan.constants[*index as usize].clone(), start, start)
            }
            PlanNode::Then { left, right } => self.eval_then(*left, *right, start, depth),
            PlanNode::SkipLeft { left, right } => self.eval_skip_left(*left, *right, start, depth),
            PlanNode::SkipRight { left, right } => {
                self.eval_skip_right(*left, *right, start, depth)
            }
            PlanNode::Choice { alternatives } => self.eval_choice(alternatives, start, depth),
            PlanNode::Attempt { child } => self.eval_attempt(*child, start, depth),
            PlanNode::Optional { child } => self.eval_optional(*child, start, depth),
            PlanNode::Lookahead { child } => self.eval_lookahead(*child, start, depth),
            PlanNode::NotFollowedBy { child, expected } => {
                self.eval_not_followed_by(*child, expected, start, depth)
            }
            PlanNode::Commit => backtracking::committed(start),
            PlanNode::Cut { child } => self.eval_cut(*child, start, depth),
            PlanNode::Label { child, expected } => {
                self.eval_label(node, *child, expected, start, depth)
            }
            PlanNode::Context { child, name } => self.eval_context(*child, name, start, depth),
            PlanNode::Map { child, callback } => self.eval_map(*child, callback, start, depth),
            PlanNode::Repeat {
                child,
                min,
                max,
                discard,
            } => self.eval_repeat(*child, *min, *max, *discard, start, depth),
            PlanNode::ManyTill { item, end } => self.eval_many_till(*item, *end, start, depth),
            PlanNode::Chain {
                term,
                operator,
                associativity,
            } => self.eval_chain(*term, *operator, *associativity, start, depth),
            PlanNode::UnaryOperators {
                term,
                prefix,
                postfix,
            } => self.eval_unary_operators(*term, *prefix, *postfix, start, depth),
            PlanNode::TernaryOperators {
                term,
                head,
                branches,
            } => self.eval_ternary_operators(node, *term, *head, branches, start, depth),
            PlanNode::Separated {
                item,
                separator,
                min,
                allow_trailing,
            } => self.eval_separated(*item, *separator, *min, *allow_trailing, start, depth),
            PlanNode::RecoverDefault {
                child,
                until,
                value,
                context,
                strategy,
            } => self.eval_recover_if_enabled(
                *child,
                RecoverySpec {
                    until: *until,
                    value,
                    context,
                    strategy,
                },
                start,
                depth,
            ),
            PlanNode::RecoverBlock {
                child,
                open,
                close,
                value,
                context,
            } => self.eval_recover_block_if_enabled(
                *child,
                BlockRecoverySpec {
                    open: *open,
                    close: *close,
                    value,
                    context,
                },
                start,
                depth,
            ),
            PlanNode::Eof => self.eval_eof(start),
            PlanNode::Unknown => self.resource("parse.plan.unknown_operation", start),
        }
    }
}

#[cfg(test)]
#[path = "evaluator_dispatch_tests.rs"]
mod tests;
