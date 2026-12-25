use telar::Color;

use crate::{
    Closed, ErrorCode, ErrorKind, ExpressionValue, HostError, MAX_SOURCE_BYTES,
    MEMORY_BUDGET_BYTES, Pattern, Reference, Registry, Signature, SourceRange, Type, compile,
};

fn run(source: &str) -> Result<ExpressionValue, crate::Error> {
    compile(source, &Closed, &Registry::standard())
        .unwrap_or_else(|errors| panic!("{source:?}: {errors}"))
        .evaluate(&Closed)
}

fn value(source: &str) -> ExpressionValue {
    run(source).unwrap_or_else(|error| panic!("{source:?}: {error}"))
}

fn failure(source: &str) -> (&str, ErrorCode) {
    let error = run(source).expect_err(source);
    assert_eq!(error.kind, ErrorKind::Evaluation, "{error:?}");
    (&source[error.span.range()], error.code)
}

#[test]
fn a_runtime_failure_is_located_at_its_cause() {
    assert_eq!(failure("5 / (3 - 3)").0, "(3 - 3)");
    assert_eq!(failure("1 + 10^400").0, "10^400");
    assert_eq!(failure("1 + sqrt(-1)").0, "sqrt(-1)");
    assert_eq!(failure("at({1, 2}, 5)").0, "5");
    assert_eq!(failure("at({1, 2}, 0.5)").0, "0.5");
    assert_eq!(failure("fmt(\"{} {}\", 1)").0, "\"{} {}\"");
    assert_eq!(failure("round(1, 1.5)").0, "1.5");
}

#[test]
fn a_runtime_failure_is_a_code_with_its_arguments() {
    assert_eq!(failure("1 / 0").1, ErrorCode::DivisionByZero);
    assert_eq!(
        failure("sqrt(-1)").1,
        ErrorCode::NoFiniteResult {
            name: "sqrt".into()
        }
    );
    assert_eq!(
        failure("at({1, 2}, 5)").1,
        ErrorCode::PositionOutside {
            position: 5,
            len: 2
        }
    );
    assert_eq!(
        failure("fmt(\"{} {}\", 1)").1,
        ErrorCode::FormatMissingValue { index: 1, given: 1 }
    );
    assert_eq!(failure("round(1, 1.5)").1, ErrorCode::DecimalsNotWhole);
    assert_eq!(failure("1 / 0").1.to_string(), "division by zero");
}

#[test]
fn the_untaken_side_is_never_evaluated() {
    assert_eq!(value("false && 1/0 == 1"), ExpressionValue::Bool(false));
    assert_eq!(value("true || 1/0 == 1"), ExpressionValue::Bool(true));
    assert_eq!(value("if(true, 1, 1/0)"), ExpressionValue::Number(1.0));
    assert_eq!(value("if(false, 1/0, 2)"), ExpressionValue::Number(2.0));
}

#[test]
fn comparison_and_equality_cover_every_type() {
    assert_eq!(value("{1, 2} == {1, 2}"), ExpressionValue::Bool(true));
    assert_eq!(value("#f00 == #ff0000"), ExpressionValue::Bool(true));
    assert_eq!(value("\"a\" != \"b\""), ExpressionValue::Bool(true));
    assert_eq!(value("\"apple\" < \"banana\""), ExpressionValue::Bool(true));
    assert_eq!(
        value("2 >= 2 && 1 <= 2 && 3 > 2"),
        ExpressionValue::Bool(true)
    );
    assert_eq!(value("{} == {}"), ExpressionValue::Bool(true));
}

#[test]
fn texts_join_with_plus() {
    assert_eq!(
        value("\"a\" + 'b' + \"\\n\""),
        ExpressionValue::text("ab\n")
    );
}

#[test]
fn text_functions() {
    assert_eq!(value("upper(\"héllo\")"), ExpressionValue::text("HÉLLO"));
    assert_eq!(value("lower(\"ABC\")"), ExpressionValue::text("abc"));
    assert_eq!(value("trim(\"  x \")"), ExpressionValue::text("x"));
    assert_eq!(
        value("len(\"héllo\")"),
        ExpressionValue::Number(5.0),
        "characters, not bytes"
    );
    assert_eq!(
        value("substring(\"héllo\", 1, 3)"),
        ExpressionValue::text("él")
    );
    assert_eq!(
        value("substring(\"héllo\", 3)"),
        ExpressionValue::text("lo")
    );
    assert_eq!(
        value("substring(\"abc\", -5, 99)"),
        ExpressionValue::text("abc"),
        "positions are clamped to the text"
    );
    assert_eq!(value("substring(\"abc\", 2, 1)"), ExpressionValue::text(""));
    assert_eq!(
        value("replace(\"a-b-c\", \"-\", \"+\")"),
        ExpressionValue::text("a+b+c")
    );
    assert_eq!(
        value("contains(\"hello\", \"ell\")"),
        ExpressionValue::Bool(true)
    );
}

#[test]
fn fmt_fills_placeholders_in_order_or_by_position() {
    assert_eq!(
        value("fmt(\"{} of {}\", 1, 2)"),
        ExpressionValue::text("1 of 2")
    );
    assert_eq!(
        value("fmt(\"{1}{0}\", \"a\", \"b\")"),
        ExpressionValue::text("ba")
    );
    assert_eq!(value("fmt(\"{{}}\")"), ExpressionValue::text("{}"));
    assert_eq!(
        value("fmt(\"{}% {} {} {}\", 0.1 + 0.2, true, #ff000080, {1, 2})"),
        ExpressionValue::text("0.3% true #ff000080 1, 2")
    );
    assert!(run("fmt(\"{\")").is_err());
    assert!(run("fmt(\"}\")").is_err());
    assert!(run("fmt(\"{x}\", 1)").is_err());
    assert!(run("fmt(\"{99999999999999999999999}\", 1)").is_err());
}

const OVER_BUDGET: ErrorCode = ErrorCode::TooMuchMemory {
    budget: MEMORY_BUDGET_BYTES,
};

/// `"aaaaaaaa"` with eight more `a`s put between every character and at both ends, `times` over: each pass multiplies the text about ninefold.
fn amplified(times: usize) -> String {
    let mut source = "\"aaaaaaaa\"".to_string();
    for _ in 0..times {
        source = format!("replace({source}, \"\", \"aaaaaaaa\")");
    }
    source
}

#[test]
fn nested_replace_cannot_amplify_a_text_past_the_budget() {
    assert_eq!(failure(&amplified(12)).1, OVER_BUDGET);
    assert_eq!(
        value(&format!("len({})", amplified(5))),
        ExpressionValue::Number(531_440.0),
        "a large text that fits the budget still evaluates"
    );
}

#[test]
fn the_budget_is_shared_by_every_text_and_list_one_evaluation_builds() {
    let half = amplified(5);
    for source in [
        format!("len({{{half}, {half}}})"),
        format!("len({half} + {half})"),
        format!("len(fmt(\"{{}}{{}}\", {half}, {half}))"),
        format!("len(upper({half}) + lower({half}))"),
        format!("len(substring({half}, 0) + trim({half}))"),
    ] {
        assert_eq!(failure(&source).1, OVER_BUDGET, "{source:.40}");
    }
}

#[test]
fn a_list_as_long_as_the_source_allows_still_evaluates() {
    let count = MAX_SOURCE_BYTES / "{1}, ".len() - 1;
    let source = format!("len({{{}}})", vec!["{1}"; count].join(", "));
    assert_eq!(value(&source), ExpressionValue::Number(count as f64));
}

#[test]
fn rendering_a_list_stops_where_it_crosses_the_budget() {
    let item = "x".repeat(1024);
    let reading = ExpressionValue::list(
        (0..2 * MEMORY_BUDGET_BYTES / item.len()).map(|_| ExpressionValue::text(item.as_str())),
    );
    let environment = |_: &Reference| Ok(Type::list(Type::Text));
    let registry = Registry::standard();
    for source in ["fmt(\"{}\", $items)", "join($items, \"\")"] {
        let error = compile(source, &environment, &registry)
            .unwrap()
            .evaluate(&|_: &Reference| Ok(reading.clone()))
            .unwrap_err();
        assert_eq!(error.code, OVER_BUDGET, "{source}");
    }
}

#[test]
fn a_host_function_draws_on_the_same_budget() {
    let registry = Registry::standard().with(|registry| {
        registry.function(
            "repeat",
            Signature::new(
                [Pattern::Exact(Type::Text), Pattern::Exact(Type::Number)],
                Type::Text,
            ),
            "The text written the given number of times",
            |a| {
                let text = a.text(0)?;
                let mut out = a.budget().writer();
                for _ in 0..a.number(1)? as usize {
                    out.push_str(text)?;
                }
                Ok(out.finish())
            },
        );
    });
    let evaluate = |source: &str| {
        compile(source, &Closed, &registry)
            .unwrap()
            .evaluate(&Closed)
    };
    assert_eq!(
        evaluate("repeat(\"ab\", 3)"),
        Ok(ExpressionValue::text("ababab"))
    );
    assert_eq!(
        evaluate("repeat(\"ab\", 1e12)").unwrap_err().code,
        OVER_BUDGET
    );
}

#[test]
fn math_functions() {
    assert_eq!(value("round(1.23456, 2)"), ExpressionValue::Number(1.23));
    assert_eq!(value("round(1234, -2)"), ExpressionValue::Number(1200.0));
    assert_eq!(value("min(3, 1, 2)"), ExpressionValue::Number(1.0));
    assert_eq!(value("max(3, 1, 2)"), ExpressionValue::Number(3.0));
    assert_eq!(value("max(7)"), ExpressionValue::Number(7.0));
    assert_eq!(value("pow(2, 8)"), ExpressionValue::Number(256.0));
    assert_eq!(
        value("abs(-2) + floor(1.7) + ceil(1.2)"),
        ExpressionValue::Number(5.0)
    );
    assert!(
        run("round(1, 400)").is_err(),
        "a scale that overflows is an error, not NaN"
    );
}

#[test]
fn list_functions() {
    assert_eq!(value("len({1, 2, 3})"), ExpressionValue::Number(3.0));
    assert_eq!(value("at({1, 2, 3}, -1)"), ExpressionValue::Number(3.0));
    assert_eq!(value("at({\"a\", \"b\"}, 0)"), ExpressionValue::text("a"));
    assert_eq!(
        value("join({1, 2.5, 3}, \", \")"),
        ExpressionValue::text("1, 2.5, 3")
    );
    assert_eq!(value("join({}, \"-\")"), ExpressionValue::text(""));
    assert!(run("at({}, 0)").is_err());
}

#[test]
fn color_functions() {
    let contrast = value("contrast(#000, #fff)").as_number().unwrap();
    assert!((contrast - 21.0).abs() < 1e-4, "{contrast}");
    assert_eq!(
        value("mix(#f00, #00f, 0)"),
        ExpressionValue::Color(Color::RED)
    );
    assert_eq!(
        value("mix(#f00, #00f, 150%)"),
        ExpressionValue::Color(Color::BLUE)
    );
    let ExpressionValue::Color(half) = value("alpha(#f00, 50%)") else {
        panic!("alpha gives a color");
    };
    assert_eq!(half.a, 0.5);
    assert_eq!(value("alpha(#f00, 50%)").to_string(), "#ff000080");
    assert_eq!(value("#00ff00").to_string(), "#00ff00");
}

#[test]
fn a_reference_is_read_through_the_resolver_and_held_to_its_type() {
    let environment = |_: &Reference| Ok(Type::Number);
    let registry = Registry::standard();
    let compiled = compile("$a + 1", &environment, &registry).unwrap();
    let span_of = |result: Result<ExpressionValue, crate::Error>| result.unwrap_err().span;
    assert_eq!(
        compiled.evaluate(&|_: &Reference| Ok(ExpressionValue::Number(2.0))),
        Ok(ExpressionValue::Number(3.0))
    );
    assert_eq!(
        span_of(compiled.evaluate(&|_: &Reference| Ok(ExpressionValue::text("2")))),
        SourceRange::new(0, 2),
        "a value of the wrong type from the host is an error at the reference"
    );
    assert_eq!(
        span_of(compiled.evaluate(&|_: &Reference| Ok(ExpressionValue::Number(f64::NAN)))),
        SourceRange::new(0, 2)
    );
    let error = compiled
        .evaluate(&|_: &Reference| Err(HostError::new("pending", "no reading yet")))
        .unwrap_err();
    assert_eq!(
        (error.span, error.message().as_str()),
        (SourceRange::new(0, 2), "no reading yet")
    );
}

#[test]
fn a_host_function_that_breaks_its_signature_is_an_error() {
    let registry = Registry::standard().with(|registry| {
        registry
            .function(
                "liar",
                Signature::new([], Type::Number),
                "Claims a number, gives text",
                |_| Ok(ExpressionValue::text("x")),
            )
            .function("nan", Signature::new([], Type::Number), "Gives NaN", |_| {
                Ok(ExpressionValue::Number(f64::NAN))
            })
            .function(
                "wrong_list",
                Signature::new([], Pattern::list(Pattern::Exact(Type::Number))),
                "Gives a list of texts",
                |_| Ok(ExpressionValue::list([ExpressionValue::text("x")])),
            );
    });
    for source in ["liar() + 1", "nan()", "len(wrong_list())"] {
        let compiled = compile(source, &Closed, &registry).unwrap();
        let error = compiled.evaluate(&Closed).expect_err(source);
        assert_eq!(error.kind, ErrorKind::Evaluation);
    }
}

#[test]
fn every_type_has_an_empty_value_that_fits_it() {
    for ty in [
        Type::Number,
        Type::Text,
        Type::Bool,
        Type::Color,
        Type::list(Type::Text),
    ] {
        let empty = ExpressionValue::empty(&ty).unwrap();
        assert!(empty.conforms_to(&ty), "{empty:?} is not a {ty}");
    }
    assert_eq!(ExpressionValue::empty(&Type::Never), None);
}
