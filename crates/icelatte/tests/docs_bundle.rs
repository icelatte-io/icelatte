//! The documentation bundle is what a release hands to the documentation
//! site (`engineering/docs-delivery.md`): `docs/` and the files its manifest
//! includes, reproducibly, with a checksum list. The bundle is built by the
//! same script in CI; this test runs that script and holds it to the
//! contract.

use std::path::Path;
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
                || ["CHANGELOG.md", "docs-bundle.json", "SHA256SUMS"].contains(member),
            "the bundle holds nothing but the documentation and its manifest's files: {member}"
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
