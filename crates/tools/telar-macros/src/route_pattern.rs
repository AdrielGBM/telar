//! The pattern of a route's address: `/products/:id`, whose literal segments an address repeats and whose names it fills.

use std::cmp::Ordering;

use proc_macro2::Span;
use syn::{Ident, LitStr};

#[derive(Clone)]
pub enum Part {
    Literal(String),
    /// `:name`, one segment.
    One(Ident),
    /// `:name..`, every segment left.
    Rest(Ident),
}

/// Where the parts of a pattern stop.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// At the end of the address.
    Whole,
    /// Where the address of a nested route begins.
    Prefix,
}

#[derive(Clone)]
pub struct Pattern {
    pub text: LitStr,
    pub parts: Vec<Part>,
    pub reach: Reach,
}

impl Pattern {
    pub fn parse(text: LitStr, reach: Reach) -> syn::Result<Self> {
        let written = text.value();
        let refused = |message: String| Err(syn::Error::new(text.span(), message));
        let Some(path) = written.strip_prefix('/') else {
            return refused(format!("a pattern starts at the root: `/{written}`"));
        };
        if let Some(mark) = written.chars().find(|c| matches!(c, '?' | '#' | '%')) {
            return refused(format!(
                "a pattern is a path as the app reads it, with no `{mark}`: parameters stand in a `#[params]` field, and a segment is written decoded"
            ));
        }
        let mut parts: Vec<Part> = Vec::new();
        let segments = path.split('/').filter(|_| !path.is_empty());
        for segment in segments {
            if let Some(Part::Rest(name)) = parts.last() {
                return refused(format!(
                    "`:{name}..` takes every segment left, so nothing follows it"
                ));
            }
            let part = match segment.strip_prefix(':') {
                None if segment.is_empty() => {
                    return refused("a pattern has no empty segment, nor a `/` at its end".into());
                }
                None => Part::Literal(segment.to_owned()),
                Some(name) => {
                    let (name, is_rest) = match name.strip_suffix("..") {
                        Some(name) => (name, true),
                        None => (name, false),
                    };
                    let Some(name) = ident(name, text.span()) else {
                        return refused(format!("`:{name}` names no field"));
                    };
                    match is_rest {
                        true => Part::Rest(name),
                        false => Part::One(name),
                    }
                }
            };
            if let (Reach::Prefix, Part::Rest(name)) = (reach, &part) {
                return refused(format!(
                    "`:{name}..` would leave the nested route no address of its own"
                ));
            }
            if let Some(name) = part.name()
                && parts
                    .iter()
                    .filter_map(Part::name)
                    .any(|other| other == name)
            {
                return refused(format!("`:{name}` is named twice"));
            }
            parts.push(part);
        }
        Ok(Self { text, parts, reach })
    }

    pub fn names(&self) -> impl Iterator<Item = &Ident> {
        self.parts.iter().filter_map(Part::name)
    }

    /// Orders what one address may match in more than one way: segment by segment, one that ends there first, then a literal, a name, a nested route and the rest.
    pub fn precedence(&self, other: &Self) -> Ordering {
        let ranks = |pattern: &Self| -> Vec<u8> {
            let parts = pattern.parts.iter().map(|part| match part {
                Part::Literal(_) => 1,
                Part::One(_) => 2,
                Part::Rest(_) => 4,
            });
            let end = match pattern.reach {
                Reach::Whole => 0,
                Reach::Prefix => 3,
            };
            parts.chain([end]).collect()
        };
        ranks(self).cmp(&ranks(other))
    }

    /// Whether both match the same addresses, whatever their names are called.
    pub fn is_same_shape(&self, other: &Self) -> bool {
        self.reach == other.reach
            && self.parts.len() == other.parts.len()
            && self
                .parts
                .iter()
                .zip(&other.parts)
                .all(|(a, b)| match (a, b) {
                    (Part::Literal(a), Part::Literal(b)) => a == b,
                    (Part::One(_), Part::One(_)) | (Part::Rest(_), Part::Rest(_)) => true,
                    _ => false,
                })
    }
}

impl Part {
    fn name(&self) -> Option<&Ident> {
        match self {
            Part::Literal(_) => None,
            Part::One(name) | Part::Rest(name) => Some(name),
        }
    }
}

fn ident(name: &str, span: Span) -> Option<Ident> {
    let mut ident: Ident = syn::parse_str(name)
        .or_else(|_| syn::parse_str(&format!("r#{name}")))
        .ok()?;
    ident.set_span(span);
    Some(ident)
}

#[cfg(test)]
#[path = "route_pattern.test.rs"]
mod tests;
