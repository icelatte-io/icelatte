"""T-422 mutants (BACKLOG ED-99, ED-100; DEC-61): refuse missing secrets.toml
in serve and user list/passwd/drop (and user create via config), allow creation
only through explicit --secrets, and emit uniform non-oracle AUTH_FAILED hint.
"""

SEC_TEST = ["cargo", "test", "-p", "icelatte-wire", "--test", "secrets_file"]
HOST_TEST = [
    "cargo",
    "test",
    "-p",
    "icelatte",
    "--test",
    "host_serve",
    "t422_missing_secrets_refuses_and_auth_failed_hint_is_uniform",
]
USER_TEST = [
    "cargo",
    "test",
    "-p",
    "icelatte-cli",
    "--test",
    "user_cli",
    "t422_missing_secrets_refuses_without_split_brain",
]

SECRETS = "crates/icelatte-wire/src/secrets.rs"
HOST_SERVE = "crates/icelatte/src/host_serve.rs"
SERVE = "crates/icelatte/src/serve.rs"
USER = "cli/src/user.rs"

MUTANTS = [
    (
        "M01",
        SECRETS,
        "    pub fn load(path: &Path) -> Result<Self, SecretsError> {\n"
        "        let text = fs::read_to_string(path).map_err(|e| match e.kind() {\n"
        "            std::io::ErrorKind::NotFound => SecretsError::Missing {\n"
        "                path: path.to_path_buf(),\n"
        "            },\n"
        "            _ => io(path, e),\n"
        "        })?;\n"
        "        check_private(path)?;\n"
        "        Self::parse(&text)\n"
        "    }",
        "    pub fn load(path: &Path) -> Result<Self, SecretsError> {\n"
        "        Self::load_or_empty(path)\n"
        "    }",
        SEC_TEST,
    ),
    (
        "M02",
        SECRETS,
        "    pub fn load_or_empty(path: &Path) -> Result<Self, SecretsError> {\n"
        "        match fs::read_to_string(path) {\n"
        "            Ok(text) => {\n"
        "                check_private(path)?;\n"
        "                Self::parse(&text)\n"
        "            }\n"
        "            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),\n"
        "            Err(e) => Err(io(path, e)),\n"
        "        }\n"
        "    }",
        "    pub fn load_or_empty(path: &Path) -> Result<Self, SecretsError> {\n"
        "        match fs::read_to_string(path) {\n"
        "            Ok(text) => Self::parse(&text),\n"
        "            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),\n"
        "            Err(e) => Err(io(path, e)),\n"
        "        }\n"
        "    }",
        SEC_TEST,
    ),
    (
        "M03",
        HOST_SERVE,
        "    let secrets = SecretsFile::load(&verifier_path).map_err(|e| match e {",
        "    let secrets = SecretsFile::load_or_empty(&verifier_path).map_err(|e| match e {",
        HOST_TEST,
    ),
    (
        "M04",
        SERVE,
        '    const AUTH_FAILED_HINT: &str = "authentication failed";',
        '    const AUTH_FAILED_HINT: &str = "";',
        HOST_TEST,
    ),
    (
        "M05",
        SERVE,
        "        let hint = if hint.is_empty() {\n"
        "            AUTH_FAILED_HINT\n"
        "        } else {\n"
        "            hint\n"
        "        };",
        "        let _ = AUTH_FAILED_HINT;",
        HOST_TEST,
    ),
    (
        "M06",
        USER,
        "    let mut file = if global.secrets().is_some() {\n"
        "        SecretsFile::load_or_empty(&path)?\n"
        "    } else {\n"
        "        load_existing(global, &path)?\n"
        "    };",
        "    let mut file = SecretsFile::load_or_empty(&path)?;",
        USER_TEST,
    ),
    (
        "M07",
        USER,
        "fn passwd(global: &Global, name: &str, stdin: bool, out: &mut Out) -> Result<(), CliError> {\n"
        "    let path = secrets_path(global)?;\n"
        "    let mut file = load_existing(global, &path)?;",
        "fn passwd(global: &Global, name: &str, stdin: bool, out: &mut Out) -> Result<(), CliError> {\n"
        "    let path = secrets_path(global)?;\n"
        "    let mut file = SecretsFile::load_or_empty(&path)?;",
        USER_TEST,
    ),
    (
        "M08",
        USER,
        "    let mut file = load_existing(global, &path)?;\n"
        "    if !file.remove(name) {",
        "    let mut file = SecretsFile::load_or_empty(&path)?;\n"
        "    if !file.remove(name) {",
        USER_TEST,
    ),
    (
        "M09",
        USER,
        "fn list(global: &Global, out: &mut Out) -> Result<(), CliError> {\n"
        "    let path = secrets_path(global)?;\n"
        "    let file = load_existing(global, &path)?;",
        "fn list(global: &Global, out: &mut Out) -> Result<(), CliError> {\n"
        "    let path = secrets_path(global)?;\n"
        "    let file = SecretsFile::load_or_empty(&path)?;",
        USER_TEST,
    ),
]
