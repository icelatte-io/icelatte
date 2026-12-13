//! The reference pages of the kernel's registries —
//! `docs/reference/error-codes.md` and `docs/reference/metrics.md` — are
//! printed from the registries themselves: every code with the name and the
//! meaning the kernel answers with, every metric with the type, the labels
//! and the help its exposition carries. A test compares each committed page
//! with what is printed here.

use icelatte_tx::codes;
use icelatte_tx::lock::LockStats;
use icelatte_tx::{MetricsSnapshot, OpCounters, OpKind, ReadKind};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn blessed() -> bool {
    std::env::var_os("ICELATTE_BLESS_REFERENCE").is_some()
}

/// The page as committed equals what is printed; the blessing rewrites it.
fn check_or_write(rel: &str, page: &str) {
    let path = repo_root().join(rel);
    if blessed() {
        std::fs::write(&path, page).expect("the page is written");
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
        "{rel} differs from what the kernel's registry prints, at line {} — run \
         `ICELATTE_BLESS_REFERENCE=1 cargo test -p icelatte-tx --test reference_pages` and commit the page",
        line + 1
    );
}

/// Every code of the registry has a name and a meaning, and no other code has
/// either; the committed page lists them in the registry's order.
#[test]
fn the_error_codes_page_is_the_registry() {
    let all: Vec<u16> = (0x0301..=0x031C).chain([0x03FF]).collect();
    let mut page = String::new();
    write!(
        page,
        "---\n\
         title: Error codes\n\
         description: Every code a refusal carries — its number on the wire, its name on the command line, and what it means.\n\
         slug: reference/error-codes\n\
         category: reference\n\
         generated: true\n\
         ---\n\n\
         # Error codes\n\n\
         A refused command answers with one code. On the command line it prints as `NAME: detail (hint: …)` on standard error and the exit status is 1; over the network the reply carries the code's number. A code names one kind of failure; the detail and the hint say what was refused and, where alternatives exist, what would be accepted.\n\n\
         This page is generated from the kernel's own registry of codes.\n\n\
         | Code | Name | Meaning |\n\
         |---|---|---|\n"
    )
    .expect("a String");
    for code in all {
        let name = codes::name(code);
        let meaning = codes::meaning(code);
        assert!(!name.is_empty(), "code {code:#06x} has no name");
        assert!(
            !meaning.is_empty(),
            "code {code:#06x} ({name}) has no meaning"
        );
        writeln!(page, "| `{:#06X}` | `{name}` | {meaning} |", code).expect("a String");
    }
    assert!(
        codes::name(0x0300).is_empty() && codes::meaning(0x0300).is_empty(),
        "a code outside the registry has neither"
    );
    assert!(
        codes::name(0x031D).is_empty() && codes::meaning(0x031D).is_empty(),
        "0x031D is not in the registry"
    );
    page.push_str("\nA code a later version adds keeps every number above; a client that meets a number it does not know reports it as an unknown code, never as a success.\n");
    check_or_write("docs/reference/error-codes.md", &page);
}

/// A snapshot that carries every family of the exposition, with a sample of
/// each labelled kind.
fn snapshot() -> MetricsSnapshot {
    let counters = OpCounters {
        committed: 1,
        ..OpCounters::default()
    };
    MetricsSnapshot {
        ops: OpKind::ALL.iter().map(|kind| (*kind, counters)).collect(),
        reads: [
            ReadKind::Snapshot,
            ReadKind::NodeRead,
            ReadKind::CursorOpen,
            ReadKind::CursorFetch,
            ReadKind::CursorClose,
            ReadKind::Blockers,
            ReadKind::History,
            ReadKind::SchemaRead,
        ]
        .iter()
        .map(|kind| (*kind, counters))
        .collect(),
        units_committed: 3,
        records_committed: 7,
        journal_bytes: 4096,
        first_lsn: 1,
        last_lsn: 4,
        first_us: 0,
        last_us: 2_000_000,
        worklist_depth_max: 5,
        worklist_depth_last: 2,
        propagation_steps: 9,
        poisoned: 0,
        lock: LockStats::default(),
        parts: 2,
        staging_cells: 10,
        cursors_open: 1,
        watch_buffer_events: 3,
        watch_events_dropped: 0,
        journal_bytes_since_checkpoint: 512,
        checkpoints_auto: 1,
        checkpoint_failures: 0,
        reader_seeks: 4,
        reader_resumes: 0,
    }
}

/// One metric family of an exposition.
#[derive(Default)]
struct Family {
    kind: String,
    help: String,
    /// The labels, and each one's values in the order first met.
    labels: Vec<(String, Vec<String>)>,
}

/// The families of an exposition text, in its order.
fn families(exposition: &str) -> Vec<(String, Family)> {
    let mut out: Vec<(String, Family)> = Vec::new();
    for line in exposition.lines() {
        if let Some(rest) = line.strip_prefix("# HELP ") {
            let (name, help) = rest.split_once(' ').expect("a help line");
            out.push((
                name.to_string(),
                Family {
                    help: help.to_string(),
                    ..Family::default()
                },
            ));
        } else if let Some(rest) = line.strip_prefix("# TYPE ") {
            let (name, kind) = rest.split_once(' ').expect("a type line");
            out.iter_mut()
                .find(|(n, _)| n == name)
                .expect("its family")
                .1
                .kind = kind.to_string();
        } else if let Some((head, _value)) = line.split_once(' ') {
            let (name, labels) = head.split_once('{').map_or((head, None), |(n, rest)| {
                (n, Some(rest.trim_end_matches('}')))
            });
            let family = &mut out
                .iter_mut()
                .find(|(n, _)| n == name)
                .expect("its family")
                .1;
            for label in labels
                .unwrap_or_default()
                .split(',')
                .filter(|l| !l.is_empty())
            {
                let (key, value) = label.split_once('=').expect("a label");
                let value = value.trim_matches('"').to_string();
                let entry = family.labels.iter_mut().find(|(k, _)| k == key);
                match entry {
                    Some((_, values)) => {
                        if !values.contains(&value) {
                            values.push(value);
                        }
                    }
                    None => family.labels.push((key.to_string(), vec![value])),
                }
            }
        }
    }
    out
}

/// The committed metrics page lists every family of the exposition — its
/// type, its labels with their values, and the help the exposition carries.
#[test]
fn the_metrics_page_is_the_exposition() {
    let families = families(&snapshot().exposition());
    assert!(
        families.len() >= 20,
        "the exposition carries every family: {}",
        families.len()
    );
    let mut page = String::new();
    write!(
        page,
        "---\n\
         title: Metrics\n\
         description: Every metric the admin plane exposes — its type, its labels and what it measures.\n\
         slug: reference/metrics\n\
         category: reference\n\
         generated: true\n\
         ---\n\n\
         # Metrics\n\n\
         The admin plane exposes every database's metrics in the Prometheus text format: `Metrics.Scrape` over gRPC returns the text for the database a call names, and `GET /metrics` on the admin listener's own address serves the same text for every served database, each sample labelled `database=\"<key>\"`. Both sit behind the admin listener's mutual TLS.\n\n\
         Every attempted operation ends in exactly one of three counts — committed, refused or rolled back — so the three add up to what was attempted. Counters grow since the Host opened the database; gauges read the kernel's state when the text was written.\n\n\
         This page is generated from the exposition itself.\n\n\
         | Metric | Type | Labels | What it measures |\n\
         |---|---|---|---|\n"
    )
    .expect("a String");
    for (name, family) in &families {
        assert!(
            !family.kind.is_empty() && !family.help.is_empty(),
            "{name}: typed and described"
        );
        let labels = family
            .labels
            .iter()
            .map(|(key, values)| {
                format!(
                    "`{key}`: {}",
                    values
                        .iter()
                        .map(|v| format!("`{v}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        writeln!(
            page,
            "| `{name}` | {} | {} | {} |",
            family.kind,
            if labels.is_empty() {
                "—".to_string()
            } else {
                labels
            },
            family.help
        )
        .expect("a String");
    }
    check_or_write("docs/reference/metrics.md", &page);
}
