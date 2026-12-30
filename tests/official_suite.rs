use std::io;

use potoo_egua_interpreter::{Host, run_with_host};

#[derive(Default)]
struct ReferenceHost {
    output: String,
}

impl Host for ReferenceHost {
    fn write_line(&mut self, line: &str) -> io::Result<()> {
        self.output.push_str(line);
        self.output.push('\n');
        Ok(())
    }

    fn random_seed(&mut self) -> u64 {
        42
    }

    fn step_events_enabled(&self) -> bool {
        false
    }
}

#[test]
fn official_v1_3_16_suite_with_potoo_signed_operands_matches_reference_output() {
    let mut host = ReferenceHost::default();
    let reference = include_str!("fixtures/egua-v1.3.16/tests.egua");
    let original = "encontrar_último_índice(array_sem_match, fn_sem_match) == -1";
    assert_eq!(reference.matches(original).count(), 1);
    // Preserve the upstream fixture and adapt its signed operands for Potoo.
    let source = reference.replace(
        original,
        "encontrar_último_índice(array_sem_match, fn_sem_match) == (-1)",
    );
    assert_eq!(source.matches("m.sinal(-5) != -1").count(), 1);
    let source = source.replace("m.sinal(-5) != -1", "m.sinal(-5) != (-1)");
    run_with_host(&source, None, &mut host).unwrap();
    let expected = include_str!("fixtures/egua-v1.3.16/expected.txt").replace("\r\n", "\n");
    let actual = host.output.replace("\r\n", "\n");
    assert_eq!(actual.ends_with('\n'), expected.ends_with('\n'));
    let actual_lines: Vec<_> = actual.lines().collect();
    let expected_lines: Vec<_> = expected.lines().collect();
    assert_eq!(actual_lines.len(), expected_lines.len());
    for (index, (actual, expected)) in actual_lines.iter().zip(&expected_lines).enumerate() {
        assert!(
            reference_line_matches(actual, expected),
            "line {}: expected {expected:?}, got {actual:?}",
            index + 1
        );
    }
}

fn reference_line_matches(actual: &str, expected: &str) -> bool {
    if actual == expected {
        return true;
    }
    // Floating-point library results can differ by a few ULPs across platforms.
    if !actual.contains('.') || !expected.contains('.') {
        return false;
    }
    match (actual.parse::<f64>(), expected.parse::<f64>()) {
        (Ok(actual), Ok(expected)) if actual.is_finite() && expected.is_finite() => {
            (actual - expected).abs() <= 8.0 * f64::EPSILON * expected.abs().max(1.0)
        }
        _ => false,
    }
}

#[test]
fn reference_comparison_only_tolerates_small_float_differences() {
    assert!(reference_line_matches(
        "0.3200403893795629",
        "0.320040389379563"
    ));
    assert!(!reference_line_matches("0.32", "0.33"));
    assert!(!reference_line_matches("value 1.0", "value 1.00"));
    assert!(!reference_line_matches("11", "12"));
}
