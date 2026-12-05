//! Polish slice, value equality and float rendering mutation pins.
//! POL-13 to POL-16.
//!
//! Each test here holds a rule that a mutation run over the Python
//! value module showed no other test could fail on. The rules are
//! the value equality across kinds, the exact equality of an integer
//! and a float, the quote and backslash escapes of a string repr,
//! and the choice among the shortest forms of a float.

mod common;

use common::{root, value};
use westering::judgment::validate_fixture;
use westering::pyjson::{self, Value, py_eq, py_float_repr, py_repr};

#[test]
fn values_of_different_kinds_compare_as_python_compares_them() {
    // POL-13. Each pair with the answer Python 3.12.7 gives for ==,
    // in both orders.
    let cases = [
        ("null", "null", true),
        ("1", "true", true),
        ("0", "false", true),
        ("2", "true", false),
        ("1", "false", false),
        ("0", "true", false),
        ("-1", "true", false),
        ("true", "1.0", true),
        ("false", "0.0", true),
        ("true", "0.5", false),
        ("false", "0.5", false),
        ("true", "1.5", false),
        ("false", "1.0", false),
        ("[1]", "[1, 2]", false),
        ("[1, 2]", "[1, 3]", false),
        ("[1, 2]", "[1, 2.0]", true),
    ];
    for (left, right, expected) in cases {
        assert_eq!(
            py_eq(&value(left), &value(right)),
            expected,
            "{left} == {right}"
        );
        assert_eq!(
            py_eq(&value(right), &value(left)),
            expected,
            "{right} == {left}"
        );
    }
}

#[test]
fn an_integer_equals_a_float_exactly_across_a_whole_word() {
    // POL-14. Two to the 32 is the first integer a 32 bit limb cannot
    // hold, and two to the 20 and two to the 84 sit a whole number of
    // limbs from the float's 52 bit significand.
    let cases = [
        ("4294967296", 4294967296.0, true),
        ("4294967295", 4294967296.0, false),
        ("1048576", 1048576.0, true),
        ("-1048576", -1048576.0, true),
        ("1048576", -1048576.0, false),
        ("19342813113834066795298816", 1.9342813113834067e25, true),
        ("19342813113834066795298817", 1.9342813113834067e25, false),
    ];
    for (text, float, expected) in cases {
        let int = Value::Int(text.to_string());
        let float = Value::Float(float);
        assert_eq!(py_eq(&int, &float), expected, "{text} == {float:?}");
        assert_eq!(py_eq(&float, &int), expected, "{float:?} == {text}");
    }
}

#[test]
fn a_string_repr_escapes_its_quote_and_every_backslash() {
    // POL-15. The texts Python 3.12.7 gives for repr.
    let cases = [
        ("a\\b", "'a\\\\b'"),
        ("a\\b\\c", "'a\\\\b\\\\c'"),
        ("it's \"x\"", "'it\\'s \"x\"'"),
        ("it's", "\"it's\""),
    ];
    for (text, expected) in cases {
        assert_eq!(
            py_repr(&Value::Str(text.to_string())),
            expected,
            "repr of {text:?}"
        );
    }
    // The refusal of a field a choice response does not carry names
    // the field by that repr.
    let path = root()
        .join("fixtures")
        .join("recovery-loop-needs-sharper-nudge.json");
    let text = std::fs::read_to_string(path).expect("fixture reads");
    let mut pair = pyjson::parse(&text).expect("fixture parses");
    let mut response = pair.get("response").expect("response stands").clone();
    assert!(response.set("a\\b", Value::Null));
    assert!(pair.set("response", response));
    assert_eq!(
        validate_fixture(&pair, "fixture x.json")
            .expect_err("the pair is refused")
            .0,
        "fixture x.json response carries the field 'a\\\\b', which a choice response does not carry"
    );
}

#[test]
fn a_float_prints_the_shortest_form_python_chooses() {
    // POL-16. Each double by its bits, with the text Python 3.12.7
    // gives for repr. The first three sit exactly between two shortest
    // forms whose lower one ends in an even digit, the third with an
    // odd first digit, and the fourth between two whose lower one ends
    // in an odd digit. The shortest form of 1.01 ends in a zero then a
    // one, so the step two units down borrows through the zero. The two
    // subnormals and the rest have several shortest forms that read
    // back as the same double, at no tie. Infinity carries its sign.
    let cases = [
        (0x3e60000000000000_u64, "2.9802322387695312e-08"),
        (0x4303c9c77d939002, "696235400000000.2"),
        (0x4304ec5d18b3aeaa, "736173015594453.2"),
        (0x430c6bf52633fffe, "999999999999999.8"),
        (0x3ff028f5c28f5c29, "1.01"),
        (0x000639b018222296, "8.657405308235445e-309"),
        (0x000b22bab03f0c6f, "1.5486042812189435e-308"),
        (0x794b929e9a9a80fd, "1.9092634131539785e+276"),
        (0x3de84ab55632a446, "1.7674632165734293e-10"),
        (0x3e80000000000000, "1.1920928955078125e-07"),
        (0x4bd0000000000000, "1.5692754338466702e+57"),
        (0x7ff0000000000000, "inf"),
    ];
    for (bits, expected) in cases {
        let number = f64::from_bits(bits);
        assert_eq!(py_float_repr(number), expected, "bits {bits:#018x}");
        assert_eq!(
            py_float_repr(-number),
            format!("-{expected}"),
            "bits {bits:#018x} negated"
        );
    }
}

#[test]
fn the_standard_shortest_form_rounds_a_tie_up() {
    // POL-16. The three ties whose lower form ends in an even digit are
    // the ones where the standard library's shortest form and the
    // Python form part, so the test above can fail on them.
    for (bits, standard) in [
        (0x3e60000000000000_u64, "2.9802322387695313e-8"),
        (0x4303c9c77d939002, "6.962354000000003e14"),
        (0x4304ec5d18b3aeaa, "7.361730155944533e14"),
    ] {
        assert_eq!(format!("{:e}", f64::from_bits(bits)), standard);
    }
}
