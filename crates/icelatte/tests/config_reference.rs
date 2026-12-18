//! The configuration key reference (`icelatte::config::reference`) is the
//! single source of `docs/reference/config-keys.md`, and it says what the
//! code does: every key, in file order; every clamp, unit and value set the
//! one `validate` enforces; every reload class the one `plan_reload` applies;
//! and the committed page equal to what the module prints.

use icelatte::config::reference::{KEYS, Kind, RESERVED, Reload};
use icelatte::config::reload::plan_reload;
use icelatte::config::{ConfigError, HostConfig, parse_config, profiles, reference};
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const PAGE: &str = "docs/reference/config-keys.md";

/// The `dev` profile as a TOML table, ready to be changed one key at a time.
fn dev_table() -> toml::Value {
    toml::from_str(
        &profiles::load_profile("dev")
            .expect("the dev profile")
            .to_toml()
            .expect("it serializes"),
    )
    .expect("a table")
}

/// Every leaf of a table, as a dotted key, in the table's own (alphabetical) order.
fn dotted(value: &toml::Value, prefix: &str, out: &mut Vec<String>) {
    for (name, value) in value.as_table().expect("a table") {
        let path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}.{name}")
        };
        match value {
            toml::Value::Table(_) => dotted(value, &path, out),
            _ => out.push(path),
        }
    }
}

/// Every key of a configuration file, as it is written: the line's section
/// and the line's key, in the file's order.
fn file_order(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut section = String::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line.trim_matches(['[', ']']).to_string();
        } else if let Some((key, _)) = line.split_once('=') {
            let key = key.trim();
            out.push(if section.is_empty() {
                key.to_string()
            } else {
                format!("{section}.{key}")
            });
        }
    }
    out
}

fn set(table: &mut toml::Value, path: &str, value: toml::Value) {
    let mut at = table;
    let mut parts = path.split('.').peekable();
    while let Some(part) = parts.next() {
        let table = at.as_table_mut().expect("a table");
        if parts.peek().is_none() {
            table.insert(part.to_string(), value);
            return;
        }
        at = table.get_mut(part).expect("the section");
    }
}

fn get<'a>(table: &'a toml::Value, path: &str) -> &'a toml::Value {
    path.split('.')
        .try_fold(table, |at, part| at.get(part))
        .expect("the key")
}

fn parse(table: &toml::Value) -> Result<HostConfig, ConfigError> {
    parse_config(&toml::to_string(table).expect("the table serializes"))
}

fn refusal(table: &toml::Value, key: &str) -> String {
    let err = parse(table)
        .err()
        .unwrap_or_else(|| panic!("`{key}` accepts a value outside its range"));
    assert!(
        err.message.contains(key),
        "the refusal names `{key}`: {}",
        err.message
    );
    err.message
}

/// The table lists every key of the configuration exactly once, in the order
/// a file is written.
#[test]
fn the_table_is_every_key_in_file_order() {
    let text = profiles::load_profile("dev")
        .expect("the dev profile")
        .to_toml()
        .expect("it serializes");
    let listed: Vec<&str> = KEYS.iter().map(|key| key.path).collect();
    assert_eq!(
        file_order(&text),
        listed,
        "a key of the configuration that the table lacks, or lists twice, or in another order"
    );
    let mut keys = Vec::new();
    dotted(&dev_table(), "", &mut keys);
    let mut sorted = listed.clone();
    sorted.sort_unstable();
    assert_eq!(keys, sorted);
    for key in RESERVED {
        assert!(listed.contains(&key), "`{key}` is reserved but is no key");
    }
}

/// Every range in the table is the one `validate` enforces: both ends are
/// accepted, one step beyond each is refused naming the key and its unit.
#[test]
fn every_range_is_the_one_validate_enforces() {
    for key in KEYS {
        let Kind::Number { unit, min, max } = key.kind else {
            continue;
        };
        for edge in [min, max] {
            let mut table = dev_table();
            set(&mut table, key.path, toml::Value::Integer(edge as i64));
            parse(&table).unwrap_or_else(|e| {
                panic!("`{}` refuses its own edge {edge}: {}", key.path, e.message)
            });
        }
        if min > 0 {
            let mut table = dev_table();
            set(&mut table, key.path, toml::Value::Integer(min as i64 - 1));
            let message = refusal(&table, key.path);
            assert!(
                message.contains(&format!(" {} outside safety clamp", unit)),
                "{message}"
            );
        }
        let mut table = dev_table();
        set(&mut table, key.path, toml::Value::Integer(max as i64 + 1));
        refusal(&table, key.path);
    }
}

/// Every value set in the table is the one the file reader accepts.
#[test]
fn every_value_set_is_the_one_the_file_reader_accepts() {
    for key in KEYS {
        let mut table = dev_table();
        match key.kind {
            Kind::Number { .. } => {}
            Kind::OneOf { values } => {
                for word in values {
                    set(
                        &mut table,
                        key.path,
                        toml::Value::String((*word).to_string()),
                    );
                    parse(&table).unwrap_or_else(|e| {
                        panic!("`{}` refuses `{word}`: {}", key.path, e.message)
                    });
                }
                set(
                    &mut table,
                    key.path,
                    toml::Value::String("no-such-word".to_string()),
                );
                // An unknown word is refused naming its section and the word
                // (BACKLOG ED-107: not the key).
                let err = parse(&table).expect_err("an unknown word is refused");
                let section = key
                    .path
                    .split('.')
                    .next_back()
                    .map(|_| key.path.rsplit_once('.').expect("a section").0)
                    .expect("a section");
                assert!(
                    err.message.contains(&format!("[{section}]"))
                        && err.message.contains("no-such-word"),
                    "{err}"
                );
            }
            Kind::Bool => {
                let now = get(&table, key.path).as_bool().expect("a bool");
                set(&mut table, key.path, toml::Value::Boolean(!now));
                parse(&table).unwrap_or_else(|e| {
                    panic!("`{}` refuses the other bool: {}", key.path, e.message)
                });
            }
            Kind::Path | Kind::LogDest => {
                set(&mut table, key.path, toml::Value::String(String::new()));
                refusal(&table, key.path);
                set(
                    &mut table,
                    key.path,
                    toml::Value::String("/icelatte-elsewhere/file".to_string()),
                );
                parse(&table)
                    .unwrap_or_else(|e| panic!("`{}` refuses a path: {}", key.path, e.message));
            }
            Kind::OptionalPath => {
                set(&mut table, key.path, toml::Value::String(String::new()));
                parse(&table)
                    .unwrap_or_else(|e| panic!("`{}` refuses empty: {}", key.path, e.message));
            }
            Kind::Address => {
                set(
                    &mut table,
                    key.path,
                    toml::Value::String("127.0.0.1:7432".to_string()),
                );
                parse(&table)
                    .unwrap_or_else(|e| panic!("`{}` refuses an address: {}", key.path, e.message));
                set(&mut table, key.path, toml::Value::String(String::new()));
                parse(&table)
                    .unwrap_or_else(|e| panic!("`{}` refuses empty: {}", key.path, e.message));
                set(
                    &mut table,
                    key.path,
                    toml::Value::String("not an address".to_string()),
                );
                refusal(&table, key.path);
            }
        }
    }
}

/// The certificate, its key and the CAs are named together: one alone is
/// refused by key.
#[test]
fn the_tls_files_are_named_together() {
    let mut table = dev_table();
    set(
        &mut table,
        "auth.tls_cert_file",
        toml::Value::String("/icelatte-elsewhere/cert.pem".to_string()),
    );
    refusal(&table, "auth.tls_key_file");
    let mut table = dev_table();
    set(
        &mut table,
        "auth.tls_ca_file",
        toml::Value::String("/icelatte-elsewhere/ca.pem".to_string()),
    );
    refusal(&table, "auth.tls_ca_file");
}

/// Every reload class in the table is the one `plan_reload` applies: a `live`
/// key lands in `applied`, a `restart` key in `restart_required`.
#[test]
fn every_reload_class_is_the_one_a_reload_applies() {
    for key in KEYS {
        let mut table = dev_table();
        let touched = change(&mut table, &key);
        let next = parse(&table)
            .unwrap_or_else(|e| panic!("`{}` accepts no second value: {}", key.path, e.message));
        let mut live = profiles::load_profile("dev").expect("the dev profile");
        let outcome = plan_reload(&mut live, &next);
        for path in touched {
            let where_ = match key.reload {
                Reload::Live => &outcome.applied,
                Reload::Restart => &outcome.restart_required,
            };
            assert!(
                where_.contains(&path),
                "`{path}` is {:?}: applied {:?}, restart-required {:?}",
                key.reload,
                outcome.applied,
                outcome.restart_required
            );
        }
    }
}

/// Changes `key` to another valid value in `table`; the coupled keys it has
/// to change with, as dotted paths.
fn change(table: &mut toml::Value, key: &icelatte::config::reference::KeyRef) -> Vec<String> {
    let word = |text: &str| toml::Value::String(text.to_string());
    match key.kind {
        Kind::Number { min, max, .. } => {
            let now = get(table, key.path).as_integer().expect("an integer");
            set(
                table,
                key.path,
                toml::Value::Integer(if now != min as i64 {
                    min as i64
                } else {
                    max as i64
                }),
            );
        }
        Kind::Bool => set(
            table,
            key.path,
            toml::Value::Boolean(!get(table, key.path).as_bool().expect("a bool")),
        ),
        Kind::OneOf { values } => {
            let now = get(table, key.path).as_str().expect("a word").to_string();
            set(
                table,
                key.path,
                word(values.iter().find(|v| **v != now).expect("another word")),
            );
        }
        Kind::Address => {
            let now = get(table, key.path).as_str().expect("a word").to_string();
            set(
                table,
                key.path,
                word(if now.is_empty() { "127.0.0.1:7432" } else { "" }),
            );
        }
        Kind::LogDest => {
            let now = get(table, key.path).as_str().expect("a word").to_string();
            set(
                table,
                key.path,
                word(if now == "stderr" {
                    "/icelatte-elsewhere/log.json"
                } else {
                    "stderr"
                }),
            );
        }
        Kind::Path | Kind::OptionalPath if key.path.starts_with("auth.tls_") => {
            set(
                table,
                "auth.tls_cert_file",
                word("/icelatte-elsewhere/cert.pem"),
            );
            set(
                table,
                "auth.tls_key_file",
                word("/icelatte-elsewhere/key.pem"),
            );
            set(
                table,
                "auth.tls_ca_file",
                word("/icelatte-elsewhere/ca.pem"),
            );
            return [
                "auth.tls_cert_file",
                "auth.tls_key_file",
                "auth.tls_ca_file",
            ]
            .map(String::from)
            .to_vec();
        }
        Kind::Path | Kind::OptionalPath => set(table, key.path, word("/icelatte-elsewhere/file")),
    }
    vec![key.path.to_string()]
}

/// The committed page is what the module prints. `ICELATTE_BLESS_REFERENCE=1`
/// rewrites it — after a change to the table, to a profile or to a clamp.
#[test]
fn the_committed_page_is_what_the_module_prints() {
    let page = reference::markdown().expect("the four profiles load");
    let path = repo_root().join(PAGE);
    if std::env::var_os("ICELATTE_BLESS_REFERENCE").is_some() {
        std::fs::write(&path, &page).expect("the page is written");
        return;
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    let line = page
        .lines()
        .zip(committed.lines())
        .position(|(a, b)| a != b)
        .unwrap_or(page.lines().count());
    assert!(
        committed == page,
        "{PAGE} differs from `icelatte::config::reference::markdown` at line {} — run \
         `ICELATTE_BLESS_REFERENCE=1 cargo test -p icelatte --test config_reference` and commit the page",
        line + 1
    );
    // Two tables: the profiles' (three cells) and the keys' (nine).
    let (profiles_table, keys_table) = committed
        .split_once("\n| Key |")
        .expect("the table of the keys");
    for line in profiles_table
        .lines()
        .filter(|line| line.starts_with("| `"))
    {
        assert_eq!(
            line.split(" | ").count(),
            3,
            "a profile's row has three cells: {line}"
        );
    }
    for line in keys_table.lines().filter(|line| line.starts_with("| `")) {
        let cells = line.split(" | ").count();
        assert_eq!(cells, 9, "a row has nine cells: {line}");
    }
}

/// The page says what the four profiles are (T-430.8): the columns are titled
/// as the profiles they hold, the one `init` writes is marked in its title,
/// and where a profile differs most is its own value — read from its file,
/// never typed once — so a profile that changes is said truthfully.
#[test]
fn the_page_says_what_the_profiles_are_and_which_one_init_writes() {
    let page = reference::markdown().expect("the page");
    let default = icelatte::init::DEFAULT_PROFILE;
    let mut titles = Vec::new();
    for name in ["dev", "laptop", "server", "analytics"] {
        titles.push(format!(
            "Profile `{name}`{}",
            if name == default { " (default)" } else { "" }
        ));
    }
    assert!(
        page.contains(&format!(
            "| Key | Values | Reload | Status | {} | What it does |",
            titles.join(" | ")
        )),
        "{page}"
    );
    // The section stands before the table.
    let before_table = page.split("\n| Key |").next().expect("the table");
    let section = before_table
        .split("## The four profiles")
        .nth(1)
        .expect("the section on the profiles");
    for name in ["dev", "laptop", "server", "analytics"] {
        let profile = profiles::load_profile(name).expect("a profile");
        let table: toml::Value =
            toml::from_str(&profile.to_toml().expect("it serializes")).expect("a table");
        // A value as the page prints it: a word without the quotes of a TOML string.
        let at = |path: &str| -> String {
            path.split('.')
                .fold(&table, |t, part| &t[part])
                .to_string()
                .trim_matches('"')
                .to_string()
        };
        let row = format!(
            "| `{name}`{}",
            if name == default { " (default)" } else { "" }
        );
        let line = section
            .lines()
            .find(|line| line.starts_with(&row))
            .unwrap_or_else(|| panic!("{name} has no row: {section}"));
        for said in [
            format!("| {} sessions; ", at("network.session_target")),
            format!("; {} worker threads; ", at("resources.worker_threads")),
            format!("; a {} ms timer tick; ", at("engine.timer_wheel_tick_ms")),
            format!(
                "; a `{}` log at `{}` |",
                at("observability.log_format"),
                at("observability.log_level")
            ),
        ] {
            assert!(line.contains(&said), "{line} does not say `{said}`");
        }
    }
    assert!(
        section.contains(&format!(
            "`icelatte init` writes `{default}` when no `--profile` is named"
        )) && section.contains("the Docker image does the same")
            && section.contains("`icelatte serve` takes no profile by default"),
        "{section}"
    );
    assert!(!page.contains("Four profiles ship"), "{page}");
}
