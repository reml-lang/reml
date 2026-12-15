use super::super::{boolean, render_template_value};
use super::{Failure, Operation, Output, Template};
use std::collections::HashMap;
use std::ffi::c_void;
use std::ops::Range;
use std::vec::IntoIter;

struct Loop<'a> {
    binding: &'a str,
    value: *mut c_void,
    remaining: IntoIter<*mut c_void>,
}

impl Template {
    /// The caller keeps the context values and their descendants alive during this call.
    pub(in crate::official_text) unsafe fn render(
        &self,
        values: &HashMap<String, *mut c_void>,
        output: &mut Output,
        launch: u64,
    ) -> Result<(), Failure> {
        let mut loops = Vec::new();
        let mut pc = 0;
        while let Some(instruction) = self.instructions.get(pc) {
            let span = &instruction.span;
            pc += 1;
            match &instruction.operation {
                Operation::Literal => output.literal(&self.source[span.clone()])?,
                Operation::Value { name, filters } => {
                    let mut value = lookup(values, &loops, &self.source[name.clone()], span)?;
                    let mut filtered = None;
                    for call in filters {
                        let arguments = call
                            .arguments
                            .iter()
                            .map(|argument| {
                                lookup(values, &loops, &self.source[argument.clone()], argument)
                            })
                            .collect::<Result<Vec<_>, _>>()?;
                        let next = unsafe {
                            self.filters
                                .apply(call, &self.source, value, &arguments, launch)?
                        };
                        value = next.as_ptr();
                        filtered = Some(next);
                    }
                    unsafe { render_template_value(value, 0, self.max_depth, output)? };
                    drop(filtered);
                }
                Operation::If { name, skip } => {
                    let value = lookup(values, &loops, name, span)?;
                    let condition = unsafe { crate::reml_is_ctor_tag(value, 1) }
                        .then(|| unsafe { boolean(crate::reml_adt_payload(value)) })
                        .flatten()
                        .ok_or_else(|| type_error(name, "Bool", span))?;
                    if !condition {
                        pc = *skip;
                    }
                }
                Operation::For {
                    binding,
                    name,
                    skip,
                } => {
                    let value = lookup(values, &loops, name, span)?;
                    if !unsafe { crate::reml_is_ctor_tag(value, 6) } {
                        return Err(type_error(name, "List", span));
                    }
                    let list = unsafe { crate::reml_adt_payload(value) };
                    if !list.is_null()
                        && !matches!(
                            unsafe { crate::reml_get_type_tag(list) },
                            crate::REML_TAG_LIST | crate::REML_TAG_ARRAY
                        )
                    {
                        return Err(type_error(name, "List", span));
                    }
                    let mut remaining =
                        unsafe { crate::runtime_collect_ptr_list(list) }.into_iter();
                    if let Some(value) = remaining.next() {
                        loops.push(Loop {
                            binding,
                            value,
                            remaining,
                        });
                    } else {
                        pc = *skip;
                    }
                }
                Operation::Jump(target) => pc = *target,
                Operation::Next(target) => {
                    let frame = loops.last_mut().expect("compiled loop frame");
                    if let Some(value) = frame.remaining.next() {
                        frame.value = value;
                        pc = *target;
                    } else {
                        loops.pop();
                    }
                }
            }
        }
        Ok(())
    }
}

fn lookup(
    values: &HashMap<String, *mut c_void>,
    loops: &[Loop<'_>],
    name: &str,
    span: &Range<usize>,
) -> Result<*mut c_void, Failure> {
    loops
        .iter()
        .rev()
        .find(|frame| frame.binding == name)
        .map(|frame| frame.value)
        .or_else(|| values.get(name).copied())
        .ok_or_else(|| {
            Failure::at(
                "official.text.template.missing_value",
                format!("missing template value: {name}"),
                span.clone(),
            )
        })
}

fn type_error(name: &str, expected: &str, span: &Range<usize>) -> Failure {
    Failure::at(
        "official.text.template.control_type",
        format!("制御ブロックの `{name}` には TemplateValue.{expected} が必要です。"),
        span.clone(),
    )
}
