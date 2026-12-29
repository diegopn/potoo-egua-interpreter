use std::fs;
use std::io::Write;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

const CLI: &str = env!("CARGO_BIN_EXE_potoo-egua");

struct ProgramDirectory(std::path::PathBuf);

impl ProgramDirectory {
    fn new() -> Self {
        let unique = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        let directory =
            std::env::temp_dir().join(format!("potoo-egua-{}-{unique}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        Self(directory)
    }

    fn write(&self, name: &str, source: &str) -> std::path::PathBuf {
        let path = self.0.join(name);
        fs::write(&path, source).unwrap();
        path
    }
}

impl Drop for ProgramDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(path: &std::path::Path) -> Output {
    Command::new(CLI).arg(path).output().unwrap()
}

#[test]
fn cli_executes_a_source_file_and_writes_program_output() {
    let directory = ProgramDirectory::new();
    let path = directory.write("ola.egua", "escreva(\"Olá, Égua!\");");

    let output = run(&path);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "Olá, Égua!\n");
    assert!(output.stderr.is_empty());
}

#[test]
fn cli_reports_phase_location_and_path_for_invalid_source() {
    let directory = ProgramDirectory::new();
    let path = directory.write("invalido.egua", "escreva(;");

    let output = run(&path);

    assert_eq!(output.status.code(), Some(65));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("invalido.egua:"));
    assert!(stderr.contains("erro sintático"));
}

#[test]
fn cli_requires_at_most_one_source_file() {
    let output = Command::new(CLI)
        .args(["um.egua", "dois.egua"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(64));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Uso: potoo-egua"));
}

#[test]
fn interactive_console_reuses_variables_across_input_lines() {
    let mut child = Command::new(CLI)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"var contador = 6;\nescreva(contador);\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Console da Linguagem Égua"));
    assert!(stdout.contains("6\n"));
    assert!(stdout.contains("égua>"));
}

#[test]
fn cli_resolves_nested_imports_from_each_module_directory() {
    let directory = ProgramDirectory::new();
    fs::create_dir_all(directory.0.join("pkg")).unwrap();
    directory.write(
        "main.egua",
        "var modulo = importar(\"pkg/modulo.egua\");\nescreva(modulo.somar(2, 5));",
    );
    directory.write("pkg/modulo.egua", "var valores = importar(\"valores.egua\");\nexports = {\"somar\": função(a, b) { retorna a + b + valores.bônus; }};");
    directory.write("pkg/valores.egua", "exports = {\"bônus\": 10};");

    let output = Command::new(CLI)
        .current_dir(&directory.0)
        .arg("main.egua")
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "17\n");
}

#[test]
fn cli_sends_real_http_requests_and_reports_error_status() {
    use std::io::{BufRead, BufReader, Read};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let server = std::thread::spawn(move || {
        let mut requests = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(15);
        while requests.len() < 5 {
            let (mut stream, _) = match listener.accept() {
                Ok(connection) => connection,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline, "HTTP request timed out");
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                }
                Err(error) => panic!("{error}"),
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request_line = String::new();
            reader.read_line(&mut request_line).unwrap();
            let mut length = 0;
            loop {
                let mut header = String::new();
                reader.read_line(&mut header).unwrap();
                if header == "\r\n" || header.is_empty() {
                    break;
                }
                if let Some((name, value)) = header.split_once(':')
                    && name.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse::<usize>().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            requests.push((
                request_line.trim().to_owned(),
                String::from_utf8(body).unwrap(),
            ));
            let (status, body) = if requests.len() == 5 {
                ("503 Service Unavailable", "indisponível")
            } else {
                ("200 OK", r#"{"mensagem":"recebido"}"#)
            };
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
        requests
    });

    let directory = ProgramDirectory::new();
    let path = directory.write(
        "http.egua",
        &format!(
            "var req = importar(\"requisição\");\nescreva(req.obter(\"http://{address}/a\").mensagem);\nescreva(req.enviar(\"http://{address}/b\", {{\"nome\": \"Égua\"}}).mensagem);\nescreva(req.atualizar(\"http://{address}/c\", {{\"n\": 2}}).mensagem);\nescreva(req.excluir(\"http://{address}/d\").mensagem);\nreq.obter(\"http://{address}/erro\");"
        ),
    );
    let output = Command::new(CLI)
        .env("NO_PROXY", "127.0.0.1")
        .env("no_proxy", "127.0.0.1")
        .arg(&path)
        .output()
        .unwrap();
    let requests = server.join().unwrap();

    assert_eq!(output.status.code(), Some(70));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "recebido\n".repeat(4)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("http.egua:"));
    assert!(stderr.contains("erro de execução"));
    assert!(stderr.contains("status 503"));
    assert_eq!(
        requests,
        [
            ("GET /a HTTP/1.1".into(), "".into()),
            ("POST /b HTTP/1.1".into(), r#"{"nome":"Égua"}"#.into()),
            ("PUT /c HTTP/1.1".into(), r#"{"n":2}"#.into()),
            ("DELETE /d HTTP/1.1".into(), "".into()),
            ("GET /erro HTTP/1.1".into(), "".into()),
        ]
    );
}

#[test]
fn cli_reports_http_transport_failure() {
    let directory = ProgramDirectory::new();
    let path = directory.write(
        "falha.egua",
        "var req = importar(\"requisição\");\nreq.obter(\"http://127.0.0.1:0/\");",
    );
    let output = Command::new(CLI)
        .env("NO_PROXY", "127.0.0.1")
        .env("no_proxy", "127.0.0.1")
        .arg(&path)
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(70));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("falha.egua:"));
    assert!(stderr.contains("erro de execução"));
    assert!(!stderr.contains("status 0"));
}

#[test]
fn cli_uses_the_system_clock_and_waits() {
    use chrono::Local;
    use std::time::{Duration, Instant};

    let directory = ProgramDirectory::new();
    let path = directory.write(
        "tempo.egua",
        "var tempo = importar(\"tempo\");\nescreva(tempo.formate_data(tempo.agora(), \"DD/MM/AAAA\"));\ntempo.pausa(30);",
    );
    let before = Local::now().format("%d/%m/%Y").to_string();
    let start = Instant::now();
    let output = run(&path);
    let elapsed = start.elapsed();
    let after = Local::now().format("%d/%m/%Y").to_string();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let date = String::from_utf8(output.stdout).unwrap();
    assert!(date.trim() == before || date.trim() == after, "{date}");
    assert!(elapsed >= Duration::from_millis(30), "{elapsed:?}");
}

#[cfg(any(unix, windows))]
#[test]
#[cfg_attr(
    windows,
    ignore = "requires Eastern Standard Time as the system timezone"
)]
fn cli_uses_the_offset_at_each_date_across_daylight_saving_time() {
    let directory = ProgramDirectory::new();
    let path = directory.write(
        "fuso.egua",
        "var tempo = importar(\"tempo\");\nescreva(tempo.texto_para_data(\"15/01/2025\"));\nescreva(tempo.texto_para_data(\"15/07/2025\"));",
    );
    let mut command = Command::new(CLI);
    #[cfg(unix)]
    command.env("TZ", "America/New_York");
    let output = command.arg(path).output().unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "quarta-feira, 15 de janeiro de 2025 às 00:00:00 GMT-05:00\nterça-feira, 15 de julho de 2025 às 00:00:00 GMT-04:00\n"
    );
}

#[test]
fn cli_reports_runtime_location_and_preserves_prior_output() {
    let directory = ProgramDirectory::new();
    let path = directory.write("diagnostico.egua", "escreva(1);\nescreva(inexistente);");
    let output = run(&path);

    assert_eq!(output.status.code(), Some(70));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "1\n");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("diagnostico.egua:2:9: erro de execução:"),
        "{stderr}"
    );
    assert!(stderr.contains("inexistente"), "{stderr}");
}

#[cfg(unix)]
#[test]
fn cli_preserves_reference_date_conversion_at_dst_transitions() {
    let directory = ProgramDirectory::new();
    let path = directory.write(
        "transicao.egua",
        "var tempo = importar(\"tempo\");\nescreva(tempo.texto_para_data(\"06/04/2025\"));\nescreva(tempo.texto_para_data(\"05/10/2025\"));",
    );
    let output = Command::new(CLI)
        .env("TZ", "Australia/Sydney")
        .arg(path)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    // Égua 1.3.16 uses the offset at UTC midnight when converting the date.
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "domingo, 6 de abril de 2025 às 01:00:00 GMT+11:00\nsábado, 4 de outubro de 2025 às 23:00:00 GMT+10:00\n"
    );
}
