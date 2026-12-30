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
    assert_eq!(
        host.output,
        include_str!("fixtures/egua-v1.3.16/expected.txt")
    );
}
