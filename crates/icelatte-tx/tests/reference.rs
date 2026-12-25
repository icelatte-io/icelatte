//! T-430.26.1 — the reference of a node (SPEC-01 §19 DEC-70 (1), DEC-77;
//! SPEC-03 §9.17). A node is identified by a 128-bit reference the kernel
//! draws once, at the node's creation, from a source of its own: the
//! operating system's, or a seeded one through an option, as the clock is an
//! option. No surface takes a reference for a new node; it is read from the
//! journal ever after. The files of a database made before the reference are
//! refused by name, with the way out.

mod common;

use common::{key, options, subject};
use icelatte_core::ids::{NodeId, NodeRef};
use icelatte_tx::state::{ReferenceSource, os_reference_source, seeded_reference_source};
use icelatte_tx::{Command, Kernel, KernelError, KernelOptions, Reply};
use std::path::Path;
use std::sync::{Arc, Mutex};

fn reference(bits: u128) -> NodeRef {
    NodeRef::from_random_bits(bits)
}

/// The fixture catalog: the `pm` graph and its node types.
fn install_fixture(kernel: &mut Kernel) {
    let reply = kernel
        .execute_slots(
            0,
            &subject(),
            &Command::SchemaTxn {
                ops: common::schema_ops(),
            },
        )
        .expect("install fixture schema");
    assert_eq!(reply, Reply::Schema { epoch: 1 });
}

fn creation(title: &str) -> Command<NodeId> {
    Command::CreateNode {
        name: None,
        graph: key("pm"),
        node_type: key("project"),
        parent: None,
        attrs: vec![(
            key("title"),
            icelatte_core::value::Value::str(title).expect("a title"),
        )],
    }
}

fn create(kernel: &mut Kernel, title: &str) -> Result<NodeRef, KernelError> {
    match kernel.execute_slots(0, &subject(), &creation(title)) {
        Ok(Reply::Created(node)) => Ok(kernel.reference_of(node).expect("a reference")),
        Ok(other) => panic!("a creation answers Created, got {other:?}"),
        Err(e) => Err(e),
    }
}

fn nodes(kernel: &Kernel) -> Vec<NodeRef> {
    (0..kernel.state().arrays().len() as u32)
        .map(|slot| kernel.reference_of(NodeId(slot)).expect("a reference"))
        .collect()
}

fn with_source(mut options: KernelOptions, seed: u64) -> KernelOptions {
    options.reference_source = seeded_reference_source(seed);
    options
}

/// A source that answers what the script lists, in order, and `then` ever
/// after.
fn scripted(answers: Vec<Result<NodeRef, String>>, then: NodeRef) -> ReferenceSource {
    let answers = Arc::new(Mutex::new(answers));
    Arc::new(move |_floor| {
        let mut answers = answers
            .lock()
            .map_err(|_| "the script's answers are poisoned".to_string())?;
        if answers.is_empty() {
            Ok(then)
        } else {
            answers.remove(0)
        }
    })
}

/// A database under the source `source`, its fixture installed; answers the
/// LSN the fixture left and the database. The caller keeps `dir` alive for
/// as long as the database.
fn database(dir: &Path, source: ReferenceSource) -> (Kernel, u64) {
    let mut options = options();
    options.reference_source = source;
    let mut kernel = Kernel::create(dir, 1, options).expect("create database");
    install_fixture(&mut kernel);
    let lsn = kernel.last_lsn();
    (kernel, lsn)
}

/// SFT-1.4: a reference is a journaled fact. The source that drew it is an
/// option, as the clock is — two fresh databases fed the same seed draw the
/// same references — and replay draws nothing: a database drawn under one seed
/// reopens, digests and keeps its references under another.
#[test]
fn a_reference_is_a_journaled_fact_whatever_the_source_drew_it() {
    let a = common::test_dir("reference-seed-a");
    let b = common::test_dir("reference-seed-b");
    let drawn = |dir: &Path| {
        let mut kernel =
            Kernel::create(dir, 1, with_source(options(), 7)).expect("create database");
        install_fixture(&mut kernel);
        let made = (0..5)
            .map(|i| create(&mut kernel, &format!("p{i}")).expect("a node"))
            .collect::<Vec<_>>();
        let live = common::digest(kernel.state());
        kernel.close().expect("close");
        (made, live)
    };
    let (a_made, a_live) = drawn(&a);
    let (b_made, b_live) = drawn(&b);
    assert_eq!(a_made, b_made, "the same seed draws the same references");
    assert_eq!(a_live, b_live, "the same seed: one state");
    assert!(
        a_made.iter().all(|r| r.is_version4()),
        "every drawn reference is in version 4's layout"
    );
    assert_ne!(a_made[0], a_made[1], "and each is its own");

    // Replay draws nothing: the same journal under another seed — and under
    // the operating system's own source — is the same database.
    for other in [1, 2, 1_000] {
        let (reopened, _) = Kernel::open(&a, with_source(options(), other)).expect("reopen");
        assert_eq!(
            nodes(&reopened),
            a_made,
            "seed {other}: the references stay"
        );
        assert_eq!(
            common::digest(reopened.state()),
            a_live,
            "seed {other}: one state"
        );
        reopened.close().expect("close");
    }
    let (os_reopened, _) = Kernel::open(&a, options()).expect("reopen under the OS source");
    assert_eq!(nodes(&os_reopened), a_made);
    assert_eq!(common::digest(os_reopened.state()), a_live);
    os_reopened.close().expect("close");
}

/// DEC-77 (2): the kernel draws, and draws again. A drawn reference that a
/// node holds — alive or deleted — is given to no second node. A source that
/// answers nothing, or that answers what is not a reference, fails inside the
/// kernel: `INTERNAL`, nothing journaled, and the database goes on.
#[test]
fn a_draw_that_repeats_a_held_reference_is_drawn_again_and_a_bad_source_fails_inside() {
    const FIRST: u128 = 1_000;
    const SECOND: u128 = 2_000;
    // The script: a reference of its own, then the one the first node holds
    // — drawn again — then a second of its own, and that one ever after.
    let dir = common::test_dir("reference-drawn-again");
    let (mut kernel, _) = database(
        &dir,
        scripted(
            vec![
                Ok(reference(FIRST)),
                Ok(reference(FIRST)),
                Ok(reference(SECOND)),
            ],
            reference(SECOND),
        ),
    );
    let first = create(&mut kernel, "first").expect("a node");
    assert_eq!(first, reference(FIRST));
    let second = create(&mut kernel, "second").expect("a node");
    assert_eq!(
        second,
        reference(SECOND),
        "a reference the first node holds was drawn again"
    );
    assert_eq!(nodes(&kernel), [first, second]);
    // From here the source answers the second node's reference only: four
    // draws, four times a held reference.
    let lsn = kernel.last_lsn();
    let refused = create(&mut kernel, "third").expect_err("the source repeats a held reference");
    assert_eq!(refused.code, icelatte_tx::codes::INTERNAL, "{refused}");
    assert!(
        refused.detail.contains("four times"),
        "the failure says what the source did: {refused}"
    );
    assert_eq!(kernel.last_lsn(), lsn, "nothing is journaled");
    assert_eq!(kernel.state().arrays().len(), 2, "no node was made");

    kernel.close().expect("close");
    // The database goes on under a source that draws.
    let (mut reopened, _) = Kernel::open(&dir, with_source(options(), 4)).expect("reopen");
    let next = create(&mut reopened, "after the reopen").expect("a node");
    assert_ne!(next, first);
    assert_ne!(next, second);
    reopened.close().expect("close");

    // A deleted node's reference is held still: it is given to no node again.
    // The source answers the first node's reference and nothing else.
    let dir = common::test_dir("reference-deleted-held");
    let (mut kernel, _) = database(&dir, scripted(vec![], reference(FIRST)));
    let first = create(&mut kernel, "first").expect("a node");
    assert_eq!(first, reference(FIRST));
    let made = kernel.last_lsn();
    kernel
        .execute_slots(
            0,
            &subject(),
            &Command::DeleteNode {
                node: NodeId(0),
                cascade: false,
            },
        )
        .expect("deleted");
    assert!(
        kernel.state().arrays().holds_reference(&first),
        "a deleted node's reference is held"
    );
    assert!(kernel.slot_of(&first).is_err(), "and names no node");
    let deleted_at = kernel.last_lsn();
    assert!(deleted_at > made, "the deletion was journaled");
    let refused = create(&mut kernel, "again").expect_err("a deleted node's reference");
    assert_eq!(refused.code, icelatte_tx::codes::INTERNAL, "{refused}");
    assert!(
        refused.detail.contains("four times"),
        "the failure says what the source did: {refused}"
    );
    assert_eq!(kernel.last_lsn(), deleted_at, "nothing more was journaled");
    assert_eq!(kernel.state().arrays().len(), 1, "no node was made");
    kernel.close().expect("close");

    // A source that answers nothing, or what is not a reference.
    let not_a_source = [
        (
            scripted(vec![], NodeRef::NIL),
            "which is not a reference",
            "00000000-0000-0000-0000-000000000000",
        ),
        (
            scripted(vec![], NodeRef::from_u128(1)),
            "which is not a reference",
            "00000000-0000-0000-0000-000000000001",
        ),
        (
            Arc::new(|_floor| Err("the entropy device is closed".to_string())) as ReferenceSource,
            "answered no reference",
            "the entropy device is closed",
        ),
    ];
    for (source, said, named) in not_a_source {
        let dir = common::test_dir("reference-no-source");
        let (mut kernel, lsn) = database(&dir, source);
        let refused = create(&mut kernel, "never").expect_err("the source answers nothing");
        assert_eq!(refused.code, icelatte_tx::codes::INTERNAL, "{refused}");
        assert!(
            refused.detail.contains(said) && refused.detail.contains(named),
            "the failure names what the source answered: {refused}"
        );
        assert_eq!(kernel.last_lsn(), lsn, "nothing is journaled");
        assert_eq!(kernel.state().arrays().len(), 0, "no node was made");
        kernel.close().expect("close");
    }
}

/// Replay, checkpoint, reopen and a backup round trip keep every reference;
/// a creation after the reopen draws on from where the database is.
#[test]
fn replay_checkpoint_reopen_and_a_backup_round_trip_keep_every_reference() {
    let dir = common::test_dir("reference-kept");
    let export = common::test_dir("reference-kept-export");
    let restored = common::test_dir("reference-kept-restored");
    let mut kernel = Kernel::create(&dir, 1, with_source(options(), 3)).expect("create database");
    install_fixture(&mut kernel);
    let mut made = Vec::new();
    for i in 0..6 {
        made.push(create(&mut kernel, &format!("p{i}")).expect("a node"));
    }
    kernel.checkpoint().expect("checkpoint");
    for i in 6..9 {
        made.push(create(&mut kernel, &format!("p{i}")).expect("a node after the checkpoint"));
    }
    let live = common::digest(kernel.state());
    kernel.close().expect("close");
    // The export is of the database as it closed — before the reopen below
    // goes on from there.
    icelatte_storage::backup::export_dir(&dir, &export).expect("the export");
    let manifest = icelatte_storage::backup::verify_dir(&export).expect("the export verifies");
    icelatte_storage::backup::copy_verified(&export, &manifest, &restored).expect("the restore");

    // The view is rebuilt from the records, and a fresh source under another
    // seed starts at the floor — past every reference drawn before.
    let (mut reopened, _) =
        Kernel::open(&dir, with_source(options(), 99)).expect("reopen under another seed");
    assert_eq!(nodes(&reopened), made, "replay keeps every reference");
    assert_eq!(common::digest(reopened.state()), live, "and the state");
    let next = create(&mut reopened, "after the reopen").expect("a node");
    assert_eq!(
        next,
        seeded_reference_source(99)(made.len() as u64).expect("a reference"),
        "a fresh source draws at the floor it is given"
    );
    assert!(made.iter().all(|r| *r != next), "a reference of its own");
    assert_eq!(nodes(&reopened), [made.clone(), vec![next]].concat());
    reopened.close().expect("close");

    let (mut back, _) = Kernel::open(&restored, options()).expect("open the restored copy");
    assert_eq!(nodes(&back), made, "the round trip keeps every reference");
    assert_eq!(common::digest(back.state()), live, "and the state");
    let next = create(&mut back, "after the restore").expect("a node");
    assert!(made.iter().all(|r| *r != next), "a reference of its own");
    back.close().expect("close");
}

/// SPEC-03 §9.17 (f): a database made before the reference — a MANIFEST that
/// names no `format` — is refused at open, by name, with the way out; nothing
/// is written.
#[test]
fn a_database_made_before_the_reference_is_refused_by_name() {
    let dir = common::test_dir("reference-former");
    let mut kernel = Kernel::create(&dir, 1, options()).expect("create database");
    install_fixture(&mut kernel);
    create(&mut kernel, "p").expect("a node");
    kernel.close().expect("close");
    let manifest = dir.join("MANIFEST");
    let text = std::fs::read_to_string(&manifest).expect("the MANIFEST");
    let former = text
        .lines()
        .filter(|line| !line.starts_with("format"))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    std::fs::write(&manifest, former).expect("a MANIFEST of the former format");
    let before = std::fs::read(&manifest).expect("read");

    let said = match Kernel::open(&dir, options()) {
        Ok((kernel, _)) => {
            let _ = kernel.close();
            panic!("a database of the former format opened")
        }
        Err(e) => e.to_string(),
    };
    assert!(
        said.contains("format 1") && said.contains("format 2"),
        "both formats are named: {said}"
    );
    assert!(
        said.contains("create the database again"),
        "the way out is said: {said}"
    );
    assert_eq!(
        std::fs::read(&manifest).expect("read"),
        before,
        "nothing is written"
    );
}

/// SGT-3.5: how many draws one run looks at.
const DRAWN: usize = 8192;

/// SGT-3.5: a run of the generator's draws, read as a database reads them.
/// Every reference is 16 bytes and prints as the text form of RFC 9562,
/// version 4, never the nil UUID; no draw repeats one; the 122 random bits
/// are set half the times each — no bias a run of thousands can see (six
/// standard deviations) — and the six fixed bits are what version 4's layout
/// says, in every draw.
fn assert_a_well_drawn_run(name: &str, drawn: &[NodeRef]) {
    assert_eq!(drawn.len(), DRAWN, "{name}: the run's size");
    let unique = drawn.iter().collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        unique.len(),
        drawn.len(),
        "{name}: no draw repeats a reference"
    );
    for r in drawn {
        assert!(r.is_version4() && !r.is_nil(), "{name}: {r}");
        let text = r.text();
        assert_eq!(text.len(), 36, "{name}: {text}");
        assert_eq!(
            NodeRef::parse_text(&text),
            Some(*r),
            "{name}: {text} reads back"
        );
        assert!(
            text.chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c) || c == '-'),
            "{name}: {text} is lower case"
        );
    }
    let n = drawn.len();
    let six_sigmas = 6.0 * (n as f64).sqrt() / 2.0;
    for bit in 0..128 {
        let ones = drawn
            .iter()
            .filter(|r| (r.as_u128() >> bit) & 1 == 1)
            .count();
        let set = match bit {
            // The variant's two high bits are `10` (bits 63 and 62), the
            // version nibble `0100` (bits 79..76).
            63 | 78 => ones == n,
            62 | 76 | 77 | 79 => ones == 0,
            _ => {
                assert!(
                    (ones as f64 - n as f64 / 2.0).abs() <= six_sigmas,
                    "{name}: bit {bit} is set in {ones} of {n} draws"
                );
                true
            }
        };
        assert!(set, "{name}: bit {bit} is set in {ones} of {n} draws");
    }
}

/// SGT-3.5, DEC-77 (3) — the generator is the tested thing. The operating
/// system's source: thousands of draws, each a version 4 reference of its
/// own, with no bias a run can see. The seeded source the determinism oracle
/// feeds: the same reading for every seed; a function of the seed and the
/// position — the same on every machine, pinned by one draw — and never
/// below the floor it is given.
#[test]
fn the_generator_draws_version_four_references_with_no_bias_and_the_seeded_one_is_a_function() {
    // The operating system's source.
    let source = os_reference_source();
    let os: Vec<NodeRef> = (0..DRAWN)
        .map(|_| source(0).expect("the operating system answers"))
        .collect();
    assert_a_well_drawn_run("the operating system's source", &os);

    for seed in [0u64, 1, 7, 9, u64::MAX] {
        // One source, drawing from the first position.
        let source = seeded_reference_source(seed);
        let run: Vec<NodeRef> = (0..DRAWN)
            .map(|_| source(0).expect("a reference"))
            .collect();
        assert_a_well_drawn_run(&format!("seed {seed}"), &run);
        // A function of the seed and the position: a fresh source asked at a
        // floor answers what the run drew at that position.
        for position in [0usize, 1, 77, 4096, DRAWN - 1] {
            assert_eq!(
                seeded_reference_source(seed)(position as u64).expect("a reference"),
                run[position],
                "seed {seed}, position {position}"
            );
        }
        // Never below the floor: a source asked at one floor after another
        // goes on from the higher.
        // Never below the floor: asked at one floor after another, a source
        // goes on from the higher.
        let late = seeded_reference_source(seed);
        for floor in [500u64, 501, 900, 5_000] {
            assert_eq!(
                late(floor).expect("a reference"),
                run[floor as usize],
                "seed {seed}, floor {floor}"
            );
        }
        // A source that has drawn stays ahead of a floor below where it has
        // got to.
        let ahead = seeded_reference_source(seed);
        assert_eq!(ahead(600).expect("a reference"), run[600]);
        assert_eq!(ahead(0).expect("a reference"), run[601]);
        assert_eq!(ahead(605).expect("a reference"), run[605]);
        assert_eq!(ahead(603).expect("a reference"), run[606]);
    }
    // Another seed, another reference — and the same one on every machine
    // and in every build: the first two draws of seed 9, and the first of
    // seed 21, pinned.
    assert_eq!(
        seeded_reference_source(9)(0).expect("a reference").text(),
        "c02d8a5e-87af-4a62-aeaf-52febe706064"
    );
    assert_eq!(
        seeded_reference_source(9)(1).expect("a reference").text(),
        "43ec2be5-44b5-49b6-802d-8a5e87afea62"
    );
    assert_eq!(
        seeded_reference_source(21)(0).expect("a reference").text(),
        "ea4fff29-25fe-45bf-86ca-0a95b7e825c7"
    );
    assert_ne!(
        seeded_reference_source(0)(0).expect("a reference"),
        seeded_reference_source(1)(0).expect("a reference")
    );
}

/// SGT-3.5: thousands of creations, from several writers — no two nodes
/// share a reference, the reference names its node and no other, and replay
/// keeps every one. Under the operating system's source the draws are the
/// machine's; under a seeded one the same commands from the same writers in
/// the same order draw the same references in two databases (SFT-1.4).
#[test]
fn thousands_of_creations_from_several_writers_never_share_a_reference() {
    const WRITERS: u64 = 4;
    const ROUNDS: u64 = 600;
    let run = |dir: &Path, options: KernelOptions| -> (Vec<NodeRef>, String) {
        let mut kernel = Kernel::create(dir, 1, options).expect("create database");
        install_fixture(&mut kernel);
        let mut made = Vec::new();
        for round in 0..ROUNDS {
            for writer in 0..WRITERS {
                let node = kernel
                    .execute_slots(writer, &subject(), &creation(&format!("p{round}-{writer}")))
                    .expect("a creation");
                match node {
                    Reply::Created(node) => {
                        made.push(kernel.reference_of(node).expect("a reference"))
                    }
                    other => panic!("a creation answers Created, got {other:?}"),
                }
            }
        }
        let live = common::digest(kernel.state());
        kernel.close().expect("close");
        (made, live)
    };
    let check = |made: &[NodeRef], kernel: &Kernel| {
        let unique = made.iter().collect::<std::collections::BTreeSet<_>>();
        assert_eq!(unique.len(), made.len(), "no two nodes share a reference");
        assert!(
            made.iter().all(|r| r.is_version4()),
            "every one a reference"
        );
        for (slot, reference) in made.iter().enumerate() {
            assert_eq!(
                kernel
                    .slot_of(reference)
                    .expect("the reference names its node"),
                NodeId(slot as u32),
                "and no other"
            );
        }
        assert_eq!(nodes(kernel), made, "the slots in the order of creation");
    };

    // The operating system's source: the draws are the machine's own.
    let dir = common::test_dir("reference-writers");
    let (made, live) = run(&dir, options());
    let (opened, _) = Kernel::open(&dir, options()).expect("reopen");
    check(&made, &opened);
    opened.close().expect("close");
    let (reopened, _) = Kernel::open(&dir, with_source(options(), 50)).expect("reopen");
    assert_eq!(nodes(&reopened), made, "replay keeps every reference");
    assert_eq!(common::digest(reopened.state()), live, "and the state");
    reopened.close().expect("close");

    // A seeded source: two databases, one sequence of commands — one
    // sequence of references.
    let (a_made, a_live) = run(
        &common::test_dir("reference-writers-a"),
        with_source(options(), 21),
    );
    let (b_made, b_live) = run(
        &common::test_dir("reference-writers-b"),
        with_source(options(), 21),
    );
    assert_eq!(a_made, b_made, "the same seed: the same references");
    assert_eq!(a_live, b_live, "the same seed: one state");
    assert_ne!(a_made, made, "another source, other references");
    assert_eq!(
        a_made[(WRITERS * ROUNDS - 1) as usize],
        seeded_reference_source(21)(WRITERS * ROUNDS - 1).expect("a reference"),
        "the positions count one per creation, whoever the writer"
    );
}

/// A creation that was rolled back gives nothing back: the next one draws a
/// reference of its own — a source's positions never repeat — and two fresh
/// databases fed one seed and one sequence, the rollback included, draw the
/// same references (SFT-1.4).
#[test]
fn a_rolled_back_creation_makes_the_next_one_draw_its_own_reference() {
    let run = |dir: &Path| -> (NodeRef, NodeRef, NodeRef) {
        let mut kernel =
            Kernel::create(dir, 1, with_source(options(), 11)).expect("create database");
        install_fixture(&mut kernel);
        kernel.begin_txn(7).expect("begin");
        let rolled = match kernel.execute_slots(7, &subject(), &creation("rolled back")) {
            Ok(Reply::Created(node)) => kernel
                .read_state(7)
                .reference_of(node)
                .expect("a reference"),
            other => panic!("a creation answers Created, got {other:?}"),
        };
        kernel.rollback_txn(7).expect("rollback");
        assert!(
            kernel.slot_of(&rolled).is_err(),
            "the rollback left no node under the reference"
        );
        let after = create(&mut kernel, "after the rollback").expect("drawn again");
        let third = create(&mut kernel, "and again").expect("drawn a third time");
        kernel.close().expect("close");
        (rolled, after, third)
    };
    let a = common::test_dir("reference-rollback-a");
    let b = common::test_dir("reference-rollback-b");
    let (rolled, after, third) = run(&a);
    assert_ne!(rolled, after, "the next creation draws its own reference");
    assert_ne!(after, third);
    assert_eq!(
        run(&b),
        (rolled, after, third),
        "the same sequence, the same references"
    );
}

/// The reference of a node the engine creates — a spawn — is the engine's
/// own derivation, in version 4's layout, and is never one a creation holds
/// (SPEC-03 §9.17 (e); SPEC-01 §19 DEC-70 (1)).
#[test]
fn a_spawns_reference_is_derived_and_of_version_four() {
    let dir = common::test_dir("reference-spawn");
    let mut kernel = Kernel::create(&dir, 1, options()).expect("create database");
    install_fixture(&mut kernel);
    let project = create(&mut kernel, "p").expect("a project");
    let task = kernel
        .execute(
            0,
            &subject(),
            &Command::CreateNode {
                name: None,
                graph: key("pm"),
                node_type: key("task"),
                parent: Some(project),
                attrs: vec![],
            },
        )
        .expect("a task");
    let task = match task {
        Reply::Created(node) => node,
        other => panic!("a creation answers Created, got {other:?}"),
    };
    let acted = kernel
        .execute(
            0,
            &subject(),
            &Command::Action {
                node: task,
                transition: key("spawn_sub"),
                actor: icelatte_schema::entities::ActorClass::Human,
                payload: None,
            },
        )
        .expect("the spawn");
    match acted {
        Reply::Action { spawned, .. } => {
            assert_eq!(spawned.len(), 1, "one child under the task");
            let spawned = spawned[0];
            assert!(spawned.is_version4(), "{spawned}");
            assert_ne!(spawned, project);
            assert_ne!(spawned, task);
            assert!(kernel.slot_of(&spawned).is_ok(), "the child is there");
            assert_eq!(nodes(&kernel).last(), Some(&spawned), "the last slot's");
        }
        other => panic!("an action answers Action, got {other:?}"),
    }
    kernel.close().expect("close");
}

/// A deleted node's reference names no node: a command or a read naming it
/// is `NOT_FOUND`, as one no node was ever given is, and the slot stays
/// spent — no creation takes it again (SPEC-02 §12.66; SPEC-03 §9.17).
#[test]
fn a_deleted_nodes_reference_names_no_node() {
    let dir = common::test_dir("reference-deleted");
    let mut kernel = Kernel::create(&dir, 1, options()).expect("create database");
    install_fixture(&mut kernel);
    let gone = create(&mut kernel, "gone").expect("a node");
    let spent = kernel.state().arrays().len();
    kernel
        .execute(
            0,
            &subject(),
            &Command::DeleteNode {
                node: gone,
                cascade: false,
            },
        )
        .expect("deleted");
    assert!(
        kernel.slot_of(&gone).is_err(),
        "the reference names no node"
    );
    let again = kernel
        .execute(
            0,
            &subject(),
            &Command::DeleteNode {
                node: gone,
                cascade: false,
            },
        )
        .expect_err("no node to delete");
    assert_eq!(again.code, icelatte_tx::codes::NOT_FOUND, "{again}");
    assert!(again.hint.contains(&gone.text()), "{again}");
    let read = kernel
        .read_as(0, &subject(), &icelatte_tx::Read::NodeRead { node: gone })
        .expect_err("no node to read");
    assert_eq!(read.code, icelatte_tx::codes::NOT_FOUND, "{read}");
    // The slot is spent: the next creation takes the one after it.
    create(&mut kernel, "next").expect("a node");
    assert_eq!(kernel.state().arrays().len(), spent + 1);
    kernel.close().expect("close");
}
