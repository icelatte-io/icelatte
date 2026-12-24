//! T-430.24 — the reference of a node (SPEC-01 §19 DEC-70 (1); SPEC-03 §9.17).
//! A node is identified by a 128-bit reference: drawn once at its creation
//! through an option, or supplied by the caller; read from the journal ever
//! after. The files of a database made before the reference are refused by
//! name, with the way out.

mod common;

use common::{key, options, subject};
use icelatte_core::ids::{NodeId, NodeRef};
use icelatte_tx::state::{os_reference_source, seeded_reference_source};
use icelatte_tx::{Command, Kernel, KernelOptions, Reply};
use std::path::Path;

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

fn create(
    kernel: &mut Kernel,
    reference: Option<NodeRef>,
    title: &str,
) -> Result<NodeRef, icelatte_tx::KernelError> {
    let made = kernel.execute_slots(
        0,
        &subject(),
        &Command::CreateNode {
            reference,
            name: None,
            graph: key("pm"),
            node_type: key("project"),
            parent: None,
            attrs: vec![(
                key("title"),
                icelatte_core::value::Value::str(title).expect("a title"),
            )],
        },
    );
    match made {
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
            .map(|i| create(&mut kernel, None, &format!("p{i}")).expect("a node"))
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

/// A reference the caller supplies is taken as it is; one a node holds is
/// refused by name, and nothing is journaled; the nil UUID and another
/// layout's are not references (SPEC-02 §12.64 (e)).
#[test]
fn a_reference_supplied_twice_is_already_exists_and_a_non_reference_is_refused() {
    let dir = common::test_dir("reference-twice");
    let mut kernel = Kernel::create(&dir, 1, options()).expect("create database");
    install_fixture(&mut kernel);
    let held = create(&mut kernel, Some(reference(42)), "first").expect("taken");
    assert_eq!(held, reference(42));
    let lsn = kernel.last_lsn();
    let refused = create(&mut kernel, Some(reference(42)), "second")
        .expect_err("a reference is given to one node");
    assert_eq!(
        refused.code,
        icelatte_tx::codes::ALREADY_EXISTS,
        "{refused}"
    );
    assert!(
        refused.detail.contains(&held.text()),
        "the refusal names the holder: {refused}"
    );
    assert_eq!(kernel.last_lsn(), lsn, "nothing is journaled");
    assert_eq!(
        kernel.state().arrays().len(),
        1,
        "the refused creation made no node"
    );

    for not_a_reference in [NodeRef::NIL, NodeRef::from_u128(1)] {
        let refused =
            create(&mut kernel, Some(not_a_reference), "never").expect_err("not a reference");
        assert_eq!(
            refused.code,
            icelatte_tx::codes::INVALID_KEY,
            "{not_a_reference}: {refused}"
        );
    }
    assert_eq!(kernel.last_lsn(), lsn, "nothing is journaled either");
    kernel.close().expect("close");
}

/// Replay, checkpoint, reopen and a backup round trip keep every reference.
#[test]
fn replay_checkpoint_reopen_and_a_backup_round_trip_keep_every_reference() {
    let dir = common::test_dir("reference-kept");
    let export = common::test_dir("reference-kept-export");
    let restored = common::test_dir("reference-kept-restored");
    let mut kernel = Kernel::create(&dir, 1, with_source(options(), 3)).expect("create database");
    install_fixture(&mut kernel);
    let mut made = Vec::new();
    for i in 0..6 {
        // Half supplied, half drawn: both are facts once journaled.
        let supplied = (i % 2 == 0).then(|| reference(100 + u128::from(i as u32)));
        made.push(create(&mut kernel, supplied, &format!("p{i}")).expect("a node"));
    }
    kernel.checkpoint().expect("checkpoint");
    for i in 6..9 {
        made.push(
            create(&mut kernel, None, &format!("p{i}")).expect("a node after the checkpoint"),
        );
    }
    let live = common::digest(kernel.state());
    kernel.close().expect("close");
    // The export is of the database as it closed — before the reopen below
    // goes on from there.
    icelatte_storage::backup::export_dir(&dir, &export).expect("the export");
    let manifest = icelatte_storage::backup::verify_dir(&export).expect("the export verifies");
    icelatte_storage::backup::copy_verified(&export, &manifest, &restored).expect("the restore");

    let (mut reopened, _) =
        Kernel::open(&dir, with_source(options(), 99)).expect("reopen under another seed");
    assert_eq!(nodes(&reopened), made, "replay keeps every reference");
    assert_eq!(common::digest(reopened.state()), live, "and the state");
    // The view is rebuilt from the records: a reference a node holds is
    // still refused, and a creation under the other seed goes on from there.
    let refused = create(&mut reopened, Some(made[0]), "twice").expect_err("held");
    assert_eq!(
        refused.code,
        icelatte_tx::codes::ALREADY_EXISTS,
        "{refused}"
    );
    let next = create(&mut reopened, None, "after the reopen").expect("a node");
    assert!(made.iter().all(|r| *r != next), "a reference of its own");
    assert_eq!(nodes(&reopened), [made.clone(), vec![next]].concat());
    reopened.close().expect("close");

    let (mut back, _) = Kernel::open(&restored, options()).expect("open the restored copy");
    assert_eq!(nodes(&back), made, "the round trip keeps every reference");
    assert_eq!(common::digest(back.state()), live, "and the state");
    let refused = create(&mut back, Some(made[1]), "twice").expect_err("held");
    assert_eq!(
        refused.code,
        icelatte_tx::codes::ALREADY_EXISTS,
        "{refused}"
    );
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
    create(&mut kernel, None, "p").expect("a node");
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

/// The operating system's source draws a version 4 reference every time,
/// never the same one twice; a seeded one answers from the seed and the
/// position alone, its positions counting up with its draws.
#[test]
fn the_sources_answer_a_version_four_reference() {
    let draw = os_reference_source();
    let mut seen = std::collections::BTreeSet::new();
    for floor in 0..64 {
        let drawn = draw(floor).expect("the operating system answers");
        assert!(drawn.is_version4() && !drawn.is_nil(), "{drawn}");
        assert!(seen.insert(drawn), "drawn twice: {drawn}");
    }
    // The seeded source: a function of the seed and the position — one
    // source draws each position once, counting up from the floor it is
    // given; a fresh source under the same seed draws the first again.
    let first = seeded_reference_source(9)(0).expect("a reference");
    assert!(first.is_version4());
    let seeded = seeded_reference_source(9);
    let drawn: Vec<NodeRef> = (0..256).map(|_| seeded(0).expect("a reference")).collect();
    assert_eq!(drawn[0], first, "the first draw is at the first position");
    let unique = drawn.iter().collect::<std::collections::BTreeSet<_>>();
    assert_eq!(unique.len(), drawn.len(), "no draw repeats a reference");
    assert_eq!(
        seeded_reference_source(9)(0).expect("a reference"),
        first,
        "a fresh source, the same seed, the same first reference"
    );
    // The floor is where a database has got to: a fresh source under the
    // same seed starts there — past every reference drawn before.
    let resumed = seeded_reference_source(9)(drawn.len() as u64).expect("a reference");
    assert!(
        !drawn.contains(&resumed) && resumed.is_version4(),
        "past the draws of the first source: {resumed}"
    );
    assert_ne!(
        seeded_reference_source(10)(0).expect("a reference"),
        first,
        "another seed, another reference"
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
        let rolled = match kernel.execute_slots(
            7,
            &subject(),
            &Command::CreateNode {
                reference: None,
                name: None,
                graph: key("pm"),
                node_type: key("project"),
                parent: None,
                attrs: vec![],
            },
        ) {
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
        let after = create(&mut kernel, None, "after the rollback").expect("drawn again");
        let third = create(&mut kernel, None, "and again").expect("drawn a third time");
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

/// The reference of a node the engine creates — a spawn — is derived from
/// its parent's, in version 4's layout, and is never one a creation holds
/// (SPEC-03 §9.17 (e); SPEC-01 §19 DEC-70 (1)).
#[test]
fn a_spawns_reference_is_derived_and_of_version_four() {
    let dir = common::test_dir("reference-spawn");
    let mut kernel = Kernel::create(&dir, 1, options()).expect("create database");
    install_fixture(&mut kernel);
    let project = create(&mut kernel, None, "p").expect("a project");
    let task = kernel
        .execute(
            0,
            &subject(),
            &Command::CreateNode {
                reference: None,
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
    let gone = create(&mut kernel, Some(reference(600)), "gone").expect("a node");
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
    create(&mut kernel, None, "next").expect("a node");
    assert_eq!(kernel.state().arrays().len(), spent + 1);
    kernel.close().expect("close");
}
