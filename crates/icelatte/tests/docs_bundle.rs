//! The documentation bundle is what a release hands to the documentation
//! site (`engineering/docs-delivery.md`): `docs/` and the files its manifest
//! includes, reproducibly, with a checksum list. The bundle is built by the
//! same script in CI; this test runs that script and holds it to the
//! contract.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run(dir: &Path, program: &str, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("spawn {program} {}: {e}", args.join(" ")));
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// The gate refuses what it says it refuses, and passes the tree unchanged:
/// its selftest changes copies of the tree one way at a time.
#[test]
fn the_gate_refuses_what_it_says_it_refuses() {
    let (code, report, err) = run(&repo_root(), "python3", &["tools/docs/docs.py", "selftest"]);
    assert_eq!(code, 0, "{err}");
    assert!(report.starts_with("docs.py selftest passes"), "{report}");
}

/// The reference sync passes its own tests: every fetch path, and every
/// refusal, against a local server.
#[test]
fn the_reference_sync_passes_its_own_tests() {
    let (code, report, err) = run(
        &repo_root(),
        "python3",
        &["tools/docs/sync.py", "--selftest"],
    );
    assert_eq!(code, 0, "{err}");
    assert!(report.starts_with("sync.py selftest passes"), "{report}");
}

/// Two builds of one tree are one file: the bundle carries no time, no owner
/// and no order but the names'.
#[test]
fn two_builds_of_one_tree_are_one_file() {
    let scratch = icelatte_tests::scratch::Scratch::new("docs-bundle");
    let root = repo_root();
    let build = |name: &str| {
        let out = scratch.path().join(name);
        let (code, _, err) = run(
            &root,
            "python3",
            &[
                "tools/docs/docs.py",
                "bundle",
                "--out",
                out.to_str().expect("a path"),
                "--tag",
                "v0.0.0-test",
                "--commit",
                &"a".repeat(40),
            ],
        );
        assert_eq!(code, 0, "the bundle is built: {err}");
        std::fs::read(&out).expect("the bundle is written")
    };
    let first = build("first.tar.gz");
    let second = build("second.tar.gz");
    assert!(
        !first.is_empty() && first == second,
        "byte-identical builds of one tree"
    );
}

/// The bundle holds the documentation and the files the manifest includes —
/// and nothing of the engineering tree, the source or the tools; its version
/// is the workspace's; its checksum list holds.
#[test]
fn the_bundle_is_the_documentation_and_holds_its_checksum_list() {
    let scratch = icelatte_tests::scratch::Scratch::new("docs-bundle-contents");
    let root = repo_root();
    let bundle = scratch.path().join("bundle.tar.gz");
    let (code, _, err) = run(
        &root,
        "python3",
        &[
            "tools/docs/docs.py",
            "bundle",
            "--out",
            bundle.to_str().expect("a path"),
        ],
    );
    assert_eq!(code, 0, "{err}");

    let (code, listing, err) = run(&root, "tar", &["-tzf", bundle.to_str().expect("a path")]);
    assert_eq!(code, 0, "{err}");
    let members: Vec<&str> = listing.lines().collect();
    for wanted in [
        "docs/manifest.json",
        "docs/README.md",
        "docs-bundle.json",
        "SHA256SUMS",
    ] {
        assert!(
            members.contains(&wanted),
            "the bundle holds {wanted}: {listing}"
        );
    }
    assert!(
        members
            .iter()
            .any(|m| m.starts_with("docs/reference/config-keys.md")),
        "the generated reference pages are in: {listing}"
    );
    for member in &members {
        assert!(
            member.starts_with("docs/")
                || member.starts_with("examples/")
                || [
                    "CHANGELOG.md",
                    "docs-bundle.json",
                    "SHA256SUMS",
                    "llms.txt",
                    "llms-full.txt"
                ]
                .contains(member),
            "the bundle holds nothing but the documentation, the files a page embeds, and what the site reads beside them: {member}"
        );
    }

    // Reproducible means: owner 0, and the epoch as the time of every entry.
    let (code, listing, err) = run(
        &root,
        "tar",
        &["--numeric-owner", "-tvzf", bundle.to_str().expect("a path")],
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        listing
            .lines()
            .all(|line| line.contains(" 0/0 ") && line.contains(" 1970-01-01 ")),
        "every entry is owned by 0 and dated at the epoch: {listing}"
    );

    let extracted = scratch.path().join("extracted");
    std::fs::create_dir(&extracted).expect("the directory");
    let (code, _, err) = run(
        &root,
        "tar",
        &[
            "-xzf",
            bundle.to_str().expect("a path"),
            "-C",
            extracted.to_str().expect("a path"),
        ],
    );
    assert_eq!(code, 0, "{err}");

    let manifest =
        std::fs::read_to_string(extracted.join("docs/manifest.json")).expect("the manifest");
    let version = env!("CARGO_PKG_VERSION");
    assert!(
        manifest.contains(&format!("\"version\": \"{version}\"")),
        "the bundle's version is the workspace's: {manifest}"
    );

    let (code, _, err) = run(&extracted, "sha256sum", &["-c", "SHA256SUMS"]);
    assert_eq!(code, 0, "every file matches SHA256SUMS: {err}");

    let (code, report, err) = run(
        &root,
        "python3",
        &[
            "tools/docs/sync.py",
            "verify",
            extracted.to_str().expect("a path"),
        ],
    );
    assert_eq!(code, 0, "the reference sync verifies the bundle: {err}");
    assert!(report.starts_with("verified: version"), "{report}");
}

/// The bundle declares what the site reads (`engineering/docs-delivery.md`
/// §4): every member is named by the manifest as it is packed; the stage,
/// the repository and the day of the release stand in `docs-bundle.json`;
/// `llms.txt` leads by the addresses of its own channel alone; `llms-full.txt`
/// holds every page under its title; the files a page embeds travel, byte for
/// byte; and the keywords are the tool's own tables.
#[test]
fn the_bundle_declares_what_the_site_reads() {
    let root = repo_root();
    let scratch = icelatte_tests::scratch::Scratch::new("docs-bundle-declared");
    let build = |name: &str, more: &[&str]| -> (Vec<String>, PathBuf) {
        let bundle = scratch.path().join(name);
        let mut args = vec![
            "tools/docs/docs.py".to_string(),
            "bundle".to_string(),
            "--out".to_string(),
            bundle.display().to_string(),
            "--commit".to_string(),
            "c".repeat(40),
        ];
        args.extend(more.iter().map(|a| (*a).to_string()));
        let argv: Vec<&str> = args.iter().map(String::as_str).collect();
        let (code, _, err) = run(&root, "python3", &argv);
        assert_eq!(code, 0, "{err}");
        let (code, listing, err) = run(&root, "tar", &["-tzf", bundle.to_str().expect("a path")]);
        assert_eq!(code, 0, "{err}");
        let mut members: Vec<String> = listing.lines().map(str::to_string).collect();
        members.sort();
        let held = scratch.path().join(format!("{name}.held"));
        std::fs::create_dir(&held).expect("a directory");
        let (code, _, err) = run(
            &root,
            "tar",
            &[
                "-xzf",
                bundle.to_str().expect("a path"),
                "-C",
                held.to_str().expect("a path"),
            ],
        );
        assert_eq!(code, 0, "{err}");
        (members, held)
    };
    let read = |dir: &Path, name: &str| -> String {
        std::fs::read_to_string(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
    };
    let json = |text: &str| -> serde_json::Value {
        serde_json::from_str(text).unwrap_or_else(|e| panic!("JSON: {e}"))
    };

    let (members, held) = build(
        "release.tar.gz",
        &["--tag", "v0.1.0-alpha.2", "--date", "2026-12-20"],
    );
    let manifest = json(&read(&held, "docs/manifest.json"));
    let mut declared: Vec<String> = manifest["files"]
        .as_array()
        .expect("files")
        .iter()
        .map(|f| f.as_str().expect("a name").to_string())
        .collect();
    declared.sort();
    assert_eq!(
        declared, members,
        "every member is declared, and nothing else is"
    );
    assert_eq!(manifest["schema"], 1, "additive keys, the same schema");
    let info = json(&read(&held, "docs-bundle.json"));
    assert_eq!(info["stage"], "alpha");
    assert_eq!(info["released_at"], "2026-12-20");
    assert_eq!(
        info["repo_url"],
        "https://github.com/icelatte-io/icelatte"
    );
    let llms = read(&held, "llms.txt");
    assert!(
        llms.contains("(/docs/v0.1.0-alpha.2/getting-started/quickstart)")
            && llms.contains("(/docs/v0.1.0-alpha.2/CHANGELOG)")
            && !llms.contains("/docs/next/"),
        "a release's map leads by the addresses of its version: {llms}"
    );
    let whole = read(&held, "llms-full.txt");
    let index_page = read(
        &held,
        &format!(
            "docs/{}",
            manifest["index"].as_str().expect("an index page")
        ),
    );
    let index_title = index_page
        .lines()
        .find(|l| l.starts_with("title: "))
        .map(|l| l[7..].to_string())
        .expect("the index page's title");
    assert!(
        whole.contains(&format!("# {index_title}\n")),
        "`llms-full.txt` holds the index page under its title, first of all"
    );
    for section in manifest["sections"].as_array().expect("sections") {
        for slug in section["pages"].as_array().expect("pages") {
            let page = read(
                &held,
                &format!("docs/{}.md", slug.as_str().expect("a slug")),
            );
            let title = page
                .lines()
                .find(|l| l.starts_with("title: "))
                .map(|l| l[7..].to_string())
                .expect("a title");
            assert!(
                whole.contains(&format!("# {title}\n")),
                "`llms-full.txt` holds {slug} under its title"
            );
        }
    }
    let embedded = "examples/quickstart/schema.txt";
    assert!(
        members.iter().any(|m| m == embedded),
        "a file a page embeds travels: {members:?}"
    );
    assert_eq!(
        read(&held, embedded),
        std::fs::read_to_string(root.join(embedded)).expect("the file"),
        "byte for byte"
    );
    assert_eq!(manifest["grammar"], json(&read(&held, "docs/grammar.json")));
    assert_eq!(
        manifest["grammar"]["icelatte-script"]["txn"],
        serde_json::json!(["begin", "commit", "rollback"]),
        "the words the tool reads, and not a guess"
    );

    let (_, next) = build("next.tar.gz", &["--channel", "next"]);
    let llms = read(&next, "llms.txt");
    assert!(
        llms.contains("(/docs/next/getting-started/quickstart)") && !llms.contains("/docs/v"),
        "the map of `next` leads by its own word: {llms}"
    );
    assert_eq!(
        json(&read(&next, "docs-bundle.json"))["released_at"],
        serde_json::Value::Null,
        "a branch build has no day of release"
    );

    // The day is an input of a known form, never a guess.
    let dated = scratch.path().join("dated.tar.gz");
    let argv = [
        "tools/docs/docs.py",
        "bundle",
        "--out",
        dated.to_str().expect("a path"),
        "--date",
        "16 December",
    ];
    let (code, _, err) = run(&root, "python3", &argv);
    assert_ne!(code, 0, "a day in another form is refused");
    assert!(err.contains("--date"), "{err}");
}
