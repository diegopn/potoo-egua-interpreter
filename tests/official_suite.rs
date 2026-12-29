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
fn official_v1_3_16_suite_matches_reference_output() {
    let mut host = ReferenceHost::default();
    run_with_host(
        include_str!("fixtures/egua-v1.3.16/tests.egua"),
        None,
        &mut host,
    )
    .unwrap();
    assert_eq!(
        host.output,
        include_str!("fixtures/egua-v1.3.16/expected.txt")
    );
}
