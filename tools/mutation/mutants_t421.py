"""T-421 mutants (BACKLOG ED-98): dynamic hot reload of secrets.toml and
identity.toml on mtime/inode change at authentication and on admin
ReloadPolicyTable, keeping previous auth state intact on malformed/missing
replacements.
"""

SEC_TEST = ["cargo", "test", "-p", "icelatte-wire", "--test", "secrets_file"]
HOST_TEST = [
    "cargo",
    "test",
    "-p",
    "icelatte",
    "--test",
    "host_serve",
    "t421_hot_reload_secrets_and_identity_without_restart",
]
ADMIN_TEST = [
    "cargo",
    "test",
    "-p",
    "icelatte",
    "--test",
    "admin",
    "t421_reload_policy_table_reloads_secrets_and_identity_atomically",
]

SECRETS = "crates/icelatte-wire/src/secrets.rs"
HOST_SERVE = "crates/icelatte/src/host_serve.rs"
SERVE = "crates/icelatte/src/serve.rs"

MUTANTS = [
    (
        "M01",
        SECRETS,
        "    pub fn load_strict(path: &Path) -> Result<Self, SecretsError> {\n"
        "        let text = fs::read_to_string(path).map_err(|e| io(path, e))?;\n"
        "        check_private(path)?;\n"
        "        Self::parse(&text)\n"
        "    }",
        "    pub fn load_strict(path: &Path) -> Result<Self, SecretsError> {\n"
        "        Self::load(path)\n"
        "    }",
        SEC_TEST,
    ),
    (
        "M02",
        SECRETS,
        "    pub fn load_strict(path: &Path) -> Result<Self, SecretsError> {\n"
        "        let text = fs::read_to_string(path).map_err(|e| io(path, e))?;\n"
        "        check_private(path)?;\n"
        "        Self::parse(&text)\n"
        "    }",
        "    pub fn load_strict(path: &Path) -> Result<Self, SecretsError> {\n"
        "        let text = fs::read_to_string(path).map_err(|e| io(path, e))?;\n"
        "        Self::parse(&text)\n"
        "    }",
        HOST_TEST,
    ),
    (
        "M03",
        HOST_SERVE,
        "            verifier_path: Some(under(\n"
        "                located,\n"
        "                &config.auth.verifier_path,\n"
        "                \"auth.verifier_path\",\n"
        "            )?),",
        "            verifier_path: None,",
        HOST_TEST,
    ),
    (
        "M04",
        HOST_SERVE,
        "            identity_map_path: Some(under(\n"
        "                located,\n"
        "                &config.auth.identity_map_path,\n"
        "                \"auth.identity_map_path\",\n"
        "            )?),",
        "            identity_map_path: None,",
        HOST_TEST,
    ),
    (
        "M05",
        SERVE,
        "    shared.refresh_auth_files();\n    let (decision, server_final) = {",
        "    let (decision, server_final) = {",
        HOST_TEST,
    ),
    (
        "M06",
        SERVE,
        "        self.shared.refresh_auth_files();\n        let mut engine = locked(&self.shared.auth);",
        "        let mut engine = locked(&self.shared.auth);",
        ADMIN_TEST,
    ),
    (
        "M07",
        SERVE,
        "                self.shared.refresh_auth_files();\n                let engine = locked(&self.shared.auth);",
        "                let engine = locked(&self.shared.auth);",
        ADMIN_TEST,
    ),
    (
        "M08",
        SERVE,
        "                        Err(e) => {\n"
        "                            state.secrets_seen = Some(stamp);\n"
        "                            tracing::warn!(\n"
        "                                target: \"icelatte::security\",\n"
        "                                event = \"security.secrets_reload_failed\",\n"
        "                                kind = e.kind(),\n"
        "                                \"secrets file reload failed; keeping previous verifiers\"\n"
        "                            );\n"
        "                        }",
        "                        Err(e) => {\n"
        "                            locked(&self.auth).scram_verifiers.clear();\n"
        "                            state.secrets_seen = Some(stamp);\n"
        "                            let _ = e.kind();\n"
        "                        }",
        HOST_TEST,
    ),
    (
        "M09",
        SERVE,
        "                Ok(None) if state.secrets_seen.is_some() => {\n"
        "                    state.secrets_seen = None;\n"
        "                    tracing::warn!(\n"
        "                        target: \"icelatte::security\",\n"
        "                        event = \"security.secrets_reload_failed\",\n"
        "                        kind = \"not_found\",\n"
        "                        \"secrets file missing; keeping previous verifiers\"\n"
        "                    );\n"
        "                }",
        "                Ok(None) if state.secrets_seen.is_some() => {\n"
        "                    locked(&self.auth).scram_verifiers.clear();\n"
        "                    state.secrets_seen = None;\n"
        "                }",
        HOST_TEST,
    ),
    (
        "M10",
        SERVE,
        "                        Err(reason) => {\n"
        "                            state.identity_seen = Some(stamp);\n"
        "                            tracing::warn!(\n"
        "                                target: \"icelatte::security\",\n"
        "                                event = \"security.identity_map_reload_failed\",\n"
        "                                reason = %reason,\n"
        "                                \"identity map reload failed; keeping previous identity map\"\n"
        "                            );\n"
        "                        }",
        "                        Err(reason) => {\n"
        "                            locked(&self.auth).uds_map.clear();\n"
        "                            state.identity_seen = Some(stamp);\n"
        "                            let _ = reason;\n"
        "                        }",
        HOST_TEST,
    ),
    (
        "M11",
        SERVE,
        "                    if let Some((verifiers, stamp)) = new_secrets {\n"
        "                        let subjects = verifiers.len();\n"
        "                        engine.scram_verifiers = verifiers;\n"
        "                        files.secrets_seen = stamp;",
        "                    if let Some((verifiers, stamp)) = new_secrets {\n"
        "                        let subjects = verifiers.len();\n"
        "                        let _ = verifiers;\n"
        "                        files.secrets_seen = stamp;",
        ADMIN_TEST,
    ),
    (
        "M12",
        SERVE,
        "                    if let Some((map, stamp)) = new_identity {\n"
        "                        let uds = map.uds.len();\n"
        "                        let certs = map.certs.len();\n"
        "                        engine.uds_map = map.uds;\n"
        "                        engine.cert_map = map.certs;\n"
        "                        files.identity_seen = stamp;",
        "                    if let Some((map, stamp)) = new_identity {\n"
        "                        let uds = map.uds.len();\n"
        "                        let certs = map.certs.len();\n"
        "                        let _ = map;\n"
        "                        files.identity_seen = stamp;",
        ADMIN_TEST,
    ),
    (
        "M13",
        SERVE,
        "                let table = PolicyTable::from_toml(&text).map_err(AdminError::InvalidArgument)?;\n"
        "                let new_secrets = match &self.shared.verifier_path {",
        "                let table = PolicyTable::from_toml(&text).map_err(AdminError::InvalidArgument)?;\n"
        "                locked(&self.shared.auth).policy = table.clone();\n"
        "                let new_secrets = match &self.shared.verifier_path {",
        ADMIN_TEST,
    ),
    (
        "M14",
        SERVE,
        "                        ino: meta.ino(),",
        "                        ino: 0,",
        HOST_TEST,
    ),
]
