//! The CI workflow is code (`.github/workflows/ci.yml`): it is parsed here,
//! and every `run` step is checked by `sh -n`, so a quoting error fails
//! `cargo test` — instead of a red badge nobody sees for two days
//! (2026-12-01: the `release-tag` job's command was never parsed by anything
//! local; its single-quoted YAML scalar held single quotes of its own).

use std::io::Write;
use std::path::{Path, PathBuf};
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

/// The bundle of `main` is kept where a site takes `next` from — the orphan
/// branch `docs-next`, with its checksum beside it (T-430.12.1;
/// `engineering/docs-delivery.md` §6.3). The documentation job writes it on a
/// push to `main` and on nothing else; it is, with the tag's job, the only job
/// that writes the repository's contents.
#[test]
fn the_docs_job_keeps_the_bundle_of_main_on_its_branch() {
    let workflow = workflow();
    let docs = &workflow["jobs"]["docs"];
    assert_eq!(
        docs["permissions"]["contents"].as_str(),
        Some("write"),
        "the documentation job pushes the branch `docs-next`"
    );
    let step = steps(docs)
        .iter()
        .find(|s| {
            s["if"].as_str()
                == Some("github.event_name == 'push' && github.ref == 'refs/heads/main'")
        })
        .expect("the step that keeps the bundle runs on a push to main alone");
    assert_eq!(
        step["env"]["GITHUB_TOKEN"].as_str(),
        Some("${{ secrets.GITHUB_TOKEN }}"),
        "the token reaches the step's environment — a push without it is refused as an \
         invalid username (the first run of the branch, 2026-12-21)"
    );
    let script = step["run"].as_str().expect("a shell step");
    for wanted in [
        "bundle --out icelatte-docs-next.tar.gz --channel next --commit",
        "sha256sum icelatte-docs-next.tar.gz > icelatte-docs-next.tar.gz.sha256",
        "git init -b docs-next",
        "git push --force",
        "docs-next",
    ] {
        assert!(
            script.contains(wanted),
            "the step runs `{wanted}`: {script}"
        );
    }
    for (name, job) in workflow["jobs"].as_hash().expect("jobs:") {
        let name = name.as_str().expect("a job name");
        let contents = job["permissions"]["contents"].as_str();
        let allowed = matches!(name, "docs" | "release-tag");
        assert!(
            if allowed {
                contents == Some("write")
            } else {
                matches!(contents, None | Some("read"))
            },
            "{name}: only the documentation job and the tag's job write the contents ({contents:?})"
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
        Some(
            "startsWith(github.ref, 'refs/tags/v') || github.event_name == 'workflow_dispatch' || github.ref == 'refs/heads/main'"
        ),
        "the legs run for a tag, for a rehearsal and for every push to main"
    );
    assert_eq!(
        legs["strategy"]["fail-fast"].as_bool(),
        Some(false),
        "one leg's failure is no reason to leave another unchecked"
    );
    assert_eq!(legs["runs-on"].as_str(), Some("${{ matrix.runner }}"));
    assert_eq!(
        legs["permissions"]["packages"].as_str(),
        Some("write"),
        "a leg pushes its image by digest"
    );
    let legs_list = legs["strategy"]["matrix"]["include"]
        .as_vec()
        .expect("the legs of the matrix:");
    let legs_list: Vec<(String, String, String)> = legs_list
        .iter()
        .map(|leg| {
            (
                leg["target"].as_str().expect("a target").to_string(),
                leg["runner"].as_str().expect("a runner").to_string(),
                leg["platform"]
                    .as_str()
                    .expect("an image platform")
                    .to_string(),
            )
        })
        .collect();
    assert_eq!(
        legs_list,
        [
            (
                "x86_64-unknown-linux-musl".to_string(),
                "ubuntu-24.04".to_string(),
                "amd64".to_string()
            ),
            (
                "aarch64-unknown-linux-musl".to_string(),
                "ubuntu-24.04-arm".to_string(),
                "arm64".to_string()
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
        // The image of the platform: the archive's binaries, checked by
        // running it, pushed by a digest — never in a rehearsal.
        "tools/release/check-image.sh icelatte:check dist/icelatte-*.tar.gz",
    ] {
        assert!(script.contains(wanted), "a leg runs `{wanted}`: {script}");
    }
    // The two images — the release's and its dev variant — travel by digest,
    // and never in a rehearsal; their digests travel under the platform's name.
    let pushed: Vec<&yaml_rust2::Yaml> = steps(legs)
        .iter()
        .filter(|s| {
            s["with"]["outputs"].as_str()
                == Some(
                    "type=image,name=ghcr.io/icelatte-io/icelatte,push-by-digest=true,name-canonical=true,push=true",
                )
        })
        .collect();
    assert_eq!(pushed.len(), 2, "the image and its dev variant");
    for step in &pushed {
        assert_eq!(
            step["if"].as_str(),
            Some("github.event_name != 'workflow_dispatch'"),
            "a rehearsal pushes nothing"
        );
    }
    assert_eq!(pushed[1]["with"]["target"].as_str(), Some("dev"));
    let last = legs["steps"].as_vec().expect("steps:").len() - 1;
    assert_eq!(
        legs["steps"][last]["with"]["name"].as_str(),
        Some("release-image-${{ matrix.platform }}"),
        "the digests of a leg travel under its platform's name"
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

    // The joining job: one image of every platform on both registries, then
    // the published name held to what a user is shown.
    let image = &workflow["jobs"]["release-image"];
    assert_eq!(image["if"].as_str(), Some("github.event_name == 'push'"));
    assert_eq!(image["needs"].as_str(), Some("release-binaries"));
    assert_eq!(image["permissions"]["packages"].as_str(), Some("write"));
    assert_eq!(
        image["concurrency"]["group"].as_str(),
        Some("release-image"),
        "one publisher at a time"
    );
    assert_eq!(
        image["concurrency"]["cancel-in-progress"].as_bool(),
        Some(false),
        "a publication in flight is never cancelled"
    );
    let script = steps(image)
        .iter()
        .filter_map(|s| s["run"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for wanted in [
        "tools/release/push-image.sh digests",
        "tools/release/check-image.sh \"icelattedb/icelatte:$tag\"",
        "tools/release/check-compose.sh \"icelattedb/icelatte:$tag\"",
    ] {
        assert!(
            script.contains(wanted),
            "the image job runs `{wanted}`: {script}"
        );
    }
    // Every action of Docker is pinned to a full-length commit SHA, in every job.
    let mut pinned = 0;
    for job in workflow["jobs"].as_hash().expect("jobs:").values() {
        for step in steps(job) {
            if let Some(uses) = step["uses"].as_str()
                && uses.starts_with("docker/")
            {
                let reference = uses.rsplit('@').next().expect("a reference");
                assert!(
                    reference.len() == 40 && reference.chars().all(|c| c.is_ascii_hexdigit()),
                    "`{uses}` is pinned to a full-length commit SHA"
                );
                pinned += 1;
            }
        }
    }
    assert!(pinned >= 8, "the Docker actions of the workflow: {pinned}");

    // The scripts themselves: shell the shell accepts, and what they build.
    for rel in [
        "tools/release/assets.sh",
        "tools/release/check-archive.sh",
        "tools/release/check-image.sh",
        "tools/release/check-compose.sh",
        "tools/release/push-image.sh",
    ] {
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
    for (script, wanted) in [
        (
            "tools/release/check-archive.sh",
            "readelf -d \"$BIN/$binary\" | grep -q NEEDED",
        ),
        (
            "tools/release/check-archive.sh",
            "\"$ROOT/examples/run.sh\"",
        ),
        (
            "tools/release/check-image.sh",
            "docker run -d --name \"$NAME\"",
        ),
        ("tools/release/check-image.sh", "docker stop \"$NAME\""),
        (
            "tools/release/check-image.sh",
            "cmp --silent \"$WORK/$binary\"",
        ),
        (
            "tools/release/check-compose.sh",
            "compose down >/dev/null\ncompose up -d --wait >/dev/null",
        ),
        (
            "tools/release/push-image.sh",
            "\"$crane\" copy \"$GHCR:$tag$suffix\" \"$HUB:$tag$suffix\"",
        ),
        (
            "tools/release/push-image.sh",
            "\"$crane\" digest \"$HUB:$tag$suffix\"",
        ),
        ("tools/release/push-image.sh", "sha256sum -c --quiet"),
    ] {
        let text =
            std::fs::read_to_string(root.join(script)).unwrap_or_else(|e| panic!("{script}: {e}"));
        assert!(text.contains(wanted), "{script} holds `{wanted}`");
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
        // The published image: Alpine, pinned; the service user of its own group;
        // the debugging variant; the release's stage last, so it is the default.
        "ARG ALPINE=3.25",
        "FROM alpine:${ALPINE} AS runtime",
        "addgroup -S icelatte",
        "FROM runtime AS dev",
        "FROM runtime\n",
    ] {
        assert!(
            dockerfile.contains(required),
            "Dockerfile missing `{required}`"
        );
    }
    assert!(
        dockerfile.trim_end().ends_with("FROM runtime"),
        "the default stage is the release's image"
    );

    // The Compose file a user is given pulls an image and builds nothing.
    let pulling =
        std::fs::read_to_string(docker.join("compose.yaml")).expect("docker/compose.yaml");
    let docs = yaml_rust2::YamlLoader::load_from_str(&pulling)
        .unwrap_or_else(|e| panic!("docker/compose.yaml is not valid YAML: {e}"));
    assert_eq!(docs.len(), 1);
    let compose = &docs[0];
    let image = compose["services"]["icelatte"]["image"]
        .as_str()
        .expect("the server service names its image");
    assert!(
        image.starts_with("${ICELATTE_IMAGE:-icelattedb/icelatte}:"),
        "{image}"
    );
    for service in ["icelatte", "client"] {
        assert!(
            compose["services"][service]["build"].is_badvalue(),
            "{service} builds nothing: the image is pulled"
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

    // The image is Alpine: a binary that needs the libraries of a glibc system
    // is refused with the way out, before Docker says less — told by the
    // binaries the test names, which are dynamic everywhere (`/bin/sh`).
    let refuse = root.join("docker/static-or-refuse.sh");
    let out = Command::new("bash")
        .arg(&refuse)
        .arg("/bin/sh")
        .output()
        .unwrap_or_else(|e| panic!("spawn {}: {e}", refuse.display()));
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if which_readelf() {
        assert_eq!(out.status.code(), Some(2), "{said}");
        assert!(
            said.contains("/bin/sh needs the libraries of this system, and the image is Alpine")
                && said.contains("cargo build --release --target x86_64-unknown-linux-musl")
                && said.contains("docker compose -f docker/compose.yaml up -d --wait"),
            "{said}"
        );
    }

    // Every shipped container/verification script parses cleanly under its shell.
    for (shell, rel) in [
        ("sh", "docker/entrypoint.sh"),
        ("bash", "tools/release/check-image.sh"),
        ("bash", "tools/release/check-compose.sh"),
        ("bash", "tools/release/push-image.sh"),
        ("bash", "docker/up.sh"),
        ("bash", "docker/static-or-refuse.sh"),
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

/// `readelf` here, or not: without it the check of a binary's needs says
/// nothing, and the refusal is not this run's to see.
fn which_readelf() -> bool {
    Command::new("sh")
        .args(["-c", "command -v readelf"])
        .env_clear()
        .env(
            "PATH",
            "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
        )
        .output()
        .map(|found| found.status.success())
        .unwrap_or(false)
}

/// Before the first stable release every command names the version and
/// nothing moves under `latest` (DEC-66): the README and the Installation
/// page name one version, the same in both; the Compose file a user is
/// given requires it; an image carries `latest` only for a version without
/// a pre-release label.
#[test]
fn before_the_first_stable_release_every_command_names_the_version() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let named = |rel: &str| -> String {
        let text = std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
        assert!(
            !text.contains("releases/latest/download"),
            "{rel} publishes under `latest`"
        );
        let start = text
            .find("releases/download/v")
            .unwrap_or_else(|| panic!("{rel} names no version"));
        let rest = &text[start + "releases/download/v".len()..];
        rest[..rest.find('/').expect("a version ends")].to_string()
    };
    let readme = named("README.md");
    let installation = named("docs/getting-started/installation.md");
    let overview = std::fs::read_to_string(root.join("docker/hub-overview.md"))
        .expect("docker/hub-overview.md: the Docker Hub overview");
    assert!(
        overview.contains(&format!("icelattedb/icelatte:{readme}")),
        "the Docker Hub overview names `{readme}`, as the README does"
    );
    assert!(
        !readme.is_empty() && readme == installation,
        "README names `{readme}`, the Installation page `{installation}`"
    );
    let compose =
        std::fs::read_to_string(root.join("docker/compose.yaml")).expect("docker/compose.yaml");
    assert!(
        compose.contains("${ICELATTE_VERSION:?"),
        "the Compose file a user is given requires the version"
    );
    let push = std::fs::read_to_string(root.join("tools/release/push-image.sh"))
        .expect("tools/release/push-image.sh");
    assert!(
        push.contains("*-*) ;;\n            *) tags+=(latest) ;;"),
        "`latest` only for a version without a pre-release label"
    );
    // T-430.19 (the third audit's F4): the page names every kind of tag the
    // script pushes — the version and the tag's own name on a release, and the
    // two unreleased tags of a push to `main` — and says they are unreleased.
    assert!(
        push.contains("tags=(\"$version\" \"v$version\")")
            && push.contains("(edge \"sha-${GITHUB_SHA:0:7}\")"),
        "the tags the script pushes are these"
    );
    let page = std::fs::read_to_string(root.join("docs/getting-started/installation.md"))
        .expect("the Installation page");
    for named in [
        "`v0.1.0-alpha.2`",
        "`edge`",
        "`sha-<commit>`",
        "unreleased tags",
        "the suffix `-dev`",
    ] {
        assert!(page.contains(named), "the page names {named}");
    }
}

/// The former name is in no tracked file (DEC-67): not a link, an image, a
/// path, a comment — in no case. The needle is put together at run time, so
/// that this file is itself clean. The list of the files is `git`'s; where
/// there is no `git` — a copy of the tree — every file is read but what is
/// never tracked.
#[test]
fn the_former_name_is_in_no_tracked_file() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // The literal is not written, so the file is clean; hence the allow.
    #[allow(clippy::byte_char_slices)]
    let needle: [u8; 7] = [b'l', b'a', b't', b't', b'i', b'c', b'e'];
    let mut files: Vec<PathBuf> = Vec::new();
    let listed = Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(&root)
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| out.stdout)
        .unwrap_or_default();
    if listed.is_empty() {
        walk(&root, "", &mut files);
    } else {
        files.extend(
            listed
                .split(|b| *b == 0)
                .filter(|p| !p.is_empty())
                .map(|p| PathBuf::from(String::from_utf8_lossy(p).into_owned())),
        );
    }
    assert!(
        !files.is_empty(),
        "no file to read under {}",
        root.display()
    );
    let carries = |bytes: &[u8]| {
        let lower: Vec<u8> = bytes.iter().map(|b| b.to_ascii_lowercase()).collect();
        lower.windows(needle.len()).any(|w| w == needle)
    };
    let mut offenders = Vec::new();
    for rel in files {
        let named_in_path = carries(rel.to_string_lossy().as_bytes());
        let named_in_text = std::fs::read(root.join(&rel))
            .ok()
            .is_some_and(|data| carries(&data));
        if named_in_path || named_in_text {
            offenders.push(rel.display().to_string());
        }
    }
    assert!(
        offenders.is_empty(),
        "{} file(s) carry the former name: {}",
        offenders.len(),
        offenders
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    );
}

/// Every file under `root`, but what is never tracked: the repository's own
/// directory, the build's, and the directories a developer keeps beside them.
fn walk(root: &Path, rel: &str, out: &mut Vec<PathBuf>) {
    let here = if rel.is_empty() {
        root.to_path_buf()
    } else {
        root.join(rel)
    };
    let Ok(entries) = std::fs::read_dir(&here) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let child = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
        match (is_dir, name.as_str()) {
            (true, ".git" | "target" | ".local-research" | ".reports" | "node_modules") => {}
            (true, _) => walk(root, &child, out),
            (false, _) => out.push(PathBuf::from(child)),
        }
    }
}
