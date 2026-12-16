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

/// A `v…` tag carries its documentation to the documentation site: the tag's
/// gate passes, the bundle is built from exactly this commit and attached to
/// the tag's release (T-420; DEC-64; `engineering/docs-delivery.md`): the
/// documentation bundle with its digest, the static binaries for Linux x86-64
/// with theirs, and the bootstrap — built by one script, which a rehearsal
/// runs too without touching a release.
#[test]
fn the_tag_job_builds_the_release_s_assets_and_attaches_them() {
    let workflow = workflow();
    let job = &workflow["jobs"]["release-tag"];
    assert_eq!(
        job["permissions"]["contents"].as_str(),
        Some("write"),
        "the job attaches assets to the release"
    );
    let script = steps(job)
        .iter()
        .filter_map(|s| s["run"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for wanted in [
        "tools/release/assets.sh dist \"${GITHUB_REF_NAME}\" \"${GITHUB_SHA}\"",
        "gh release upload \"${GITHUB_REF_NAME}\" dist/* --clobber",
        "gh release create \"${GITHUB_REF_NAME}\" dist/* --draft --verify-tag",
    ] {
        assert!(
            script.contains(wanted),
            "the tag job runs `{wanted}`: {script}"
        );
    }

    // The rehearsal: the same script, on the tag that is named; the assets
    // are kept as artifacts of the run, and no release is touched.
    let rehearsal = &workflow["jobs"]["release-rehearsal"];
    assert_eq!(
        rehearsal["if"].as_str(),
        Some("github.event_name == 'workflow_dispatch'")
    );
    let script = steps(rehearsal)
        .iter()
        .filter_map(|s| s["run"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        script.contains("tools/release/assets.sh dist \"${{ inputs.tag }}\""),
        "{script}"
    );
    assert!(
        !script.contains("gh release"),
        "a rehearsal touches no release: {script}"
    );
    assert_eq!(
        workflow["on"]["workflow_dispatch"]["inputs"]["tag"]["required"].as_bool(),
        Some(true),
        "a workflow dispatch takes the tag to rehearse"
    );
    // The script itself: shell the shell accepts, and what it builds.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("tools/release/assets.sh");
    let text = std::fs::read_to_string(&path).expect("tools/release/assets.sh");
    let out = Command::new("sh")
        .arg("-n")
        .arg(&path)
        .output()
        .expect("sh -n");
    assert!(
        out.status.success(),
        "sh -n {}: {}",
        path.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    for wanted in [
        "python3 tools/docs/docs.py check",
        "--tag \"$TAG\" --commit \"$COMMIT\" --date \"$DATE\"",
        "sha256sum -c --quiet ./*.sha256",
        "(cd \"$DIST\" && sha256sum \"$NAME.tar.gz\" > \"$NAME.tar.gz.sha256\")",
        "TARGET=x86_64-unknown-linux-musl",
        "cargo build --release --target \"$TARGET\" -p icelatte -p icelatte-cli -p icelatte-pooler",
        "for binary in icelatte icelatte-cli icelatte-pooler",
        "NAME=\"icelatte-$TAG-$TARGET\"",
        "install.sh",
        "--sort=name --owner=0 --group=0 --numeric-owner",
    ] {
        assert!(text.contains(wanted), "the script holds `{wanted}`");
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
