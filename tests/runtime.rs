use std::io;
use std::ops::ControlFlow;
use std::path::PathBuf;

use potoo_egua_interpreter::{Host, ModuleSource, Session, Step, check, run, run_with_host};

#[test]
fn check_and_run_support_functions_and_nested_expressions() {
    let source = "função somar(a, b) { retorna a + b; }\nescreva(somar(2, 3 * 4));";

    check(source).unwrap();
    let mut output = Vec::new();
    run(source, &mut output).unwrap();

    assert_eq!(String::from_utf8(output).unwrap(), "14\n");
}

#[test]
fn addition_concatenates_two_text_values() {
    let mut output = Vec::new();

    run("escreva(\"Olá, \" + \"Égua!\");", &mut output).unwrap();

    assert_eq!(String::from_utf8(output).unwrap(), "Olá, Égua!\n");
}

#[test]
fn lists_can_be_mutated_and_read_by_index() {
    let mut output = Vec::new();

    run(
        "var itens = [2, 3];\nitens[0] = itens[0] + 5;\nescreva(itens[0]);",
        &mut output,
    )
    .unwrap();

    assert_eq!(String::from_utf8(output).unwrap(), "7\n");
}

#[test]
fn for_loop_runs_its_step_and_accumulates_the_expected_value() {
    let mut output = Vec::new();

    run(
        "var total = 0;\npara (var i = 1; i <= 4; i = i + 1) { total = total + i; }\nescreva(total);",
        &mut output,
    )
    .unwrap();

    assert_eq!(String::from_utf8(output).unwrap(), "10\n");
}

#[test]
fn host_can_inspect_variables_at_statement_boundaries() {
    #[derive(Default)]
    struct Inspector {
        observed: Option<(usize, Option<String>)>,
        output: Vec<String>,
    }

    impl Host for Inspector {
        fn write_line(&mut self, line: &str) -> io::Result<()> {
            self.output.push(line.to_owned());
            Ok(())
        }

        fn on_step(&mut self, step: &Step<'_>) -> ControlFlow<()> {
            if step.line == 2 {
                self.observed = Some((step.line, step.variable("total")));
            }
            ControlFlow::Continue(())
        }
    }

    let mut host = Inspector::default();
    run_with_host("var total = 8;\nescreva(total);", None, &mut host).unwrap();

    assert_eq!(host.observed, Some((2, Some("8".to_owned()))));
    assert_eq!(host.output, ["8"]);
}

#[test]
fn host_can_disable_unused_statement_and_cancellation_hooks() {
    #[derive(Default)]
    struct QuietHost {
        steps: usize,
        cancellation_checks: usize,
        output: Vec<String>,
    }

    impl Host for QuietHost {
        fn write_line(&mut self, line: &str) -> io::Result<()> {
            self.output.push(line.to_owned());
            Ok(())
        }

        fn step_events_enabled(&self) -> bool {
            false
        }

        fn cancellation_enabled(&self) -> bool {
            false
        }

        fn on_step(&mut self, _step: &Step<'_>) -> ControlFlow<()> {
            self.steps += 1;
            ControlFlow::Break(())
        }

        fn cancelled(&mut self) -> bool {
            self.cancellation_checks += 1;
            true
        }
    }

    let mut host = QuietHost::default();
    run_with_host("escreva(5);", None, &mut host).unwrap();

    assert_eq!(host.output, ["5"]);
    assert_eq!(host.steps, 0);
    assert_eq!(host.cancellation_checks, 0);
}

#[test]
fn host_cancellation_remains_enabled_by_default() {
    #[derive(Default)]
    struct CancellingHost {
        checks: usize,
    }

    impl Host for CancellingHost {
        fn write_line(&mut self, _line: &str) -> io::Result<()> {
            Ok(())
        }

        fn step_events_enabled(&self) -> bool {
            false
        }

        fn cancelled(&mut self) -> bool {
            self.checks += 1;
            true
        }
    }

    let mut host = CancellingHost::default();
    let error = run_with_host("escreva(5);", None, &mut host).unwrap_err();

    assert_eq!(error.phase, potoo_egua_interpreter::Phase::Cancelled);
    assert_eq!(host.checks, 1);
}

#[test]
fn session_keeps_globals_between_submissions() {
    let mut session = Session::default();
    let mut output = Vec::new();
    let mut host = OutputHost(&mut output);

    session.run("var contador = 4;", None, &mut host).unwrap();
    session
        .run(
            "contador = contador + 3;\nescreva(contador);",
            None,
            &mut host,
        )
        .unwrap();

    assert_eq!(String::from_utf8(output).unwrap(), "7\n");
}

struct OutputHost<'a>(&'a mut Vec<u8>);

impl Host for OutputHost<'_> {
    fn write_line(&mut self, line: &str) -> io::Result<()> {
        use std::io::Write;
        writeln!(self.0, "{line}")
    }
}

#[test]
fn module_import_uses_the_host_and_exports_module_values() {
    struct ModuleHost(Vec<String>);

    impl Host for ModuleHost {
        fn write_line(&mut self, line: &str) -> io::Result<()> {
            self.0.push(line.to_owned());
            Ok(())
        }

        fn load_module(
            &mut self,
            _from: Option<&std::path::Path>,
            path: &str,
        ) -> io::Result<ModuleSource> {
            assert_eq!(path, "aritmetica.egua");
            Ok(ModuleSource {
                path: PathBuf::from("/virtual/aritmetica.egua"),
                source: "var exports = {\"somar\": função(a, b) { retorna a + b + bônus; }};"
                    .into(),
            })
        }
    }

    let mut host = ModuleHost(Vec::new());
    run_with_host(
        "var bônus = 3;\nvar modulo = importar(\"aritmetica.egua\");\nescreva(modulo.somar(2, 5));",
        None,
        &mut host,
    )
    .unwrap();

    assert_eq!(host.0, ["10"]);
}

#[test]
fn module_function_assignments_can_update_a_captured_global() {
    struct ModuleHost(Vec<String>);

    impl Host for ModuleHost {
        fn write_line(&mut self, line: &str) -> io::Result<()> {
            self.0.push(line.to_owned());
            Ok(())
        }

        fn load_module(
            &mut self,
            _from: Option<&std::path::Path>,
            path: &str,
        ) -> io::Result<ModuleSource> {
            assert_eq!(path, "contador.egua");
            Ok(ModuleSource {
                path: PathBuf::from("/virtual/contador.egua"),
                source: "exports = {\"incrementar\": função() { contador = contador + 1; }};"
                    .into(),
            })
        }
    }

    let mut host = ModuleHost(Vec::new());
    run_with_host(
        "var contador = 1; var modulo = importar(\"contador.egua\"); modulo.incrementar(); escreva(contador);",
        None,
        &mut host,
    )
    .unwrap();

    assert_eq!(host.0, ["2"]);
}

#[test]
fn undefined_globals_return_a_runtime_diagnostic_with_source_location() {
    let mut output = Vec::new();
    let diagnostic = run("escreva(inexistente);", &mut output).unwrap_err();

    assert_eq!(diagnostic.phase, potoo_egua_interpreter::Phase::Runtime);
    assert_eq!(diagnostic.line, 1);
    assert!(diagnostic.column > 1);
}

#[test]
fn deeply_nested_and_long_expressions_return_diagnostics() {
    for expression in [
        format!("{}1{}", "(".repeat(5_000), ")".repeat(5_000)),
        format!("{}verdadeiro", "!".repeat(5_000)),
        format!("1{}", " + 1".repeat(5_000)),
    ] {
        let source = format!("escreva({expression});");
        let error = potoo_egua_interpreter::parse(&source)
            .err()
            .expect("oversized expression should be rejected");
        assert_eq!(error.phase, potoo_egua_interpreter::Phase::Syntax);
    }
}

#[test]
fn nested_values_keep_dictionary_structure_and_quote_text() {
    let mut output = Vec::new();
    run(
        r#"escreva([["a"], {"x": 2, "flag": verdadeiro}, "itens"]); escreva({"x": 2});"#,
        &mut output,
    )
    .unwrap();
    assert_eq!(
        String::from_utf8(output).unwrap(),
        "[ [ 'a' ], { x: 2, flag: true }, 'itens' ]\n[object Object]\n"
    );
}

#[test]
fn sorting_polls_for_cancellation_during_a_single_pass() {
    #[derive(Default)]
    struct CountingHost {
        checks: usize,
        stop_after: Option<usize>,
    }
    impl Host for CountingHost {
        fn write_line(&mut self, _: &str) -> io::Result<()> {
            Ok(())
        }
        fn step_events_enabled(&self) -> bool {
            false
        }
        fn cancelled(&mut self) -> bool {
            self.checks += 1;
            self.stop_after.is_some_and(|limit| self.checks >= limit)
        }
    }

    let items = (0..2048)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let source = format!("var itens = [{items}]; ordenar(itens);");
    let mut host = CountingHost::default();
    run_with_host(&source, None, &mut host).unwrap();
    assert!(host.checks >= 8, "one pass should poll inside the list");

    let mut host = CountingHost {
        checks: 0,
        stop_after: Some(6),
    };
    let error = run_with_host(&source, None, &mut host).unwrap_err();
    assert_eq!(error.phase, potoo_egua_interpreter::Phase::Cancelled);
}

#[test]
fn pause_polls_for_cancellation_between_wait_intervals() {
    use std::time::Duration;

    #[derive(Default)]
    struct WaitingHost {
        waits: Vec<Duration>,
    }

    impl Host for WaitingHost {
        fn write_line(&mut self, _: &str) -> io::Result<()> {
            Ok(())
        }

        fn wait(&mut self, duration: Duration) -> io::Result<()> {
            self.waits.push(duration);
            Ok(())
        }

        fn cancelled(&mut self) -> bool {
            !self.waits.is_empty()
        }
    }

    let mut host = WaitingHost::default();
    let error = run_with_host(
        "var tempo = importar(\"tempo\"); tempo.pausa(5000); escreva(1);",
        None,
        &mut host,
    )
    .unwrap_err();
    assert_eq!(error.phase, potoo_egua_interpreter::Phase::Cancelled);
    assert_eq!(host.waits.len(), 1);
    assert!(host.waits[0] < Duration::from_secs(5));
}

#[test]
fn pause_preserves_duration_and_host_interrupts() {
    use std::time::Duration;

    struct WaitingHost {
        waits: Vec<Duration>,
        cancellation_enabled: bool,
        interrupt: bool,
    }

    impl Host for WaitingHost {
        fn write_line(&mut self, _: &str) -> io::Result<()> {
            Ok(())
        }

        fn cancellation_enabled(&self) -> bool {
            self.cancellation_enabled
        }

        fn wait(&mut self, duration: Duration) -> io::Result<()> {
            self.waits.push(duration);
            if self.interrupt {
                Err(io::ErrorKind::Interrupted.into())
            } else {
                Ok(())
            }
        }
    }

    let source = "var tempo = importar(\"tempo\"); tempo.pausa(121);";
    let mut host = WaitingHost {
        waits: Vec::new(),
        cancellation_enabled: true,
        interrupt: false,
    };
    run_with_host(source, None, &mut host).unwrap();
    assert_eq!(
        host.waits.iter().copied().sum::<Duration>(),
        Duration::from_millis(121)
    );
    assert!(
        host.waits
            .iter()
            .all(|wait| *wait <= Duration::from_millis(50))
    );

    host.waits.clear();
    host.cancellation_enabled = false;
    run_with_host(source, None, &mut host).unwrap();
    assert_eq!(host.waits, [Duration::from_millis(121)]);

    host.waits.clear();
    host.cancellation_enabled = true;
    host.interrupt = true;
    let error = run_with_host(source, None, &mut host).unwrap_err();
    assert_eq!(error.phase, potoo_egua_interpreter::Phase::Cancelled);
    assert_eq!(host.waits.len(), 1);
}

#[test]
fn large_text_padding_polls_for_cancellation() {
    #[derive(Default)]
    struct PaddingHost {
        armed: bool,
        checks: usize,
    }

    impl Host for PaddingHost {
        fn write_line(&mut self, _: &str) -> io::Result<()> {
            Ok(())
        }

        fn on_step(&mut self, step: &Step<'_>) -> ControlFlow<()> {
            self.armed = step.line == 2;
            ControlFlow::Continue(())
        }

        fn cancelled(&mut self) -> bool {
            if self.armed {
                self.checks += 1;
            }
            self.checks >= 3
        }
    }

    for expression in [
        r#"textos.repita("abc", 3000)"#,
        r#"textos.preencha_início("x", 9000, "abc")"#,
        r#"textos.preencha_fim("x", 9000, "abc")"#,
    ] {
        let mut host = PaddingHost::default();
        let source = format!("var textos = importar(\"textos\");\n{expression};");
        let error = run_with_host(&source, None, &mut host).unwrap_err();
        assert_eq!(error.phase, potoo_egua_interpreter::Phase::Cancelled);
    }
}

#[test]
fn cancelled_list_growth_preserves_the_original_list() {
    #[derive(Default)]
    struct GrowthHost {
        armed: bool,
        checks: usize,
        output: Vec<String>,
    }

    impl Host for GrowthHost {
        fn write_line(&mut self, line: &str) -> io::Result<()> {
            self.output.push(line.to_owned());
            Ok(())
        }

        fn on_step(&mut self, step: &Step<'_>) -> ControlFlow<()> {
            self.armed = step.line == 2;
            ControlFlow::Continue(())
        }

        fn cancelled(&mut self) -> bool {
            if self.armed {
                self.checks += 1;
            }
            self.checks >= 3
        }
    }

    let mut session = Session::default();
    let mut host = GrowthHost::default();
    session.run("var itens = [1, 2];", None, &mut host).unwrap();
    let error = session
        .run("\nitens[100000] = 7;", None, &mut host)
        .unwrap_err();
    assert_eq!(error.phase, potoo_egua_interpreter::Phase::Cancelled);
    host.armed = false;
    host.checks = 0;
    session
        .run(
            "escreva(tamanho(itens)); escreva(itens[1]);",
            None,
            &mut host,
        )
        .unwrap();
    assert_eq!(host.output, ["2", "2"]);
}

#[test]
fn text_padding_handles_chunk_boundaries_and_impossible_lengths() {
    let mut output = Vec::new();
    run(
        "var t = importar(\"textos\"); escreva(t.preencha_fim(\"x\", 9000, \"abc\"));",
        &mut output,
    )
    .unwrap();
    let text = String::from_utf8(output).unwrap();
    let expected = format!("x{}ab\n", "abc".repeat(2999));
    assert_eq!(text, expected);

    let error = run(
        "var t = importar(\"textos\"); t.repita(\"x\", 9999999999999999999999999999999999999999);",
        &mut Vec::new(),
    )
    .unwrap_err();
    assert_eq!(error.phase, potoo_egua_interpreter::Phase::Runtime);
}

#[test]
fn numeric_list_writes_preserve_growth_and_length_assignment() {
    let mut output = Vec::new();
    run(
        "var itens = [1, 2];\nitens[0] = 3;\nitens[3] = 7;\nitens[-1] = 9;\nescreva(itens[0]);\nescreva(itens[3]);\nescreva(tamanho(itens));\nitens[\"length\"] = 1;\nescreva(tamanho(itens));",
        &mut output,
    )
    .unwrap();
    assert_eq!(String::from_utf8(output).unwrap(), "3\n9\n4\n1\n");
}

#[test]
fn property_updates_preserve_unicode_and_long_names() {
    let long = "a".repeat(70);
    let supplementary = format!("{}𐐀", "a".repeat(64));
    let source = format!(
        "var obj = {{\"ação\": 1, \"{long}\": 2, \"{supplementary}\": 4}}; obj.ação = obj.ação + 2; obj.{long} = obj.{long} + 3; obj[\"{supplementary}\"] = obj[\"{supplementary}\"] + 4; escreva(obj.ação); escreva(obj.{long}); escreva(obj[\"{supplementary}\"]);"
    );
    let mut output = Vec::new();
    run_with_host(&source, None, &mut OutputHost(&mut output)).unwrap();
    assert_eq!(output, b"3\n5\n8\n");
}
