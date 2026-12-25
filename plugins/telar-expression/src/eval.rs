//! The evaluator: a checked tree and a [`Resolver`] into an [`ExpressionValue`], or an [`Error`] — never a panic.

use crate::compile::{Arithmetic, Comparison, Node, NodeKind};
use crate::registry::Arguments;
use crate::{Budget, CallError, Error, ErrorCode, ExpressionValue, Resolver, SourceRange};

pub(crate) fn evaluate(
    node: &Node,
    resolver: &dyn Resolver,
    budget: &Budget,
) -> Result<ExpressionValue, Error> {
    let span = node.span;
    Ok(match &node.kind {
        NodeKind::Literal(value) => value.clone(),
        NodeKind::List(items) => {
            budget
                .charge(items.len().saturating_mul(size_of::<ExpressionValue>()))
                .map_err(|error| refused(span, error))?;
            ExpressionValue::List(
                items
                    .iter()
                    .map(|item| evaluate(item, resolver, budget))
                    .collect::<Result<_, _>>()?,
            )
        }
        NodeKind::Reference(reference, ty) => {
            let value = resolver
                .read(reference)
                .map_err(|error| Error::evaluation(span, ErrorCode::Host(error)))?;
            if !value.conforms_to(ty) {
                let code = match value {
                    ExpressionValue::Number(_) => ErrorCode::ReferenceNotFinite {
                        reference: reference.clone(),
                        declared: ty.clone(),
                    },
                    _ => ErrorCode::ReferenceType {
                        reference: reference.clone(),
                        declared: ty.clone(),
                        found: value.type_of(),
                    },
                };
                return Err(Error::evaluation(span, code));
            }
            value
        }
        NodeKind::Negate(inner) => ExpressionValue::Number(-number(inner, resolver, budget)?),
        NodeKind::Not(inner) => ExpressionValue::Bool(!boolean(inner, resolver, budget)?),
        NodeKind::Hundredth(inner) => {
            ExpressionValue::Number(number(inner, resolver, budget)? / 100.0)
        }
        NodeKind::Arithmetic(op, left, right) => {
            let left = number(left, resolver, budget)?;
            let divisor_span = right.span;
            let right = number(right, resolver, budget)?;
            let result = match op {
                Arithmetic::Add => left + right,
                Arithmetic::Subtract => left - right,
                Arithmetic::Multiply => left * right,
                Arithmetic::Divide if right == 0.0 => {
                    return Err(Error::evaluation(divisor_span, ErrorCode::DivisionByZero));
                }
                Arithmetic::Divide => left / right,
                Arithmetic::Power => left.powf(right),
            };
            ExpressionValue::Number(finite(result, span)?)
        }
        NodeKind::Relative {
            subtract,
            base,
            percent,
        } => {
            let base = number(base, resolver, budget)?;
            let change = base * number(percent, resolver, budget)?;
            let result = if *subtract {
                base - change
            } else {
                base + change
            };
            ExpressionValue::Number(finite(result, span)?)
        }
        NodeKind::Concat(left, right) => {
            let left = evaluate(left, resolver, budget)?;
            let right = evaluate(right, resolver, budget)?;
            let (Some(left), Some(right)) = (left.as_text(), right.as_text()) else {
                return Err(mistyped(span));
            };
            budget
                .charge(left.len().saturating_add(right.len()))
                .map_err(|error| refused(span, error))?;
            ExpressionValue::text(format!("{left}{right}"))
        }
        NodeKind::Compare(comparison, left, right) => {
            let left = evaluate(left, resolver, budget)?;
            let right = evaluate(right, resolver, budget)?;
            let ordering = match (&left, &right) {
                (ExpressionValue::Number(a), ExpressionValue::Number(b)) => a.partial_cmp(b),
                (ExpressionValue::Text(a), ExpressionValue::Text(b)) => Some(a.cmp(b)),
                _ => None,
            }
            .ok_or_else(|| mistyped(span))?;
            ExpressionValue::Bool(match comparison {
                Comparison::Less => ordering.is_lt(),
                Comparison::LessEqual => ordering.is_le(),
                Comparison::Greater => ordering.is_gt(),
                Comparison::GreaterEqual => ordering.is_ge(),
            })
        }
        NodeKind::Equal {
            negate,
            left,
            right,
        } => {
            let equal = evaluate(left, resolver, budget)? == evaluate(right, resolver, budget)?;
            ExpressionValue::Bool(equal != *negate)
        }
        NodeKind::And(left, right) => ExpressionValue::Bool(
            boolean(left, resolver, budget)? && boolean(right, resolver, budget)?,
        ),
        NodeKind::Or(left, right) => ExpressionValue::Bool(
            boolean(left, resolver, budget)? || boolean(right, resolver, budget)?,
        ),
        NodeKind::If {
            condition,
            then,
            otherwise,
        } => {
            if boolean(condition, resolver, budget)? {
                evaluate(then, resolver, budget)?
            } else {
                evaluate(otherwise, resolver, budget)?
            }
        }
        NodeKind::Call {
            name,
            implementation,
            returns,
            arguments,
        } => {
            let values = arguments
                .iter()
                .map(|argument| evaluate(argument, resolver, budget))
                .collect::<Result<Vec<_>, _>>()?;
            let value = implementation(Arguments::new(&values, budget)).map_err(|error| {
                let at = error
                    .argument
                    .and_then(|index| arguments.get(index))
                    .map_or(span, |argument| argument.span);
                Error::evaluation(at, error.code)
            })?;
            if !value.conforms_to(returns) {
                let code = match value {
                    ExpressionValue::Number(_) => ErrorCode::NoFiniteResult { name: name.clone() },
                    _ => ErrorCode::ResultType {
                        name: name.clone(),
                        declared: returns.clone(),
                        found: value.type_of(),
                    },
                };
                return Err(Error::evaluation(span, code));
            }
            value
        }
        NodeKind::Invalid => return Err(mistyped(span)),
    })
}

fn number(node: &Node, resolver: &dyn Resolver, budget: &Budget) -> Result<f64, Error> {
    evaluate(node, resolver, budget)?
        .as_number()
        .ok_or_else(|| mistyped(node.span))
}

fn boolean(node: &Node, resolver: &dyn Resolver, budget: &Budget) -> Result<bool, Error> {
    evaluate(node, resolver, budget)?
        .as_bool()
        .ok_or_else(|| mistyped(node.span))
}

fn finite(result: f64, span: SourceRange) -> Result<f64, Error> {
    if result.is_finite() {
        Ok(result)
    } else if result.is_nan() {
        Err(Error::evaluation(span, ErrorCode::NoRealResult))
    } else {
        Err(Error::evaluation(span, ErrorCode::ResultTooLarge))
    }
}

fn refused(span: SourceRange, error: CallError) -> Error {
    Error::evaluation(span, error.code)
}

fn mistyped(span: SourceRange) -> Error {
    Error::evaluation(span, ErrorCode::MistypedValue)
}

#[cfg(test)]
#[path = "eval.test.rs"]
mod tests;
