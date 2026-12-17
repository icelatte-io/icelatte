//! The CI workflow is code (`.github/workflows/ci.yml`): it is parsed here,
//! and every `run` step is checked by `sh -n`, so a quoting error fails
//! `cargo test` — instead of a red badge nobody sees for two days
//! (2026-12-01: the `release-tag` job's command was never parsed by anything
//! local; its single-quoted YAML scalar held single quotes of its own).

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn workflow() -> yaml_rust2::Yaml {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/ci.yml");
    let text = std::fs::read_to_string(&path).expect("the workflow file");
    let mut docs = yaml_rust2::YamlLoader::load_from_str(&text)
        .unwrap_or_else(|e| panic!("ci.yml is not YAML: {e}"));
    assert_eq!(docs.len(), 1, "one document");
    docs.pop().expect("the document")
}

fn steps(job: &yaml_rust2::Yaml) -> &Vec<yaml_rust2::Yaml> {
    job["steps"].as_vec().expect("steps:")
}

/// The file parses; every job runs somewhere and every step acts.
#[test]
fn the_ci_workflow_parses_and_every_job_is_well_formed() {
    let workflow = workflow();
    let jobs = workflow["jobs"].as_hash().expect("jobs:");
    assert!(
        jobs.len() >= 4,
        "fmt, clippy-test, docs, release-tag: {}",
        jobs.len()
    );
    for (name, job) in jobs {
        let name = name.as_str().expect("a job name");
        assert!(
            job["runs-on"].as_str().is_some_and(|s| !s.is_empty()),
            "{name}: runs-on"
        );
        let steps = steps(job);
        assert!(!steps.is_empty(), "{name}: steps");
        for step in steps {
            assert!(
                step["uses"].as_str().is_some() || step["run"].as_str().is_some(),
                "{name}: every step uses an action or runs a command"
            );
        }
    }
    // The tag job runs on `v…` tags only.
    assert_eq!(
        workflow["jobs"]["release-tag"]["if"].as_str(),
        Some("startsWith(github.ref, 'refs/tags/v')")
    );
}

/// Every command a job runs is shell the shell accepts — checked by the
/// shell itself.
#[test]
fn every_run_step_is_shell_the_shell_accepts() {
    let workflow = workflow();
    let mut checked = 0;
    for (name, job) in workflow["jobs"].as_hash().expect("jobs:") {
        for step in steps(job) {
            let Some(script) = step["run"].as_str() else {
                continue;
            };
            let mut sh = Command::new("sh")
                .arg("-n")
                .stdin(Stdio::piped())
                .spawn()
                .expect("sh");
            sh.stdin
                .take()
                .expect("the shell's stdin")
                .write_all(script.as_bytes())
                .expect("the script");
            let out = sh.wait_with_output().expect("sh -n");
            assert!(
                out.status.success(),
                "{}: `sh -n` refuses `{script}`: {}",
                name.as_str().expect("a job name"),
                String::from_utf8_lossy(&out.stderr)
            );
            checked += 1;
        }
    }
    assert!(checked >= 3, "the commands were checked: {checked}");
}

/// engineering/VERSIONING.md §9 step 4: the tag job verifies the tag with the
/// release check, built from this commit.
#[test]
fn the_tag_job_runs_the_release_check_with_the_tag_name() {
    let workflow = workflow();
    let script = steps(&workflow["jobs"]["release-tag"])
        .iter()
        .filter_map(|s| s["run"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        script.contains("cargo run --release -p icelatte -- release --verify-tag"),
        "the release check of this commit: {script}"
    );
    assert!(
        script.contains("\"${GITHUB_REF_NAME}\""),
        "the tag's name: {script}"
    );
}

/// The public documentation is gated on every push, and the quickstart and
/// the tutorials run against the release binaries (T-420;
/// `engineering/docs-delivery.md`).
#[test]
fn the_docs_job_gates_the_documentation_and_runs_the_examples() {
    let workflow = workflow();
    let script = steps(&workflow["jobs"]["docs"])
        .iter()
        .filter_map(|s| s["run"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for wanted in [
        "python3 tools/docs/docs.py check",
        "python3 tools/docs/docs.py selftest",
        "python3 tools/docs/sync.py --selftest",
        "python3 tools/docs/docs.py bundle",
        "cargo build --release -p icelatte -p icelatte-cli",
        "examples/run.sh",
    ] {
        assert!(
            script.contains(wanted),
            "the docs job runs `{wanted}`: {script}"
        );
    }
}

/// A `v…` tag carries its documentation and its binaries to its release: the
/// tag's gate passes, the bundle is built from exactly this commit, and the
/// binaries — one archive per platform — are built and checked where each
/// platform runs before anything is attached (T-420, T-430.4, T-430.5; DEC-64,
/// DEC-65; `engineering/docs-delivery.md`). One script builds them in three
/// commands, and a rehearsal runs the same three without touching a release.
#[test]
fn the_tag_job_builds_the_release_s_assets_and_attaches_them() {
    let workflow = workflow();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");

    // One leg per platform, on a runner of that platform; the archive is
    // checked there, before it travels.
    let legs = &workflow["jobs"]["release-binaries"];
    assert_eq!(
        legs["if"].as_str(),
        Some("startsWith(github.ref, 'refs/tags/v') || github.event_name == 'workflow_dispatch'"),
        "the legs run for a tag and for a rehearsal"
    );
    assert_eq!(
        legs["strategy"]["fail-fast"].as_bool(),
        Some(false),
        "one leg's failure is no reason to leave another unchecked"
    );
    assert_eq!(legs["runs-on"].as_str(), Some("${{ matrix.runner }}"));
    let legs_list = legs["strategy"]["matrix"]["include"]
        .as_vec()
        .expect("the legs of the matrix:");
    let legs_list: Vec<(String, String)> = legs_list
        .iter()
        .map(|leg| {
            (
                leg["target"].as_str().expect("a target").to_string(),
                leg["runner"].as_str().expect("a runner").to_string(),
            )
        })
        .collect();
    assert_eq!(
        legs_list,
        [
            (
                "x86_64-unknown-linux-musl".to_string(),
                "ubuntu-24.04".to_string()
            ),
            (
                "aarch64-unknown-linux-musl".to_string(),
                "ubuntu-24.04-arm".to_string()
            ),
        ],
        "AMD64 Linux, then ARM64 Linux"
    );
    assert_eq!(
        legs["steps"][0]["with"]["ref"].as_str(),
        Some("${{ inputs.tag || github.ref }}"),
        "the tag that is named when one is, else the ref of the run"
    );
    let script = steps(legs)
        .iter()
        .filter_map(|s| s["run"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for wanted in [
        "tools/release/assets.sh binaries dist \"${{ inputs.tag || github.ref_name }}\" \"${GITHUB_SHA}\" \"${{ matrix.target }}\"",
        "tools/release/check-archive.sh",
    ] {
        assert!(script.contains(wanted), "a leg runs `{wanted}`: {script}");
    }
    let last = legs["steps"].as_vec().expect("steps:").len() - 1;
    assert_eq!(
        legs["steps"][last]["with"]["name"].as_str(),
        Some("release-binaries-${{ matrix.target }}"),
        "what a leg built travels under its platform's name"
    );

    let job = &workflow["jobs"]["release-tag"];
    assert_eq!(
        job["permissions"]["contents"].as_str(),
        Some("write"),
        "the job attaches assets to the release"
    );
    assert_eq!(
        job["needs"].as_str(),
        Some("release-binaries"),
        "nothing is attached before every leg checked its archive"
    );
    let script = steps(job)
        .iter()
        .filter_map(|s| s["run"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for wanted in [
        "tools/release/assets.sh docs dist \"${GITHUB_REF_NAME}\" \"${GITHUB_SHA}\"",
        "tools/release/assets.sh finish dist \"${GITHUB_REF_NAME}\"",
        "gh release upload \"${GITHUB_REF_NAME}\" dist/* --clobber",
        "gh release create \"${GITHUB_REF_NAME}\" dist/* --draft --verify-tag",
    ] {
        assert!(
            script.contains(wanted),
            "the tag job runs `{wanted}`: {script}"
        );
    }
    let download = steps(job)
        .iter()
        .find(|s| s["uses"].as_str() == Some("actions/download-artifact@v4"))
        .expect("the job takes what the legs built");
    assert!(
        download["with"]["pattern"].as_str() == Some("release-binaries-*")
            && download["with"]["merge-multiple"].as_bool() == Some(true),
        "every leg's files, in one directory"
    );

    // The rehearsal: the same legs and the same joining, on the ref that is
    // named; the result is kept as artifacts of the run, and no release is
    // touched.
    let rehearsal = &workflow["jobs"]["release-rehearsal"];
    assert_eq!(
        rehearsal["if"].as_str(),
        Some("github.event_name == 'workflow_dispatch'")
    );
    assert_eq!(
        rehearsal["needs"].as_str(),
        Some("release-binaries"),
        "a rehearsal joins what its legs built"
    );
    assert_eq!(
        rehearsal["steps"][0]["with"]["ref"].as_str(),
        Some("${{ inputs.tag }}"),
        "the ref that is named"
    );
    let script = steps(rehearsal)
        .iter()
        .filter_map(|s| s["run"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for wanted in [
        "tools/release/assets.sh docs dist \"${{ inputs.tag }}\"",
        "tools/release/assets.sh finish dist \"${{ inputs.tag }}\"",
    ] {
        assert!(
            script.contains(wanted),
            "the rehearsal runs `{wanted}`: {script}"
        );
    }
    assert!(
        !script.contains("gh release"),
        "a rehearsal touches no release: {script}"
    );
    assert_eq!(
        workflow["on"]["workflow_dispatch"]["inputs"]["tag"]["required"].as_bool(),
        Some(true),
        "a workflow dispatch takes the tag to rehearse"
    );

    // The scripts themselves: shell the shell accepts, and what they build.
    for rel in ["tools/release/assets.sh", "tools/release/check-archive.sh"] {
        let path = root.join(rel);
        let out = Command::new("bash")
            .arg("-n")
            .arg(&path)
            .output()
            .unwrap_or_else(|e| panic!("bash -n {}: {e}", path.display()));
        assert!(
            out.status.success(),
            "bash -n {}: {}",
            path.display(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let text = std::fs::read_to_string(root.join("tools/release/assets.sh"))
        .expect("tools/release/assets.sh");
    for wanted in [
        "python3 tools/docs/docs.py check",
        "--tag \"$TAG\" --commit \"$COMMIT\" --date \"$DATE\"",
        "sha256sum -c --quiet ./*.sha256",
        "(cd \"$DIST\" && sha256sum \"$NAME.tar.gz\" > \"$NAME.tar.gz.sha256\")",
        "TARGET=\"${4:?a target triple}\"",
        "cargo build --release --target \"$TARGET\" -p icelatte -p icelatte-cli -p icelatte-pooler",
        "for binary in icelatte icelatte-cli icelatte-pooler",
        "NAME=\"icelatte-$TAG-$TARGET\"",
        "install.sh",
        "--sort=name --owner=0 --group=0 --numeric-owner",
        // The bootstrap a release carries names its release (DEC-65).
        "VERSION=\\\"\\${ICELATTE_VERSION:-$version}\\\"",
        "PLATFORMS=\\\"$platforms\\\"",
        "no longer carries the line a release's version is written into",
        "no longer carries the line a release's platforms are written into",
        // One list of every file, checked as a downloader does.
        "sha256sum -c --quiet SHA256SUMS",
        "grep -v '^SHA256SUMS$'",
    ] {
        assert!(text.contains(wanted), "assets.sh holds `{wanted}`");
    }
    let text = std::fs::read_to_string(root.join("tools/release/check-archive.sh"))
        .expect("tools/release/check-archive.sh");
    for wanted in [
        "readelf -d \"$BIN/$binary\" | grep -q NEEDED",
        "\"$BIN/$binary\" --version",
        "\"$ROOT/examples/run.sh\"",
    ] {
        assert!(text.contains(wanted), "check-archive.sh holds `{wanted}`");
    }
}

/// T-518: the shipped Docker image and compose stack follow DEC-49 /
/// engineering/INSTALLATION.md §5.5 (FHS layout, non-root `icelatte`, both binaries,
/// healthcheck, valid YAML, valid shell scripts).
#[test]
fn the_docker_kit_files_are_valid_and_follow_fhs_layout() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let docker = root.join("docker");

    let dockerfile = std::fs::read_to_string(docker.join("Dockerfile")).expect("kit Dockerfile");
    for required in [
        "COPY icelatte /usr/bin/icelatte",
        "COPY icelatte-cli /usr/bin/icelatte-cli",
        "USER icelatte",
        "/etc/icelatte",
        "/var/lib/icelatte",
        "/run/icelatte",
        "HEALTHCHECK",
        "ENTRYPOINT",
    ] {
        assert!(
            dockerfile.contains(required),
            "Dockerfile missing `{required}`"
        );
    }

    let compose_text = std::fs::read_to_string(docker.join("docker-compose.yml"))
        .expect("kit docker-compose.yml")
        .replace("{{VERSION}}", "0.1.0-alpha.2");
    let docs = yaml_rust2::YamlLoader::load_from_str(&compose_text)
        .unwrap_or_else(|e| panic!("docker-compose.yml is not valid YAML: {e}"));
    assert_eq!(docs.len(), 1);
    let compose = &docs[0];
    assert!(
        !compose["services"]["icelatte"].is_badvalue(),
        "compose defines icelatte server service"
    );
    assert!(
        !compose["services"]["client"].is_badvalue(),
        "compose defines separate client service"
    );
    assert!(
        !compose["volumes"]["icelatte-data"].is_badvalue(),
        "compose declares persistent data volume"
    );

    // Every shipped container/verification script parses cleanly under its shell.
    for (shell, rel) in [
        ("sh", "docker/entrypoint.sh"),
        ("bash", "docker/up.sh"),
        ("bash", "examples/quickstart/quickstart.sh"),
        ("bash", "examples/run.sh"),
        ("bash", "tools/test-evidence/verify-docker.sh"),
    ] {
        let path = root.join(rel);
        let out = Command::new(shell)
            .arg("-n")
            .arg(&path)
            .output()
            .unwrap_or_else(|e| panic!("spawn {shell} -n {rel}: {e}"));
        assert!(
            out.status.success(),
            "`{shell} -n {rel}` failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
