//! Detects reactive signals declared in the logic zone so the view generator knows which identifiers must be read with `.get()` inside closures.

use telar_project::naming::is_ident;

#[derive(Debug, Clone)]
/// A signal declared in `[logic]`: its name, its kind and the line it was declared on.
pub struct SignalInfo {
    /// The binding's name as written in `[logic]`.
    pub name: String,
    // Retained to drive future kind-specific codegen; every kind currently reads via `.get()`.
    #[allow(dead_code)]
    /// Which reactive primitive the binding is.
    pub kind: SignalKind,
    // 0-based within `logic_source.lines()`, so "declared above line j" is a comparison, not a re-parse.
    /// Zero-based line within the logic source where it was declared.
    pub line_index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Which reactive primitive a `[logic]` binding is.
pub enum SignalKind {
    RwSignal,
    Memo,
}

/// Every identifier the logic zone binds with a top-level `let`: the bindings a closure the view emits captures, and so may have to copy rather than move when another reader still needs them.
///
/// Only bindings at the zone's own indentation count — anything deeper belongs to a nested `fn` or block and is not in scope where the view is emitted. Destructuring patterns contribute every name they bind.
pub fn scan_locals(logic_source: &str) -> Vec<String> {
    let base = logic_source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or(0);

    // A binding of the generated scope, not of `[logic]`, and one a rebuilding closure must clone rather than move — `#[derive(Props)]` writes the `Clone` that allows it.
    let mut locals = vec!["props".to_string()];
    for raw in logic_source.lines() {
        if raw.trim().is_empty() || raw.len() - raw.trim_start().len() != base {
            continue;
        }
        let Some(rest) = raw.trim_start().strip_prefix("let ") else {
            continue;
        };
        let pattern = rest.split('=').next().unwrap_or("").trim_end_matches(';');
        for name in pattern_bindings(pattern) {
            if !locals.contains(&name) {
                locals.push(name);
            }
        }
    }
    locals
}

/// The identifiers a `let` pattern binds. A simple `name: Type` keeps only the name; anything with a destructuring delimiter yields every identifier in it, since telling a bound name from a path segment there needs a real parser and over-collecting only costs a shadowed token.
fn pattern_bindings(pattern: &str) -> Vec<String> {
    let destructures = pattern.contains(['(', '{', '[', ',']);
    let pattern = if destructures {
        pattern
    } else {
        pattern.split(':').next().unwrap_or("")
    };

    let mut names = Vec::new();
    for word in pattern.split(|c: char| !c.is_alphanumeric() && c != '_') {
        if matches!(word, "mut" | "ref" | "let" | "else" | "") || !is_ident(word) {
            continue;
        }
        if word.starts_with(|c: char| c.is_ascii_uppercase()) {
            continue;
        }
        names.push(word.to_string());
    }
    names
}

/// Scans the logic source for signal declarations and returns their names.
///
/// Recognized forms:
/// - `let NAME = signal(...)` or `signal::<T>(...)`
/// - `let NAME = memo(...)` or `memo::<T>(...)`
pub fn scan_signals(logic_source: &str) -> Vec<SignalInfo> {
    let mut signals = Vec::new();

    for (line_index, raw) in logic_source.lines().enumerate() {
        let line = raw.trim();
        let Some(rest) = line.strip_prefix("let ") else {
            continue;
        };

        let Some(assign) = assignment_at(rest) else {
            continue;
        };
        let binding = rest[..assign].trim();
        let expr = rest[assign + 1..].trim_start();

        let kind = if constructor_call(expr, "signal").is_some() {
            SignalKind::RwSignal
        } else if constructor_call(expr, "memo").is_some() {
            SignalKind::Memo
        } else {
            continue;
        };

        let name = binding
            .strip_prefix("mut ")
            .unwrap_or(binding)
            .split(':')
            .next()
            .unwrap_or("")
            .trim();
        if is_ident(name) {
            signals.push(SignalInfo {
                name: name.to_string(),
                kind,
                line_index,
            });
        }
    }

    signals
}

/// Rewrites a `let NAME = signal(EXPR)` logic line into `let NAME = telar::signal_auto!(EXPR)`, which every build emits so a signal compiles alike in each. With `keyed_in`, the component fn's name in hot-reload builds, it is `telar::signal_auto!(@key "<keyed_in>::<NAME>", EXPR)`, which `cargo telar dev` snapshots and restores across dylib swaps. Returns `None` when the line is not a signal binding (memos are derived state and recompute from their sources, so they are left untouched).
///
/// A type the author wrote — `let open: RwSignal<Option<Open>> = signal(None)` or `signal::<Option<Open>>(None)` — goes into the macro as `type …`. The macro chooses between a serde-backed and a plain signal by probing the initial value's type, and `None` alone is an `Option<_>` that the probe resolves to serde before the annotation ever reaches it.
pub fn rewrite_signal_decl(line: &str, keyed_in: Option<&str>) -> Option<String> {
    let indent_len = line.len() - line.trim_start().len();
    let (indent, trimmed) = line.split_at(indent_len);
    let rest = trimmed.strip_prefix("let ")?;
    let assign = assignment_at(rest)?;
    let (binding, expr) = (rest[..assign].trim(), rest[assign + 1..].trim_start());
    let (value_type, args) = constructor_call(expr, "signal")?;
    let (pattern, annotation) = match binding.split_once(':') {
        Some((pattern, annotation)) => (pattern.trim(), Some(annotation.trim())),
        None => (binding, None),
    };
    let name = pattern.strip_prefix("mut ").unwrap_or(pattern).trim();
    if !is_ident(name) {
        return None;
    }
    let signal_type = annotation
        .map(str::to_string)
        .or_else(|| value_type.map(|value| format!("telar::RwSignal<{value}>")));
    let keyed = keyed_in.map_or(String::new(), |fn_name| {
        format!("@key \"{fn_name}::{name}\", ")
    });
    let typed = signal_type.map_or(String::new(), |ty| format!("type {ty}, "));
    Some(format!(
        "{indent}let {binding} = telar::signal_auto!({keyed}{typed}{args}"
    ))
}

/// The byte index of a `let`'s own `=`: the first one outside the type's brackets, so `Iterator<Item = u8>` in an annotation does not end the pattern.
fn assignment_at(rest: &str) -> Option<usize> {
    let bytes = rest.as_bytes();
    let mut depth = 0i32;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'<' | b'(' | b'[' => depth += 1,
            b'>' if i > 0 && bytes[i - 1] == b'-' => {}
            b'>' | b')' | b']' => depth -= 1,
            b'=' if depth == 0 && bytes.get(i + 1) != Some(&b'=') => return Some(i),
            _ => {}
        }
    }
    None
}

/// A call to `name` written `name(ARGS` or `name::<T>(ARGS`, as the turbofish type (if any) and everything after the opening parenthesis.
fn constructor_call<'a>(expr: &'a str, name: &str) -> Option<(Option<&'a str>, &'a str)> {
    let call = expr.strip_prefix(name)?;
    if let Some(args) = call.strip_prefix('(') {
        return Some((None, args));
    }
    let generic = call.strip_prefix("::<")?;
    let bytes = generic.as_bytes();
    let mut depth = 1i32;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'<' => depth += 1,
            b'>' if i > 0 && bytes[i - 1] == b'-' => {}
            b'>' => {
                depth -= 1;
                if depth == 0 {
                    let args = generic[i + 1..].trim_start().strip_prefix('(')?;
                    return Some((Some(generic[..i].trim()), args));
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
#[path = "signal_scan.test.rs"]
mod tests;
