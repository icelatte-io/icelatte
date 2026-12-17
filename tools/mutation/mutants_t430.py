"""T-430 (the Host as a systemd service, the bootstrap) mutants:
`crates/icelatte/src/service.rs` (S), `crates/icelatte/src/main.rs` (M)
and `install.sh` (I).

Four commands: the library's tests (`LU`), the service's through the binary
(`LI`), the bootstrap's through `sh` (`LS`).

The one test that runs against a real systemd user manager skips in the
mutation copy (its target directory is under `/tmp`, which a service's
`PrivateTmp` hides), so every mutant here is killed by a test that needs no
manager: the decisions of the real flow are pinned by the unit tests — the
unit's text, the listener's wait, the commands that prepare the system
layout's roots — and by the tests over a manager that is not one.

Not mutated, and why:
  - `install`'s password when the layout holds a Host already (none is
    read): seen only by a flow that reaches `init`, which needs a manager;
  - the socket directory's creation and the standing re-read after `init`:
    the real flow's, reached by no manager-less test;
  - `present` in `databases`: a registered key whose directory is gone
    unregisters on open (`database drop`'s law), so nothing lists one;
  - `uninstall`'s `daemon-reload` after the unit is removed (its failure is
    the command's own message): no manager-less test fails it there;
  - the `PATH` default of root (`/usr/local`): one line, read by eye — the
    tests run as whoever runs them, never as root;
  - the text of each refusal: asserted by a needle, so a rewording is a
    failed needle — the ones listed are the conditions, not the words;
  - `is_ascii_whitespace` in `encoded`: an equivalent mutant — a whitespace
    byte is outside the printable range the next clause checks, so the
    clause decides nothing on its own (kept for the client's parity).

The listener's bound (S53) can only be caught by the runner's timeout: a
removed bound is an endless wait.

`T-430.4` and `T-430.5` changed four lines of `install.sh`; `I05`, `I07`,
`I09` and `I17` follow the script as it reads after them (2026-12-17), the
conditions unchanged.

Survivors of the first run, and what closed them: two certificate cases
that never made the file exist, or never put it under the data directory
(S27, S28), and a failing `run_command` never asked for (S45) — the unit
tests have the three now.
"""

LU = ["cargo", "test", "-p", "icelatte", "--lib", "service"]
LI = ["cargo", "test", "-p", "icelatte", "--test", "service"]
LS = ["cargo", "test", "-p", "icelatte", "--test", "install_sh"]

SE = "crates/icelatte/src/service.rs"
MA = "crates/icelatte/src/main.rs"
IN = "install.sh"

MUTANTS = [
    # --- the command line: one mode, one verb, every name by its grammar.
    ('S01', SE, '                if mode.is_some_and(|given| given != asked) {', '                if false {', LU),
    ('S02', SE, '            "install" | "status" | "print-connection" | "uninstall" if verb.is_none() => {', '            "install" | "status" | "print-connection" | "uninstall" if true => {', LU),
    ('S03', SE, '            "--help" | "-h" => return Err(ServiceError::Usage(USAGE.to_string())),', '            "--help" | "-h" => return Err(ServiceError::Usage(String::new())),', LU),
    ('S04', SE, '                        Key::parse(value).map_err(|e| usage(format!("the database\'s key: {e}")))?;', '                        let _ = Key::parse(value);', LU),
    ('S05', SE, '    let verb_name = verb.ok_or_else(|| {', '    let verb_name = verb.or(Some("status")).ok_or_else(|| {', LU),
    ('S06', SE, '    let mode = mode.ok_or_else(|| {', '    let mode = mode.or(Some(Mode::User)).ok_or_else(|| {', LU),
    ('S07', SE, '    if verb_name != "install"\n        && (tcp.is_some()', '    if false\n        && (tcp.is_some()', LU),
    # --- the unit carries the layout the installer resolved.
    ('S08', SE, '    if !text.chars().any(|c| matches!(c, \' \' | \'\\t\' | \'"\' | \'\\\\\')) {', '    if true {', LU),
    ('S09', SE, '    format!("\\"{}\\"", text.replace(\'\\\\\', "\\\\\\\\").replace(\'"\', "\\\\\\""))', '    format!("\\"{}\\"", text)', LU),
    ('S10', SE, '    text.push_str(&format!("ExecStart={} serve\\n", word(exec)));', '    text.push_str(&format!("ExecStart={}\\n", word(exec)));', LU),
    ('S11', SE, '        word(&standing.config_path)\n    ));', '        word(Path::new("/etc/icelatte/config.toml"))\n    ));', LU),
    ('S12', SE, '                word(&standing.data_dir),\n                word(socket_dir)', '                word(socket_dir),\n                word(&standing.data_dir)', LU),
    ('S13', SE, '            let socket_dir = standing.socket.parent().unwrap_or(Path::new("/"));', '            let socket_dir = standing.socket.as_path();', LU),
    ('S14', SE, '        "Restart=on-failure",', '        "Restart=no",', LU),
    ('S15', SE, '        "NoNewPrivileges=true",\n        "ProtectSystem=strict",', '        "NoNewPrivileges=true",\n        "ProtectSystem=yes",', LU),
    ('S16', SE, '        Mode::System => text.push_str("ProtectHome=yes\\n"),', '        Mode::System => text.push_str("ProtectHome=read-only\\n"),', LU),
    ('S17', SE, '        Mode::User => text.push_str("ProtectHome=read-only\\n"),', '        Mode::User => text.push_str("ProtectHome=yes\\n"),', LU),
    ('S18', SE, '        "SystemCallArchitectures=native",\n        "UMask=0077",', '        "SystemCallArchitectures=native",\n        "UMask=0022",', LU),
    ('S19', SE, '        Mode::User => "WantedBy=default.target\\n",', '        Mode::User => "WantedBy=multi-user.target\\n",', LU),
    ('S20', SE, '        text.push_str(&format!("User={SERVICE_USER}\\n"));\n        text.push_str(&format!("Group={SERVICE_USER}\\n"));', '        text.push_str(&format!("Group={SERVICE_USER}\\n"));', LU),
    # --- what the layout holds.
    ('S21', SE, '            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),', '            Err(e) => return Err(ServiceError::Io(e)),', LU),
    ('S22', SE, '        let data_dir = dir.join(&config.host.data_dir);', '        let data_dir = PathBuf::from(&config.host.data_dir);', LU),
    ('S23', SE, '            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied', '            Err(e) if false', LU),
    ('S24', SE, '        if !unreadable && Host::open(&data_dir)?.initialized() {', '        if Host::open(&data_dir)?.initialized() {', LU),
    ('S25', SE, '        let subject = if unreadable || verifier.is_empty() {', '        let subject = if verifier.is_empty() {', LU),
    ('S26', SE, '                    .names()\n                    .first()', '                    .names()\n                    .last()', LU),
    ('S27', SE, '                            && certificate == &self.data_dir.join(init::TLS_CERT_FILE) =>', '                            && certificate.starts_with(&self.data_dir) =>', LU),
    ('S28', SE, '                        if certificate.exists()\n                            && certificate ==', '                        if true\n                            && certificate ==', LU),
    ('S29', SE, '                            "icelatte://{subject}@{addr}/{database}?tls=verify_full&tls_ca={}",', '                            "icelatte://{subject}@{addr}/{database}?tls=require&tls_ca={}",', LU),
    ('S30', SE, '            .databases\n            .first()\n            .cloned()', '            .databases\n            .last()\n            .cloned()', LU),
    ('S31', SE, '            .unwrap_or_else(|| init::DEFAULT_SUBJECT.to_string());', '            .unwrap_or_else(String::new);', LU),
    ('S33', SE, '        if split || !(0x21..=0x7E).contains(&byte) {', '        if split {', LU),
    # --- the plan.
    ('S34', SE, '    let init = standing.is_none().then(|| InitCommand {', '    let init = Some(InitCommand {', LU),
    ('S35', SE, '        None => steps.push(format!(\n            "the Host at {} — used as it is",\n            after.data_dir.display()\n        )),', '        None => steps.push(String::new()),', LU),
    ('S36', SE, "    if mode == Mode::User {\n        // The service may write its socket's directory alone besides its", "    if false {\n        // The service may write its socket's directory alone besides its", LU),
    ('S37', SE, '    if mode == Mode::System {\n        let commands = system_roots_commands(false);', '    if false {\n        let commands = system_roots_commands(false);', LU),
    ('S38', SE, '            .map_or_else(String::new, |addr| format!(", tcp {addr}"))', '            .map_or_else(String::new, |_| String::new())', LU),
    ('S39', SE, '    if !service_user_exists {', '    if false {', LU),
    ('S40', SE, '    commands.push(words(format!("chmod 0700 {data}")));', '    commands.push(words(format!("chmod 0755 {data}")));', LU),
    ('S41', SE, '        "chown {SERVICE_USER}:{SERVICE_USER} {config} {data} {runtime}"', '        "chown {SERVICE_USER}:{SERVICE_USER} {config} {data}"', LU),
    # --- `init` as a command of its own.
    ('S42', SE, '    argv.push("--password-stdin".to_string());', '    argv.push("--no-password-stdin".to_string());', LU),
    ('S43', SE, '    if init.form == InitForm::System {\n        argv.splice(', '    if false {\n        argv.splice(', LU),
    ('S44', SE, '        InitForm::User => argv.push("--user".to_string()),', '        InitForm::User => argv.push("--system".to_string()),', LU),
    # --- the commands the installer runs.
    ('S45', SE, 'fn run_command(argv: &[String]) -> Result<Output, ServiceError> {\n    let output = Command::new(&argv[0])\n        .args(&argv[1..])\n        .output()\n        .map_err(ServiceError::Io)?;\n    if output.status.success() {', 'fn run_command(argv: &[String]) -> Result<Output, ServiceError> {\n    let output = Command::new(&argv[0])\n        .args(&argv[1..])\n        .output()\n        .map_err(ServiceError::Io)?;\n    if true {', LU),
    ('S46', SE, '    let output = child.wait_with_output().map_err(ServiceError::Io)?;\n    if output.status.success() {', '    let output = child.wait_with_output().map_err(ServiceError::Io)?;\n    if true {', LU),
    ('S47', SE, '            let text = if output.status.success() {\n                &output.stdout\n            } else {\n                &output.stderr\n            };', '            let text = &output.stderr;', LI),
    ('S48', SE, '        Ok(output) if output.status.success() => Ok(()),', '        Ok(output) => Ok(()),', LI),
    ('S49', SE, '    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644))?;', '    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;', LU),
    ('S50', SE, '    if let Some(dir) = path.parent() {', '    if let Some(dir) = path.parent().filter(|_| false) {', LU),
    # --- the listener's wait.
    ('S51', SE, '        let socket = std::os::unix::net::UnixStream::connect(&standing.socket).is_ok();', '        let socket = true;', LU),
    ('S52', SE, '            .is_none_or(|addr| TcpStream::connect(addr).is_ok());', '            .is_none_or(|_| true);', LU),
    ('S53', SE, '        if Instant::now() >= by {', '        if false {', LU),
    ('S54', SE, '                within.as_secs(),', '                within.as_secs() + 1,', LU),
    # --- what is printed of a standing.
    ('S55', SE, '    if standing.tcp.is_some() {\n        lines.push(format!("export ICELATTE_URL={url}"));', '    if false {\n        lines.push(format!("export ICELATTE_URL={url}"));', LU),
    ('S56', SE, '    if let Some(addr) = standing.tcp {\n        lines.push(format!("tcp            {addr}   STARTTLS at origin"));', '    if let Some(addr) = standing.tcp.filter(|_| false) {\n        lines.push(format!("tcp            {addr}   STARTTLS at origin"));', LU),
    ('S57', SE, '    if mode == Mode::User {\n        lines.push(\n            "at every boot', '    if false {\n        lines.push(\n            "at every boot', LU),
    ('S58', SE, '            .unwrap_or_else(|| init::DEFAULT_SUBJECT.to_string())\n    ));', '            .unwrap_or_else(String::new)\n    ));', LU),
    ('S59', SE, '        if standing.unreadable {', '        if false {', LU),
    ('S60', SE, '    let socket = if std::os::unix::net::UnixStream::connect(&standing.socket).is_ok() {\n        "answering"', '    let socket = if false {\n        "answering"', LU),
    ('S61', SE, '            if TcpStream::connect(addr).is_ok() {\n                "answering"', '            if false {\n                "answering"', LU),
    # --- `install`: every refusal before anything is written.
    ('S62', SE, '    if unit_path.exists() {\n        return Err(ServiceError::AlreadyInstalled { unit: unit_path });', '    if false {\n        return Err(ServiceError::AlreadyInstalled { unit: unit_path });', LI),
    ('S63', SE, '    if *dry_run {', '    if false {', LI),
    ('S64', SE, '    if mode == Mode::System && !layout::running_as_root() {\n        // SAFETY: `geteuid` has no preconditions.\n        return Err(ServiceError::NotRoot {\n            euid: unsafe { libc::geteuid() },\n        });\n    }\n    if mode == Mode::User {\n        user_manager()?;', '    if false {\n        // SAFETY: `geteuid` has no preconditions.\n        return Err(ServiceError::NotRoot {\n            euid: unsafe { libc::geteuid() },\n        });\n    }\n    if mode == Mode::User {\n        user_manager()?;', LI),
    ('S65', SE, '    if mode == Mode::User {\n        user_manager()?;\n    }', '    if false {\n        user_manager()?;\n    }', LI),
    ('S66', SE, '    if std::os::unix::net::UnixStream::connect(&plan.after.socket).is_ok() {', '    if false {', LI),
    # --- `uninstall`: root's to take back; the unit gone.
    ('S67', SE, '    if mode == Mode::System && !layout::running_as_root() {\n        // SAFETY: `geteuid` has no preconditions.\n        return Err(ServiceError::NotRoot {\n            euid: unsafe { libc::geteuid() },\n        });\n    }\n    let unit = mode.unit_path()?;\n    if !unit.exists() {', '    if false {\n        // SAFETY: `geteuid` has no preconditions.\n        return Err(ServiceError::NotRoot {\n            euid: unsafe { libc::geteuid() },\n        });\n    }\n    let unit = mode.unit_path()?;\n    if !unit.exists() {', LI),
    ('S68', SE, '    if unit.exists() {\n        lines.push(format!("unit           installed: {}", unit.display()));', '    if false {\n        lines.push(format!("unit           installed: {}", unit.display()));', LI),
    # --- the binary: what it says and how it ends.
    ('M01', MA, 'fn service_command(args: &[&str]) -> ExitCode {\n    if args == ["--help"] || args == ["-h"] {', 'fn service_command(args: &[&str]) -> ExitCode {\n    if false {', LI),
    ('M02', MA, '    let command = match service::parse_args(&words) {\n        Ok(command) => command,\n        Err(e) => {\n            eprintln!("service: {e}");\n            return ExitCode::FAILURE;', '    let command = match service::parse_args(&words) {\n        Ok(command) => command,\n        Err(e) => {\n            eprintln!("service: {e}");\n            return ExitCode::SUCCESS;', LI),
    ('M03', MA, '        Ok(report) => {\n            print!("{report}");\n            ExitCode::SUCCESS\n        }\n        Err(e) => {\n            eprintln!("service: {e}");', '        Ok(report) => {\n            ExitCode::SUCCESS\n        }\n        Err(e) => {\n            eprintln!("service: {e}");', LI),
    # --- install.sh: the archive is what its checksum names, and nothing else.
    ('I01', IN, '    [ "$expected" = "$found" ] || refuse', '    [ "$expected" = "$found" ] || true', LS),
    ('I02', IN, '    [ -f "$ARCHIVE.sha256" ] || refuse "no checksum beside $ARCHIVE ($ARCHIVE.sha256)"', '    :', LS),
    ('I03', IN, '            /* | */../* | ../* | */..) refuse "the archive has an entry outside its tree: $entry" ;;', '            /*) refuse "the archive has an entry outside its tree: $entry" ;;', LS),
    ('I04', IN, '    install -m 0755 -- "$binary"', '    install -m 0644 -- "$binary"', LS),
    ('I05', IN, '    version="$("$PREFIX/bin/$binary" --version)" || refuse "$PREFIX/bin/$binary does not run here"', '    version="$("$PREFIX/bin/$binary" --version)" || true', LS),
    ('I06', IN, '        [ "$(printf \'%s\\n\' "$found" | wc -l)" -eq 1 ] || refuse "more than one $name in the archive"', '        :', LS),
    ('I07', IN, '            [ "$name" = icelatte-pooler ] || refuse "no $name in the archive"', '            :', LS),
    ('I08', IN, '            fetch "$ARCHIVE.sha256" "$WORK/archive.tar.gz.sha256"\n', '            :\n', LS),
    # --- install.sh: the arguments.
    ('I09', IN, '[ -n "$ARCHIVE" ] && [ "$NAMED" -eq 1 ] && refuse "--archive and --version name one source: one of them"', '[ -n "$ARCHIVE" ] && [ "$NAMED" -eq 1 ] && true', LS),
    ('I10', IN, '[ "$SERVICE" -eq 1 ] || [ -z "$MODE" ] || refuse "--$MODE says which service: it needs --service"', '[ "$SERVICE" -eq 1 ] || [ -z "$MODE" ] || true', LS),
    ('I11', IN, '[ "$SERVICE" -eq 0 ] || [ -n "$MODE" ] || refuse "--service needs --user or --system"', '[ "$SERVICE" -eq 0 ] || [ -n "$MODE" ] || true', LS),
    ('I12', IN, '[ "$SERVICE" -eq 1 ] || [ -z "$TCP" ] || refuse "--tcp is the service\'s: it needs --service"', '[ "$SERVICE" -eq 1 ] || [ -z "$TCP" ] || true', LS),
    ('I13', IN, '    *) refuse "--prefix is absolute: \'$PREFIX\' is not" ;;', '    *) ;;', LS),
    ('I14', IN, '    set -- service install "--$MODE"', '    set -- service install "--user"', LS),
    ('I15', IN, '    [ -z "$TCP" ] || set -- "$@" --tcp "$TCP"', '    [ -z "$TCP" ] || set -- "$@"', LS),
    ('I16', IN, '    exec "$PREFIX/bin/icelatte" "$@"', '    exec "$PREFIX/bin/icelatte"', LS),
    ('I17', IN, '[ -n "$ARCHIVE" ] || [ -z "$VERSION" ] || ARCHIVE="$RELEASES/v${VERSION#v}/icelatte-v${VERSION#v}-$(target).tar.gz"', '[ -n "$ARCHIVE" ] || [ -z "$VERSION" ] || ARCHIVE="$RELEASES/${VERSION#v}/icelatte-v${VERSION#v}-$(target).tar.gz"', LS),
    ('I18', IN, '        x86_64 | amd64) machine=x86_64 ;;', '        x86_64 | amd64) machine=amd64 ;;', LS),
    ('I19', IN, '    if [ -f "$dir/Cargo.toml" ] && [ -d "$dir/crates/icelatte" ]; then', '    if [ -f "$dir/Cargo.toml" ]; then', LS),
    # --- install.sh: the dry run.
    ('I20', IN, '    *":$PREFIX/bin:"*) ON_PATH="is on the PATH" ;;', '    *) ON_PATH="is on the PATH" ;;', LS),
    ('I21', IN, '    if [ -f "$0" ]; then\n        sed -n \'2,/^# A POSIX shell/p\' "$0"', '    if false; then\n        sed -n \'2,/^# A POSIX shell/p\' "$0"', LS),
    ('I22', IN, '    if [ "$SERVICE" -eq 1 ]; then\n        ASKED="$PREFIX/bin/icelatte $*"', '    if true; then\n        ASKED="$PREFIX/bin/icelatte $*"', LS),
]
