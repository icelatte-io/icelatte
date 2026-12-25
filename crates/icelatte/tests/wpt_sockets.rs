//! T-320 — the WPT pass over live connections (SPEC-02 §2–§10, the
//! integration-level rows) for every ID the data plane can reach without TLS
//! and without Arrow payloads: WPT-2.3, 5.1, 5.2, 6.2 (the isolation half),
//! 7.2, 7.3, 7.4, 7.5, 9.1, 9.3, 10.3, 10.6. Each test drives the real
//! listener over UDS and asserts the database through the kernel and the
//! journal it leaves behind. The rows that need TLS or Arrow (WPT-1.1's
//! TCP+mTLS leg, 3.3–3.4, 4.1 over mTLS, 5.5, 6.1, 7.1, 8.x) are T-402's and
//! T-406's — their acceptance lists carry the same IDs.

#![allow(dead_code)] // the shared harness serves several test binaries

#[path = "../../icelatte-tx/tests/common/mod.rs"]
mod common;

include!("support/harness.rs");

use icelatte_schema::entities::{ActorClass, Transition};
use icelatte_tx::Subject;
use icelatte_validate::RequiredScope;
use std::time::Instant;

const SRC: u16 = 0x0030;
const DST: u16 = 0x0031;
const KIND: u16 = 0x0032;
const CASCADE: u16 = 0x0021;
const WRITE_NODE: u16 = 0x0020;
const ATTR: u16 = 0x0040;
const VALUE: u16 = 0x0042;
const SUBTREE: u16 = 0x0072;

/// The fixture plus a `finish` transition (`open → done`) that needs two
/// rules a wire client can satisfy: `has_title` and `amount_gte_10`.
fn database_with_finish(name: &str) -> Fixture {
    let fx = database(name);
    let (mut kernel, _) = Kernel::open(&fx.dir, fx.options.clone()).expect("open");
    let finish = SchemaOp::AddTransition(
        Transition::new(
            key("finish"),
            key("task_flow"),
            key("open"),
            key("done"),
            vec![key("has_title"), key("amount_gte_10")],
            vec![ActorClass::Human],
            None,
            Default::default(),
            Vec::new(),
        )
        .expect("shape"),
    );
    kernel
        .execute_slots(0, &subject(), &Command::SchemaTxn { ops: vec![finish] })
        .expect("the finish transition");
    kernel.close().expect("close");
    fx
}

fn create_under(s: &mut Session, node_type: &str, parent: Option<NodeRef>) -> Frame {
    let mut map = tlv(&[
        (w::GRAPH, b"pm".to_vec()),
        (w::TYPE_KEY, node_type.as_bytes().to_vec()),
    ]);
    if let Some(p) = parent {
        map.put(w::PARENT, node_handle(p));
    }
    s.request(FrameType::CreateNode, map)
}

fn set_i64(s: &mut Session, node: NodeRef, attr: &str, value: i64) -> Frame {
    let mut v = vec![2];
    v.extend_from_slice(&value.to_le_bytes());
    let map = tlv(&[
        (WRITE_NODE, node_handle(node)),
        (ATTR, attr.as_bytes().to_vec()),
        (VALUE, v),
    ]);
    s.request(FrameType::AttrSet, map)
}

fn set_text(s: &mut Session, node: NodeRef, attr: &str, value: &str) -> Frame {
    let mut v = vec![5];
    v.extend_from_slice(value.as_bytes());
    let map = tlv(&[
        (WRITE_NODE, node_handle(node)),
        (ATTR, attr.as_bytes().to_vec()),
        (VALUE, v),
    ]);
    s.request(FrameType::AttrSet, map)
}

fn transition(s: &mut Session, node: NodeRef, transition: &str) -> Frame {
    let map = tlv(&[
        (WRITE_NODE, node_handle(node)),
        (w::TRANSITION, transition.as_bytes().to_vec()),
        (w::ACTOR_HINT, b"human".to_vec()),
    ]);
    s.request(FrameType::Action, map)
}

// -- WPT-5.1, WPT-2.3 ------------------------------------------------------------------

/// The reference of the node of logical id `i` — the `i`-th creation — as
/// the fixture's seeded source draws it (SPEC-01 §19 DEC-70 (1), DEC-77;
/// SPEC-03 §9.17 (e)). No surface takes a reference for a new node: a test
/// knows the draw in advance as it knows the clock, so the whole log can be
/// pipelined; a client learns the reference from the ACK.
fn reference(i: u32) -> NodeRef {
    icelatte_tx::state::seeded_reference_source(common::TEST_REFERENCE_SEED)(u64::from(i))
        .expect("the seeded source answers")
}

/// One planned write: the reference of the node it creates is known in
/// advance — the seeded source's draw — so the whole log can be pipelined.
#[derive(Clone, Debug)]
enum Step {
    Create {
        node_type: &'static str,
        parent: Option<u32>,
        id: u32,
    },
    SetAmount {
        node: u32,
        value: i64,
    },
    SetTitle {
        node: u32,
        value: &'static str,
    },
}

/// A log of `n` valid writes over the fixture's types.
fn plan(n: usize) -> Vec<Step> {
    let mut steps = Vec::new();
    let (mut next, mut projects, mut tasks) = (0u32, Vec::new(), Vec::new());
    for i in 0..n {
        match i % 4 {
            0 => {
                projects.push(next);
                steps.push(Step::Create {
                    node_type: "project",
                    parent: None,
                    id: next,
                });
                next += 1;
            }
            1 => {
                let parent = projects[i % projects.len()];
                tasks.push(next);
                steps.push(Step::Create {
                    node_type: "task",
                    parent: Some(parent),
                    id: next,
                });
                next += 1;
            }
            2 => {
                let node = tasks[i % tasks.len()];
                steps.push(Step::SetTitle { node, value: "t" });
            }
            _ => {
                // Every node gets its amount once: the attribute is monotone.
                let node = next - 1;
                steps.push(Step::SetAmount {
                    node,
                    value: i as i64 + 1,
                });
            }
        }
    }
    steps
}

fn wire_frame(step: &Step, request_id: u64) -> Frame {
    let (ft, mut map) = match step {
        Step::Create {
            node_type,
            parent,
            id: _,
        } => {
            let mut map = tlv(&[
                (w::GRAPH, b"pm".to_vec()),
                (w::TYPE_KEY, node_type.as_bytes().to_vec()),
            ]);
            if let Some(p) = parent {
                map.put(w::PARENT, node_handle(reference(*p)));
            }
            (FrameType::CreateNode, map)
        }
        Step::SetAmount { node, value } => {
            let mut v = vec![2];
            v.extend_from_slice(&value.to_le_bytes());
            (
                FrameType::AttrSet,
                tlv(&[
                    (WRITE_NODE, node_handle(reference(*node))),
                    (ATTR, b"amount".to_vec()),
                    (VALUE, v),
                ]),
            )
        }
        Step::SetTitle { node, value } => {
            let mut v = vec![5];
            v.extend_from_slice(value.as_bytes());
            (
                FrameType::AttrSet,
                tlv(&[
                    (WRITE_NODE, node_handle(reference(*node))),
                    (ATTR, b"title".to_vec()),
                    (VALUE, v),
                ]),
            )
        }
    };
    map.put_u64(REQUEST_ID, request_id);
    Frame::new(ft, map.encode())
}

fn library_command(step: &Step) -> icelatte_tx::Command<NodeRef> {
    match step {
        Step::Create {
            node_type,
            parent,
            id: _,
        } => icelatte_tx::Command::CreateNode {
            name: None,
            graph: key("pm"),
            node_type: key(node_type),
            parent: parent.map(reference),
            attrs: Vec::new(),
        },
        Step::SetAmount { node, value } => icelatte_tx::Command::AttrSet {
            node: reference(*node),
            attr: key("amount"),
            value: Value::I64(*value),
        },
        Step::SetTitle { node, value } => icelatte_tx::Command::AttrSet {
            node: reference(*node),
            attr: key("title"),
            value: Value::str(*value).expect("value"),
        },
    }
}

/// WPT-5.1 (its writes half; the interleaved reads are T-406's) with
/// WPT-2.3: 1000 writes pipelined in one burst, the credit renewed inside
/// the stream — every reply carries its command's request_id, in order; the
/// final state equals the serial replay of the same log through the library.
#[test]
fn wpt_5_1_a_thousand_pipelined_writes_equal_the_serial_replay() {
    let steps = plan(1000);
    let fx_wire = database("wpt-5-1-wire");
    let fx_lib = database("wpt-5-1-library");
    let tune = Tune::default();
    let handle = start(&fx_wire, tune.clone(), uds_peer_engine(), false);
    let mut s = Session::connect_uds(&fx_wire, &tune, 1);
    let mut sent = Vec::new();
    let mut bytes = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        bytes.extend_from_slice(&wire_frame(step, i as u64 + 1).encode());
        if (i + 1) % 50 == 0 {
            // The credit renewed inside the pipeline, as a consuming client does.
            let mut renew = TlvMap::new();
            renew.put_u64(REQUEST_ID, 0);
            renew.put(CREDIT, u32le(512));
            bytes.extend_from_slice(&Frame::new(FrameType::WindowUpdate, renew.encode()).encode());
        }
        sent.push(i as u64 + 1);
    }
    s.conn().write(&bytes);
    for id in &sent {
        let reply = s.conn().recv().expect("a reply per request");
        assert_eq!(
            decode(&reply).get_u64(REQUEST_ID),
            Some(*id),
            "zero mismatches"
        );
        assert_eq!(
            reply.frame_type,
            FrameType::Ack,
            "every planned write is accepted: {}",
            describe(&reply)
        );
    }
    assert!(
        s.conn().recv_within(Duration::from_millis(300)).is_none(),
        "nothing more"
    );
    let served = handle.shutdown().expect("kernel back");

    let (mut lib, _) = Kernel::open(&fx_lib.dir, fx_lib.options.clone()).expect("open");
    let alice = Subject::scoped(
        "alice",
        vec![
            RequiredScope::ReadSubtree,
            RequiredScope::WriteStructure,
            RequiredScope::WriteAttribute,
            RequiredScope::InvokeAction,
            RequiredScope::Administer,
        ],
    );
    for step in &steps {
        lib.execute(0, &alice, &library_command(step))
            .expect("the serial replay accepts every step");
    }
    assert_eq!(nodes(&served), nodes(&lib), "the same nodes");
    assert_eq!(
        common::digest(served.state()),
        common::digest(lib.state()),
        "final DB state equals serial replay"
    );
    assert_eq!(
        tree(&fx_wire.dir),
        tree(&fx_lib.dir),
        "and the same bytes on disk (D4)"
    );
    lib.close().expect("close");
}

// -- WPT-5.2 (ED-13) -------------------------------------------------------------------

/// WPT-5.2: a txn of three commands, the middle one invalid — pipelined, as
/// a client would send it: none of the three is applied (the single LSN
/// range is absent), the error names the failing command's problem, and the
/// command behind the failure does not run on its own (SPEC-02 §12.30).
/// COMMIT then says nothing was committed; ROLLBACK ends it; the next txn is
/// business as usual.
#[test]
fn wpt_5_2_the_middle_command_invalid_applies_none_of_the_three() {
    let fx = database("wpt-5-2");
    let tune = Tune::default();
    let handle = start(&fx, tune.clone(), uds_peer_engine(), false);
    let mut s = Session::connect_uds(&fx, &tune, 1);
    let project = node_of(&s.create("project", None));

    // The pipeline: BEGIN, create, the invalid create, another create, COMMIT.
    let mut bytes = Vec::new();
    let mut ids = Vec::new();
    let mut push = |ft: FrameType, map: TlvMap| {
        let mut map = map;
        let id = ids.len() as u64 + 100;
        map.put_u64(REQUEST_ID, id);
        ids.push(id);
        bytes.extend_from_slice(&Frame::new(ft, map.encode()).encode());
    };
    push(FrameType::TxnBegin, TlvMap::new());
    push(
        FrameType::CreateNode,
        tlv(&[
            (w::GRAPH, b"pm".to_vec()),
            (w::TYPE_KEY, b"task".to_vec()),
            (w::PARENT, node_handle(project)),
        ]),
    );
    push(
        FrameType::CreateNode,
        tlv(&[
            (w::GRAPH, b"pm".to_vec()),
            (w::TYPE_KEY, b"no_such_type".to_vec()),
            (w::PARENT, node_handle(project)),
        ]),
    );
    push(
        FrameType::CreateNode,
        tlv(&[
            (w::GRAPH, b"pm".to_vec()),
            (w::TYPE_KEY, b"project".to_vec()),
        ]),
    );
    push(FrameType::TxnCommit, TlvMap::new());
    s.conn().write(&bytes);
    let begin = s.conn().recv().expect("BEGIN");
    assert_eq!(begin.frame_type, FrameType::Ack, "{}", describe(&begin));
    // WPT-2.3: the ACK of a transaction frame echoes its request's id like
    // every reply (SPEC-02 §2, §12.19) — a pipelined client pairs by it.
    assert_eq!(
        decode(&begin).get_u64(REQUEST_ID),
        Some(ids[0]),
        "{}",
        describe(&begin)
    );
    let first = s.conn().recv().expect("command 1");
    assert_eq!(first.frame_type, FrameType::Ack, "{}", describe(&first));
    let task = node_of(&first);
    // The failing command: named by code and by its alternatives.
    let failed = s.conn().recv().expect("command 2");
    let (code, hint, _) = error_of(&failed);
    assert_eq!(code, codes::NOT_FOUND);
    assert!(
        hint.contains("known types: project, sealed_task, subtask, task"),
        "the error names the failing command's problem: {hint}"
    );
    assert_eq!(decode(&failed).get_u64(REQUEST_ID), Some(ids[2]));
    // Command 3 never runs.
    let third = s.conn().recv().expect("command 3");
    let (code, hint, detail) = error_of(&third);
    assert_eq!(code, codes::NO_OPEN_TXN, "{detail}");
    assert!(
        format!("{hint} {detail}").contains(&format!("request {}", ids[2])),
        "and says which command aborted the txn: {hint} {detail}"
    );
    // COMMIT: nothing was committed.
    let commit = s.conn().recv().expect("COMMIT");
    let (code, _, detail) = error_of(&commit);
    assert_eq!(code, codes::NO_OPEN_TXN, "{detail}");
    assert!(detail.contains("nothing was committed"), "{detail}");
    assert_eq!(decode(&commit).get_u64(REQUEST_ID), Some(ids[4]));

    // The session continues: a new txn commits as usual — each reply
    // paired with its own request.
    let id = s.send(FrameType::TxnBegin, TlvMap::new());
    let begun = s.reply_of();
    assert_eq!(begun.frame_type, FrameType::Ack);
    assert_eq!(decode(&begun).get_u64(REQUEST_ID), Some(id));
    let later = node_of(&s.create("project", None));
    let id = s.send(FrameType::TxnCommit, TlvMap::new());
    let commit = decode(&s.reply_of());
    assert!(commit.get_u64(FIRST_LSN).is_some());
    assert_eq!(
        commit.get_u64(REQUEST_ID),
        Some(id),
        "the commit's ACK echoes its id"
    );
    s.bye();

    let kernel = handle.shutdown().expect("kernel back");
    // Two nodes: the first project and the later txn's — the aborted txn's
    // create never landed. Each creation draws its own reference.
    assert_ne!(later, task, "each creation draws its own reference");
    assert_eq!(nodes(&kernel), 2, "neither create of the failed txn landed");
    let alive = |reference: &NodeRef| {
        kernel
            .slot_of(reference)
            .is_ok_and(|node| kernel.state().arrays().is_alive(node))
    };
    assert!(alive(&later));
    assert!(alive(&project));
    let units = journal_units(&fx.dir);
    let failed_txn: Vec<&Vec<RecordData>> = units
        .iter()
        .filter(|u| u.iter().any(|r| matches!(r, RecordData::AddVertex { .. })))
        .collect();
    assert_eq!(
        failed_txn.len(),
        2,
        "two creations in all: the project, the later txn's"
    );
}

/// §12.30 with DEC-53 — the kernel holds the rule, the wire names the
/// request. Nothing runs behind a failure: not even a frame the host cannot
/// read — it is refused `NO_OPEN_TXN` by the name of the request that
/// aborted the txn, not by its own fault. And nothing is held afterwards: a
/// session that will not come back releases its failed txn with its open
/// one.
#[test]
fn nothing_runs_behind_a_failure_not_even_an_unreadable_frame() {
    let fx = database("wpt-5-2-unreadable");
    let tune = Tune::default();
    let handle = start(&fx, tune.clone(), uds_peer_engine(), false);
    let mut s = Session::connect_uds(&fx, &tune, 1);
    let project = node_of(&s.create("project", None));
    s.request(FrameType::TxnBegin, TlvMap::new());

    // The failure, by its request's id.
    let failed_id = s.send(
        FrameType::CreateNode,
        tlv(&[
            (w::GRAPH, b"pm".to_vec()),
            (w::TYPE_KEY, b"no_such_type".to_vec()),
            (w::PARENT, node_handle(project)),
        ]),
    );
    let (code, _, _) = error_of(&s.reply_of());
    assert_eq!(code, codes::NOT_FOUND);

    // A frame the host cannot read (no graph) arrives behind it: refused
    // as nothing running, by the failing request's name.
    let unreadable = tlv(&[(w::TYPE_KEY, b"project".to_vec())]);
    let behind = s.request(FrameType::CreateNode, unreadable.clone());
    let (code, hint, detail) = error_of(&behind);
    assert_eq!(code, codes::NO_OPEN_TXN, "{hint} {detail}");
    assert_eq!(hint, "txn aborted");
    assert!(
        detail.contains(&format!("request {failed_id} aborted the txn")),
        "named by the request that aborted the txn: {detail}"
    );
    assert!(
        !detail.contains("graph") && code != codes::INVALID_KEY,
        "not by its own fault: {detail}"
    );

    // The same frame inside an OPEN txn fails by its own fault — and, as
    // any failure does, ends the txn: the next command is refused until
    // the rollback.
    s.request(FrameType::TxnRollback, TlvMap::new());
    s.request(FrameType::TxnBegin, TlvMap::new());
    let (code, _, _) = error_of(&s.request(FrameType::CreateNode, unreadable));
    assert_eq!(code, codes::INVALID_KEY, "its own fault this time");
    let (code, _, _) = error_of(&s.create("project", None));
    assert_eq!(code, codes::NO_OPEN_TXN, "the failure ended the txn");
    assert_eq!(
        s.request(FrameType::TxnRollback, TlvMap::new()).frame_type,
        FrameType::Ack
    );
    node_of(&s.create("project", None));
    s.bye();

    // A failed txn does not outlive its session: this one will not come
    // back — no BYE, no token — and nothing of it is held.
    let mut dead = Session::connect_uds(&fx, &tune, 2);
    dead.request(FrameType::TxnBegin, TlvMap::new());
    let (code, _, _) = error_of(&dead.request(
        FrameType::CreateNode,
        tlv(&[
            (w::GRAPH, b"pm".to_vec()),
            (w::TYPE_KEY, b"no_such_type".to_vec()),
        ]),
    ));
    assert_eq!(code, codes::NOT_FOUND);
    drop(dead);
    settle();

    let kernel = handle.shutdown().expect("kernel back");
    assert_eq!(
        kernel.txn_ended(2),
        None,
        "a session that will not come back released its failed txn"
    );
    assert!(!kernel.in_txn(2));
    assert_eq!(
        journal_units(&fx.dir).len(),
        5,
        "the fixture's three, and two projects: no failed txn, no refused command reached the journal"
    );
}

/// WPT-5.2, the other ending: ROLLBACK after the failure is acknowledged
/// and the aborted txn is forgotten.
#[test]
fn wpt_5_2_rollback_after_the_failure_is_acknowledged() {
    let fx = database("wpt-5-2-rollback");
    let tune = Tune::default();
    let handle = start(&fx, tune.clone(), uds_peer_engine(), false);
    let mut s = Session::connect_uds(&fx, &tune, 1);
    assert_eq!(
        s.request(FrameType::TxnBegin, TlvMap::new()).frame_type,
        FrameType::Ack
    );
    node_of(&s.create("project", None));
    // A command that fails before the kernel sees it: a malformed payload.
    let failed = s.request(
        FrameType::CreateNode,
        tlv(&[(w::TYPE_KEY, b"project".to_vec())]),
    );
    let (code, _, _) = error_of(&failed);
    assert_eq!(code, codes::INVALID_KEY);
    let refused = s.request(FrameType::TxnBegin, TlvMap::new());
    let (code, _, _) = error_of(&refused);
    assert_eq!(
        code,
        codes::NO_OPEN_TXN,
        "a BEGIN inside an aborted txn is refused until it is ended"
    );
    assert_eq!(
        s.request(FrameType::TxnRollback, TlvMap::new()).frame_type,
        FrameType::Ack
    );
    assert_eq!(
        s.request(FrameType::TxnBegin, TlvMap::new()).frame_type,
        FrameType::Ack,
        "and then txns work again"
    );
    s.bye();
    let kernel = handle.shutdown().expect("kernel back");
    assert_eq!(nodes(&kernel), 0, "nothing of the txn was applied");
}

// -- WPT-7.2 with WPT-7.4: hints --------------------------------------------------------

const REPLY_EDGE: u16 = 0x0091;

fn link(s: &mut Session, src: NodeRef, dst: NodeRef, kind: u8) -> Frame {
    let map = tlv(&[
        (SRC, node_handle(src)),
        (DST, node_handle(dst)),
        (KIND, vec![kind]),
    ]);
    s.request(FrameType::Link, map)
}

/// WPT-7.2 with WPT-7.4: a LINK with a kind outside the registry is refused
/// with every valid kind in the hint, and a retry built from the hint alone
/// (the first alternative) succeeds; `ACTION` with two unmet rules is
/// `REQUIREMENTS_UNMET` naming both — then one — and the same command
/// succeeds once they are satisfied, with no schema change.
#[test]
fn wpt_7_2_hints_list_the_alternatives_and_a_retry_from_the_hint_alone_succeeds() {
    let fx = database_with_finish("wpt-7-2");
    let tune = Tune::default();
    let handle = start(&fx, tune.clone(), uds_peer_engine(), false);
    let mut s = Session::connect_uds(&fx, &tune, 1);
    let a = node_of(&s.create("project", None));
    let b = node_of(&s.create("project", None));
    let task = node_of(&create_under(&mut s, "task", Some(a)));

    // LINK with a kind outside the registry: the hint is the registry.
    let (code, hint, detail) = error_of(&link(&mut s, a, b, 9));
    assert_eq!(code, codes::INVALID_KIND_PARAMS, "{detail}");
    for kind in [
        "AND=1",
        "OR=2",
        "KOFN=3",
        "GUARD=4",
        "INHIBIT=5",
        "XOR=6",
        "MIRROR=7",
        "WEIGHTED=8",
    ] {
        assert!(hint.contains(kind), "the hint lists {kind}: {hint}");
    }
    // The retry uses the hint alone: the first alternative, AND = 1.
    let linked = link(&mut s, a, b, 1);
    assert_eq!(linked.frame_type, FrameType::Ack, "{}", describe(&linked));
    assert!(decode(&linked).get_u64(REPLY_EDGE).is_some(), "the edge id");

    // Two unmet rules, both named.
    let (code, hint, detail) = error_of(&transition(&mut s, task, "finish"));
    assert_eq!(code, codes::REQUIREMENTS_UNMET, "{detail}");
    assert!(
        hint.contains("has_title") && hint.contains("amount_gte_10"),
        "{hint}"
    );
    // One satisfied: only the other is named.
    assert_eq!(
        set_text(&mut s, task, "title", "t").frame_type,
        FrameType::Ack
    );
    let (code, hint, _) = error_of(&transition(&mut s, task, "finish"));
    assert_eq!(code, codes::REQUIREMENTS_UNMET);
    assert!(
        hint.contains("amount_gte_10") && !hint.contains("has_title"),
        "{hint}"
    );
    // Both: the same command succeeds — no schema change needed.
    assert_eq!(
        set_i64(&mut s, task, "amount", 10).frame_type,
        FrameType::Ack
    );
    let done = transition(&mut s, task, "finish");
    assert_eq!(done.frame_type, FrameType::Ack, "{}", describe(&done));
    s.bye();
    let kernel = handle.shutdown().expect("kernel back");
    assert_eq!(state_of(&kernel, task), "done");
}

// -- WPT-7.3: the cascade guard --------------------------------------------------------

/// WPT-7.3: DELETE_NODE of a parent with live children and no cascade is
/// `HAS_DEPENDENTS` and deletes nothing; with cascade the whole subtree
/// goes, and the journal's unit holds the DelVertex records — children
/// before parent, nothing else deleted.
#[test]
fn wpt_7_3_delete_without_cascade_is_refused_and_with_cascade_removes_the_subtree() {
    let fx = database("wpt-7-3");
    let tune = Tune::default();
    let handle = start(&fx, tune.clone(), uds_peer_engine(), false);
    let mut s = Session::connect_uds(&fx, &tune, 1);
    let project = node_of(&s.create("project", None));
    let task = node_of(&create_under(&mut s, "task", Some(project)));
    let subtask = node_of(&create_under(&mut s, "subtask", Some(task)));
    let bystander = node_of(&s.create("project", None));
    let sub = decode(&s.request(
        FrameType::WatchSub,
        tlv(&[(KINDS, u64le(1 << KIND_STRUCT))]),
    ));
    let watch = sub.get_u64(WATCH_ID).expect("watch id");

    // No cascade: refused, and nothing was deleted.
    let (code, _, detail) = error_of(&s.request(
        FrameType::DeleteNode,
        tlv(&[(WRITE_NODE, node_handle(project))]),
    ));
    assert_eq!(code, codes::HAS_DEPENDENTS, "{detail}");
    assert_eq!(s.ping().frame_type, FrameType::Pong);
    assert!(s.drain().is_empty(), "a refused delete deletes nothing");

    // Cascade: the subtree goes — children before parent, the bystander stays.
    let deleted = s.request(
        FrameType::DeleteNode,
        tlv(&[(WRITE_NODE, node_handle(project)), (CASCADE, vec![1])]),
    );
    assert_eq!(deleted.frame_type, FrameType::Ack, "{}", describe(&deleted));
    assert_eq!(s.ping().frame_type, FrameType::Pong);
    let gone: Vec<NodeRef> = s
        .drain()
        .into_iter()
        .filter(|e| e.get_u64(WATCH_ID) == Some(watch))
        .filter_map(|e| get_node(&e, EVENT_NODE))
        .collect();
    assert_eq!(
        gone,
        vec![subtask, task, project],
        "the subtree, in journal order"
    );
    s.bye();
    let kernel = handle.shutdown().expect("kernel back");
    for gone in [project, task, subtask] {
        assert!(
            !kernel
                .slot_of(&gone)
                .is_ok_and(|node| kernel.state().arrays().is_alive(node)),
            "{gone} deleted"
        );
    }
    assert!(
        kernel
            .slot_of(&bystander)
            .is_ok_and(|node| kernel.state().arrays().is_alive(node)),
        "nothing else"
    );
    let units = journal_units(&fx.dir);
    let last = &units[units.len() - 1];
    let deleted: Vec<NodeRef> = last
        .iter()
        .filter_map(|r| match r {
            RecordData::DelVertex { node } => Some(*node),
            _ => None,
        })
        .collect();
    assert!(
        last.iter().all(|r| {
            matches!(
                r,
                RecordData::DelVertex { .. } | RecordData::Authz { allow: true, .. }
            )
        }),
        "DelVertex records and the command's own allow record: {last:?}"
    );
    assert_eq!(
        deleted,
        vec![subtask, task, project],
        "ordered DelVertex records"
    );
}

// -- WPT-7.5: the journal side --------------------------------------------------------

/// WPT-7.5, the journal half: after the grant round trip the journal holds
/// the grant, the allowed write with its AUTHZ record (subject, allow), and
/// the refused write as a unit of one AUTHZ record (subject, deny).
#[test]
fn wpt_7_5_the_journal_carries_the_grant_and_both_decisions() {
    let fx = database("wpt-7-5");
    let tune = Tune::default();
    let handle = start(
        &fx,
        tune.clone(),
        scram_engine(&[("alice", "a"), ("bob", "b")], TlsState::Any),
        false,
    );
    let mut alice = scram_session(&fx, "alice", "a", 1);
    let mut bob = scram_session(&fx, "bob", "b", 2);
    assert_eq!(error_of(&bob.create("project", None)).0, codes::FORBIDDEN);
    let map = tlv(&[
        (ROLE, b"writer".to_vec()),
        (GRANT_SUBJECT, b"bob".to_vec()),
        (GRANT_TARGET, b"database".to_vec()),
    ]);
    assert_eq!(
        alice.request(FrameType::Grant, map.clone()).frame_type,
        FrameType::Ack
    );
    assert!(
        node_of(&bob.create("project", None)).is_version4(),
        "allowed"
    );
    assert_eq!(
        alice.request(FrameType::Revoke, map).frame_type,
        FrameType::Ack
    );
    assert_eq!(
        error_of(&bob.create("project", None)).0,
        codes::FORBIDDEN,
        "denied again"
    );
    alice.bye();
    bob.bye();
    handle.shutdown().expect("kernel back");

    let units = journal_units(&fx.dir);
    let authz: Vec<&RecordData> = units
        .iter()
        .flatten()
        .filter(|r| matches!(r, RecordData::Authz { .. }))
        .collect();
    let mut decided = Vec::new();
    for r in authz {
        let RecordData::Authz {
            subject,
            allow,
            command,
            ..
        } = r
        else {
            unreachable!()
        };
        decided.push((subject.clone(), *allow, command.clone()));
    }
    assert_eq!(
        decided,
        vec![
            ("bob".to_string(), false, "CREATE_NODE".to_string()),
            ("alice".to_string(), true, "GRANT".to_string()),
            ("bob".to_string(), true, "CREATE_NODE".to_string()),
            ("alice".to_string(), true, "REVOKE".to_string()),
            ("bob".to_string(), false, "CREATE_NODE".to_string()),
        ],
        "bob's deny, allow, deny — and alice's own decisions — each with its subject and decision"
    );
    let denied: Vec<&Vec<RecordData>> = units
        .iter()
        .filter(|u| matches!(u.as_slice(), [RecordData::Authz { allow: false, .. }]))
        .collect();
    assert_eq!(denied.len(), 2, "a deny is a unit of one record");
    let allowed = units
        .iter()
        .find(|u| {
            matches!(
                u.as_slice(),
                [
                    RecordData::AddVertex { .. },
                    RecordData::Authz { allow: true, .. }
                ]
            )
        })
        .expect("the allow record rides with the command's records, closing the unit");
    assert_eq!(
        allowed.len(),
        2,
        "the allow record rides with the command's record, closing the unit"
    );
}

// -- WPT-9.1, WPT-9.3 (and ED-45's measurement) --------------------------------------

/// Renew the credit on a raw connection.
fn renew(conn: &mut Conn, frames: u32) {
    conn.send(
        FrameType::WindowUpdate,
        &tlv(&[(REQUEST_ID, u64le(0)), (CREDIT, u32le(frames))]),
    );
}

/// Subscribe to structure events — under `subtree` when given — and return
/// the watch's id. Done before anything is written: a watch starts at the
/// epoch of its subscription.
fn subscribe(s: &mut Session, subtree: Option<NodeRef>) -> u64 {
    let mut map = tlv(&[(KINDS, u64le(1 << KIND_STRUCT))]);
    if let Some(root) = subtree {
        map.put(SUBTREE, node_handle(root));
    }
    let sub = decode(&s.request(FrameType::WatchSub, map));
    sub.get_u64(WATCH_ID).expect("watch id")
}

/// A reader thread: every event of `watch` until `expected` have arrived —
/// the credit renewed as the frames are consumed, the server's PINGs
/// answered.
fn read_struct_events(mut s: Session, watch: u64, expected: usize) -> Vec<(u64, NodeRef)> {
    let mut got = Vec::new();
    let by = Instant::now() + Duration::from_secs(60);
    let mut since_renew = 0u32;
    while got.len() < expected {
        assert!(
            Instant::now() < by,
            "only {} of {expected} events arrived",
            got.len()
        );
        let Some(f) = s.conn().recv_within(Duration::from_millis(500)) else {
            continue;
        };
        let t = decode(&f);
        if f.frame_type == FrameType::Ping {
            // The PONG echoes the nonce (§12.19).
            s.conn()
                .write(&Frame::new(FrameType::Pong, t.encode()).encode());
            continue;
        }
        assert_eq!(f.frame_type, FrameType::Event, "{}", describe(&f));
        if t.get_u64(WATCH_ID) != Some(watch) {
            continue;
        }
        assert_eq!(
            t.get(EVENT_KIND).and_then(|b| b.first().copied()),
            Some(KIND_STRUCT),
            "the kinds filter is the server's: {}",
            describe(&f)
        );
        got.push((
            t.get_u64(EVENT_EPOCH).expect("epoch"),
            get_node(&t, EVENT_NODE).expect("node"),
        ));
        since_renew += 1;
        if since_renew == 32 {
            since_renew = 0;
            renew(s.conn(), 512);
        }
    }
    got
}

/// A writer thread: `count` tasks under `root`, the credit renewed as it goes.
fn write_tasks(mut s: Session, root: NodeRef, count: usize) {
    for i in 0..count {
        let ack = create_under(&mut s, "task", Some(root));
        assert_eq!(ack.frame_type, FrameType::Ack, "{}", describe(&ack));
        if (i + 1) % 40 == 0 {
            s.settle();
        }
    }
}

fn big_buffer(name: &str) -> Fixture {
    let mut o = options();
    o.limits.watch_buffer_events = 65_536;
    database_with(name, o)
}

/// WPT-9.1: 500 concurrent mutations on a watched subtree — five writers at
/// once — reach the subscriber in epoch order and without loss: the
/// (epoch, node) pairs it received are exactly the journal's.
#[test]
fn wpt_9_1_five_hundred_concurrent_mutations_on_a_watched_subtree_are_ordered_and_lossless() {
    let fx = big_buffer("wpt-9-1");
    // The watcher reads nothing while the writer works: the default
    // keepalive would reclaim it on a machine slower than the writes — the
    // test is about the order and the losslessness, not the keepalive.
    let tune = Tune {
        keepalive_ms: 60_000,
        ..Tune::default()
    };
    let handle = start(&fx, tune.clone(), uds_peer_engine(), false);
    let mut setup = Session::connect_uds(&fx, &tune, 1);
    let root = node_of(&setup.create("project", None));

    // Subscribed before a single write: the watch sees every unit.
    let mut subscriber_session = Session::connect_unnumbered(&fx, &tune);
    let subscriber_watch = subscribe(&mut subscriber_session, Some(root));
    let subscriber =
        std::thread::spawn(move || read_struct_events(subscriber_session, subscriber_watch, 500));
    let mut writers = Vec::new();
    for _ in 0..5 {
        let (fx, tune) = (fx.clone(), tune.clone());
        writers.push(std::thread::spawn(move || {
            let s = Session::connect_unnumbered(&fx, &tune);
            write_tasks(s, root, 100);
        }));
    }
    for writer in writers {
        writer.join().expect("the writer thread");
    }
    let got = subscriber.join().expect("the subscriber thread");
    assert_eq!(got.len(), 500);
    assert!(
        got.windows(2).all(|w| w[0].0 <= w[1].0),
        "epoch-ascending: {:?}",
        &got[..got.len().min(12)]
    );
    setup.bye();
    let kernel = handle.shutdown().expect("kernel back");
    let root_slot = kernel.slot_of(&root).expect("the root the reference names");
    let mut expected: Vec<(u64, NodeRef)> = kernel
        .watch_events_since(0, usize::MAX)
        .into_iter()
        .filter(|e| {
            icelatte_tx::EventKind::Struct == e.event.kind
                && kernel.in_subtree(e.event.node, root_slot)
                && e.event.node != root_slot
        })
        .map(|e| {
            (
                e.lsn,
                kernel.reference_of(e.event.node).expect("a reference"),
            )
        })
        .collect();
    let mut received = got.clone();
    expected.sort();
    received.sort();
    assert_eq!(
        received, expected,
        "no loss, nothing invented — the journal's own set"
    );
}

/// WPT-9.3: five subscribers and a thousand events — each receives all of
/// them in the same order; one slow consumer starves no other. The duration
/// is ED-45's measurement (the fan-out's cost per subscriber per unit).
#[test]
fn wpt_9_3_five_subscribers_each_receive_a_thousand_events_in_order() {
    let fx = big_buffer("wpt-9-3");
    // As WPT-9.1: the subscribers wait while the units are written.
    let tune = Tune {
        session_cap: 16,
        keepalive_ms: 60_000,
        ..Tune::default()
    };
    let handle = start(&fx, tune.clone(), uds_peer_engine(), false);
    let mut setup = Session::connect_uds(&fx, &tune, 1);
    let root = node_of(&setup.create("project", None));

    let mut subscribers = Vec::new();
    for _ in 0..5 {
        let mut s = Session::connect_unnumbered(&fx, &tune);
        let watch = subscribe(&mut s, None);
        subscribers.push(std::thread::spawn(move || {
            read_struct_events(s, watch, 1000)
        }));
    }
    let started = Instant::now();
    let mut writers = Vec::new();
    for _ in 0..5 {
        let (fx, tune) = (fx.clone(), tune.clone());
        writers.push(std::thread::spawn(move || {
            let s = Session::connect_unnumbered(&fx, &tune);
            write_tasks(s, root, 200);
        }));
    }
    for writer in writers {
        writer.join().expect("the writer thread");
    }
    let feeds: Vec<Vec<(u64, NodeRef)>> = subscribers
        .into_iter()
        .map(|s| s.join().expect("the subscriber thread"))
        .collect();
    let elapsed = started.elapsed();
    eprintln!("ED-45: 1000 units to 5 subscribers in {elapsed:?}");
    for feed in &feeds {
        assert_eq!(feed.len(), 1000);
        assert!(feed.windows(2).all(|w| w[0].0 <= w[1].0), "order preserved");
        assert_eq!(
            feed, &feeds[0],
            "each received the same thousand, in the same order"
        );
    }
    setup.bye();
    handle.shutdown().expect("kernel back");
}

// -- WPT-6.2: the slow consumer -------------------------------------------------------

/// WPT-6.2: a watch consumer that stops consuming does not slow the
/// foreground — a hundred pings while its queue is full answer within
/// noise — and it resumes where it stopped once it renews its credit: every
/// unit, in order. (The pause notice of §6 is not carried by this host.)
#[test]
fn wpt_6_2_a_stalled_watch_consumer_slows_no_one_and_resumes_on_credit() {
    let fx = big_buffer("wpt-6-2");
    let tune = Tune {
        keepalive_ms: 60_000,
        ..Tune::default()
    };
    let handle = start(&fx, tune.clone(), uds_peer_engine(), false);
    let mut setup = Session::connect_uds(&fx, &tune, 1);
    let root = node_of(&setup.create("project", None));
    // The stalled consumer: subscribed, then silent — no read, no renewal.
    let mut stalled = Session::connect_uds(&fx, &tune, 2);
    let sub = decode(&stalled.request(
        FrameType::WatchSub,
        tlv(&[(KINDS, u64le(1 << KIND_STRUCT))]),
    ));
    let stalled_watch = sub.get_u64(WATCH_ID).expect("watch id");

    let writer = {
        let fx = Fixture {
            dir: fx.dir.clone(),
            sock: fx.sock.clone(),
            sock_dir: fx.sock_dir.clone(),
            options: fx.options.clone(),
        };
        let tune = tune.clone();
        std::thread::spawn(move || {
            let s = Session::connect_unnumbered(&fx, &tune);
            write_tasks(s, root, 100);
        })
    };
    // The foreground meanwhile: a hundred round trips.
    let mut active = Session::connect_unnumbered(&fx, &tune);
    let mut latencies = Vec::new();
    for _ in 0..100 {
        let started = Instant::now();
        // The foreground is a consuming client: it renews its window.
        renew(active.conn(), 16);
        active.send(FrameType::Ping, tlv(&[(NONCE, u64le(7))]));
        match active.conn().recv_within(Duration::from_secs(3)) {
            Some(reply) => {
                assert_eq!(reply.frame_type, FrameType::Pong, "{}", describe(&reply));
                latencies.push(started.elapsed());
            }
            None => {
                eprintln!(
                    "DEBUG foreground: no reply to ping {} after {:?}",
                    latencies.len(),
                    started.elapsed()
                );
                break;
            }
        }
    }
    writer.join().expect("the writer thread");
    latencies.sort();
    let p99 = latencies[98];
    eprintln!("WPT-6.2: foreground p99 {p99:?} with a stalled consumer");
    assert!(
        p99 < Duration::from_millis(200),
        "the foreground is not slowed: p99 {p99:?}"
    );

    // Credit renewed: everything the consumer missed arrives, in order.
    renew(stalled.conn(), 4096);
    let mut missed = Vec::new();
    let by = Instant::now() + Duration::from_secs(10);
    while missed.len() < 100 && Instant::now() < by {
        assert!(Instant::now() < by, "only {} of 100 arrived", missed.len());
        let Some(f) = stalled.conn().recv_within(Duration::from_millis(500)) else {
            continue;
        };
        if f.frame_type != FrameType::Event {
            continue;
        }
        let t = decode(&f);
        if t.get_u64(WATCH_ID) == Some(stalled_watch) {
            missed.push((
                t.get_u64(EVENT_EPOCH).expect("epoch"),
                get_node(&t, EVENT_NODE).expect("node"),
            ));
        }
    }
    // Compared with the kernel's own record: which unit's event is missing.
    let stalled_early = stalled.early.len();
    stalled.bye();
    active.bye();
    setup.bye();
    let kernel = handle.shutdown().expect("kernel back");
    let root_slot = kernel.slot_of(&root).expect("the root the reference names");
    let journal: Vec<(u64, NodeRef)> = kernel
        .watch_events_since(0, usize::MAX)
        .into_iter()
        .filter(|e| icelatte_tx::EventKind::Struct == e.event.kind && e.event.node != root_slot)
        .map(|e| {
            (
                e.lsn,
                kernel.reference_of(e.event.node).expect("a reference"),
            )
        })
        .collect();
    let missing: Vec<&(u64, NodeRef)> = journal.iter().filter(|e| !missed.contains(e)).collect();
    assert!(
        missing.is_empty(),
        "{} of {} events arrived; the journal has {}; missing {:?} (early: {})",
        missed.len(),
        100,
        journal.len(),
        missing,
        stalled_early
    );
    assert_eq!(
        missed.len(),
        100,
        "resumes after credits: everything, nothing dropped"
    );
    assert!(missed.windows(2).all(|w| w[0].0 <= w[1].0), "in order");
}

// -- WPT-10.3 (ED-02): the no-hardcoded law at the wire -------------------------------

/// A request under a one-frame window: the credit is renewed first, every
/// time — what a client of the smallest legal window must do.
fn ask(s: &mut Session, ft: FrameType, map: TlvMap, credit_frames: u32) -> Frame {
    if credit_frames == 1 {
        renew(s.conn(), 8);
    }
    s.request(ft, map)
}

/// The same workload under any legal tunables: a watch, sixty planned
/// writes, one explicit txn. Returns the final digest, the bytes on disk and
/// the journal's units.
fn workload(name: &str, tune: Tune) -> (String, Vec<(std::path::PathBuf, Vec<u8>)>, usize) {
    let fx = database(name);
    let handle = start(&fx, tune.clone(), uds_peer_engine(), false);
    let mut s = Session::connect_uds(&fx, &tune, 1);
    let sub = decode(&ask(
        &mut s,
        FrameType::WatchSub,
        tlv(&[(KINDS, u64le(1 << KIND_STRUCT))]),
        tune.credit_frames,
    ));
    let watch = sub.get_u64(WATCH_ID).expect("watch id");
    for (i, step) in plan(60).iter().enumerate() {
        let frame = wire_frame(step, i as u64 + 1);
        let map = TlvMap::decode(&frame.payload).expect("tlv");
        let reply = ask(&mut s, frame.frame_type, map, tune.credit_frames);
        assert_eq!(reply.frame_type, FrameType::Ack, "{}", describe(&reply));
    }
    assert_eq!(
        ask(
            &mut s,
            FrameType::TxnBegin,
            TlvMap::new(),
            tune.credit_frames
        )
        .frame_type,
        FrameType::Ack
    );
    assert_eq!(
        create_under(&mut s, "project", None).frame_type,
        FrameType::Ack
    );
    assert_eq!(
        ask(
            &mut s,
            FrameType::TxnCommit,
            TlvMap::new(),
            tune.credit_frames
        )
        .frame_type,
        FrameType::Ack
    );
    // Every creation reached the watch: thirty in the log, one in the txn.
    let seen = s
        .drain()
        .iter()
        .filter(|e| e.get_u64(WATCH_ID) == Some(watch))
        .count();
    assert_eq!(
        seen, 31,
        "the watch saw every create, whatever the tunables"
    );
    s.bye();
    let kernel = handle.shutdown().expect("kernel back");
    let digest = common::digest(kernel.state());
    (digest, tree(&fx.dir), journal_units(&fx.dir).len())
}

/// WPT-10.3 (ED-02's wire half): every tunable at its legal extreme — the
/// smallest window, frame, cap, TTL and queue against the largest — changes
/// no result: the same workload leaves the same state, the same bytes on
/// disk and the same journal; only latency moves.
#[test]
fn wpt_10_3_every_tunable_at_its_legal_extremes_changes_no_result() {
    let smallest = Tune {
        session_cap: 1,
        credit_frames: 1,
        keepalive_ms: 500,
        keepalive_misses: 1,
        max_frame: 1024,
        resume_ttl_s: 1,
        queue_bound: 1,
        ..Tune::default()
    };
    let largest = Tune {
        session_cap: 65_535,
        credit_frames: 1_048_576,
        keepalive_ms: 3_600_000,
        keepalive_misses: 100,
        max_frame: 64 * 1024 * 1024,
        resume_ttl_s: 86_400,
        queue_bound: 1_048_576,
        ..Tune::default()
    };
    let (digest_small, tree_small, units_small) = workload("wpt-10-3-small", smallest);
    let (digest_large, tree_large, units_large) = workload("wpt-10-3-large", largest);
    assert_eq!(digest_small, digest_large, "zero result divergence");
    assert_eq!(tree_small, tree_large, "the same bytes on disk (D4)");
    assert_eq!(units_small, units_large, "journal equivalence");
}

// -- WPT-10.6 (ED-02): the hot-reload classes -----------------------------------------

/// How long a session that answers nothing stays alive.
fn reclaimed_within(mut dead: Session) -> Duration {
    let started = Instant::now();
    loop {
        match dead.conn().recv_within(Duration::from_millis(50)) {
            Some(_) => continue, // a PING, unread
            None => {
                if dead.conn().closes_within(Duration::from_millis(50)) {
                    return started.elapsed();
                }
                if started.elapsed() > Duration::from_secs(30) {
                    panic!("never reclaimed");
                }
            }
        }
    }
}

/// WPT-10.6 (ED-02's wire half): a reload with a changed keepalive reaches
/// new traffic at once — a silent session is reclaimed that much sooner —
/// while a changed `max_frame` is restart-required: not applied, the old
/// clamp still binding, and a new session's READY carrying the new credit.
#[test]
fn wpt_10_6_the_keepalive_reloads_live_and_the_frame_clamp_waits_for_a_restart() {
    let fx = database("wpt-10-6");
    let before = Tune {
        keepalive_ms: 300,
        ..Tune::default()
    };
    let after = Tune {
        keepalive_ms: 100,
        max_frame: 32 * 1024,
        credit_frames: 16,
        ..Tune::default()
    };
    let handle = start(&fx, before.clone(), uds_peer_engine(), false);
    let old_clamp = before.max_frame;

    // Two sessions under the old keepalive: both reclaimed on its schedule
    // (interval × misses = 900 ms; never before two intervals).
    let slow = reclaimed_within(Session::connect_uds(&fx, &before, 1));
    assert!(
        slow >= Duration::from_millis(600),
        "no sooner than the misses allow: {slow:?}"
    );

    // The reload: the keepalive is hot; the frame clamp and the cap are not.
    let next = ServeOptions {
        uds_path: fx.sock.clone(),
        tcp: None,
        database: "db".into(),
        listen_backlog: 64,
        max_frame_bytes: after.max_frame,
        credit_frames: after.credit_frames,
        credit_bytes: 1 << 20,
        keepalive_interval_ms: after.keepalive_ms,
        keepalive_misses: 3,
        resume_ttl_s: 300,
        session_cap_per_subject: before.session_cap,
        queue_bound: 64,
        clock: Arc::new(|| 42),
        secret_fn: test_secret,
        cursor_window_rows: 1024,
        cursor_window_bytes: 1 << 20,
        tls: None,
        proxy_protocol: false,
        admin: None,
        policy_table_path: None,
        verifier_path: None,
        identity_map_path: None,
        lifecycle: None,
    };
    let applied = handle.reload(&next);
    assert_eq!(
        applied,
        vec!["network.keepalive_interval_ms", "network.credit_frames"],
        "the hot class only, in the config's order"
    );
    assert_eq!(
        handle.reload(&next),
        Vec::<&str>::new(),
        "nothing left to apply"
    );

    // New traffic runs on the new keepalive: reclaimed in 300 ms, not 900.
    let fast = reclaimed_within(Session::connect_uds(&fx, &before, 2));
    assert!(
        fast * 2 <= slow,
        "the new keepalive applies live: {fast:?} against {slow:?}"
    );
    // The frame clamp waited for the restart: a new session's PARAMS still
    // carry the old one, whatever the reload said.
    let mut probe = Conn::uds(&fx.sock);
    let params = hello(&mut probe, PIPELINE | WATCH, after.max_frame * 2);
    assert_eq!(params.get_u64(MAX_FRAME), Some(old_clamp));
    drop(probe);
    // A new session's READY grants the reloaded credit.
    let fresh = Session::connect_uds(&fx, &before, 3);
    let mut raw = Conn::uds(&fx.sock);
    hello(&mut raw, PIPELINE | WATCH, 64 * 1024);
    auth(&mut raw, "uds_peer", 1, "");
    let ready = raw.recv().expect("READY");
    let t = decode(&ready);
    let credit = t.get(CREDIT).expect("the credit");
    assert_eq!(
        u32::from_le_bytes([credit[0], credit[1], credit[2], credit[3]]),
        after.credit_frames
    );
    let _ = fresh;
    handle.shutdown().expect("kernel back");
}

// -- WPT-7.6: no frame carries the slot -----------------------------------------------

/// The frames of the data plane — the ones whose tags name nodes.
fn data_plane() -> Vec<FrameType> {
    use FrameType::*;
    vec![
        TxnBegin,
        TxnCommit,
        TxnRollback,
        CreateNode,
        DeleteNode,
        Link,
        Unlink,
        AttrSet,
        RowAppend,
        CellsAppend,
        Action,
        Grant,
        Revoke,
        Snapshot,
        NodeRead,
        CursorOpen,
        CursorFetch,
        CursorClose,
        Blockers,
        History,
        Ack,
        Event,
        WatchSub,
        WatchUnsub,
        Status,
        Checkpoint,
        AdvanceTime,
        Reindex,
    ]
}

/// Every tag whose value names a node (SPEC-02 §12.64 (c)): a handle in a
/// request, a reference in an answer.
fn node_naming_tags() -> Vec<u16> {
    vec![
        w::PARENT,
        w::NODE,
        w::SRC,
        w::DST,
        rt::SUBTREE,
        rt::NODE,
        wt::SUBTREE,
        c::NODE,
        icelatte_wire::control::operator_tags::NODE,
        wt::EVENT_NODE,
        icelatte_wire::watches::event_tags::PARENT,
        icelatte_wire::watches::event_tags::OTHER,
        icelatte_wire::watches::event_tags::CANCEL_SIBLINGS,
    ]
}

/// One tag value that names a node, read by what it must be: in a request
/// a handle — the form byte `0`, then 16 bytes (a reference by its bytes is
/// what the tests send; an address is a form of its own, checked by its
/// shape elsewhere) —; in an answer the reference alone, 16 bytes.
fn node_field_is_a_reference(sent: bool, tag: u16, value: &[u8], frame: FrameType) {
    if sent {
        assert_eq!(
            value.len(),
            17,
            "{frame:?}, tag {tag:#06x}: a request names a node by a handle"
        );
        assert_eq!(
            value[0],
            icelatte_wire::handle::FORM_REFERENCE,
            "{frame:?}, tag {tag:#06x}"
        );
        icelatte_wire::handle::decode_reference(&value[1..])
            .unwrap_or_else(|e| panic!("{frame:?}, tag {tag:#06x}: {e}"));
    } else {
        assert_eq!(
            value.len(),
            16,
            "{frame:?}, tag {tag:#06x}: an answer names a node by its reference, never its slot"
        );
        icelatte_wire::handle::decode_reference(value)
            .unwrap_or_else(|e| panic!("{frame:?}, tag {tag:#06x}: {e}"));
    }
}

/// A session's tape, read back as frames: every frame of the data plane
/// carries its node tags as references do, and nothing four bytes long
/// sits where a node is named. The counts come back — frames, node fields —
/// so the caller proves the tape said something.
fn no_slot_in(tape: &[u8], sent: bool) -> (usize, usize) {
    let plane = data_plane();
    let naming = node_naming_tags();
    let mut at = 0;
    let (mut frames, mut fields) = (0, 0);
    while at < tape.len() {
        let frame_type = FrameType::from_byte(tape[at]).expect("a frame type on the tape");
        let len =
            u32::from_le_bytes([tape[at + 1], tape[at + 2], tape[at + 3], tape[at + 4]]) as usize;
        let payload = &tape[at + 5..at + 5 + len];
        at += 5 + len;
        frames += 1;
        if !plane.contains(&frame_type) || payload.is_empty() {
            continue;
        }
        if frame_type == FrameType::DataArrow {
            // An Arrow answer names its nodes in its columns: every column
            // of nodes is 16 bytes a value (§12.13 (c), §12.64 (c)).
            let (_, streams) =
                icelatte_wire::arrow::ArrowFrame::decode(payload).expect("an Arrow frame");
            for stream in streams {
                for batch in icelatte_wire::arrow::read_stream(stream).expect("the batches") {
                    for field in batch.schema().fields() {
                        if ["node_id", "parent", "src", "dst"].contains(&field.name().as_str()) {
                            assert_eq!(
                                field.data_type(),
                                &arrow::datatypes::DataType::FixedSizeBinary(16),
                                "{}: a reference a value",
                                field.name()
                            );
                            fields += batch.num_rows();
                        }
                    }
                }
            }
            continue;
        }
        let tlv = TlvMap::decode(payload).expect("a data-plane frame is TLV");
        let (tag, value): (Vec<u16>, Vec<Vec<u8>>) = tlv.into_owned().into_iter().unzip();
        for (tag, value) in tag.into_iter().zip(value) {
            if naming.contains(&tag) {
                fields += 1;
                node_field_is_a_reference(sent, tag, &value, frame_type);
            }
        }
        // The ACK of an action lists the nodes it spawned — a reference an
        // entry — and the ones it cancelled — an entry naming its node.
        let tlv = TlvMap::decode(payload).expect("a data-plane frame is TLV");
        if let Some(spawned) = tlv.get(c::SPAWNED) {
            for entry in icelatte_wire::tlv::decode_list(spawned).expect("a list") {
                fields += 1;
                node_field_is_a_reference(sent, c::SPAWNED, entry, frame_type);
            }
        }
        if let Some(cancelled) = tlv.get(c::CANCELLED) {
            for entry in icelatte_wire::tlv::decode_list(cancelled).expect("a list") {
                let entry = TlvMap::decode(entry).expect("an entry");
                let node = entry.get(c::NODE).expect("the entry names its node");
                fields += 1;
                node_field_is_a_reference(sent, c::NODE, node, frame_type);
            }
        }
    }
    (frames, fields)
}

/// WPT-7.6: the dense slot stays inside the kernel — no frame carries it.
/// A session writes and reads every kind of node-bearing frame; its wire
/// record, read back as frames, names a node by its reference alone: 16
/// bytes in every answer and event, a handle in every request.
#[test]
fn wpt_7_6_no_frame_carries_the_slot() {
    let fx = database_with_finish("wpt-7-6");
    let tune = Tune::default();
    let handle = start(&fx, tune.clone(), uds_peer_engine(), false);
    let mut s = arrow_session(&fx, &tune, 1);

    // Two roots, a child, a spawn, an edge, and every read that names a node.
    let drawn = node_of(&s.create("project", None));
    let task = node_of(&create_under(&mut s, "task", Some(drawn)));
    let root = node_of(&s.create("project", None));
    assert_ne!(root, drawn, "a reference of its own");
    assert!(
        drawn.is_version4() && task.is_version4() && root.is_version4(),
        "every reference is in version 4's layout"
    );
    assert_eq!(
        set_text(&mut s, task, "title", "t").frame_type,
        FrameType::Ack
    );
    let spawned = transition(&mut s, task, "spawn_sub");
    assert_eq!(spawned.frame_type, FrameType::Ack, "{}", describe(&spawned));
    link(&mut s, task, drawn, 1);
    for read in [FrameType::NodeRead, FrameType::Blockers, FrameType::History] {
        let reply = s.request(read, tlv(&[(R_NODE, node_handle(task))]));
        assert_eq!(
            reply.frame_type,
            FrameType::Ack,
            "{read:?}: {}",
            describe(&reply)
        );
    }
    let scoped = s.request(FrameType::Snapshot, tlv(&[(R_SUBTREE, node_handle(drawn))]));
    assert_eq!(
        scoped.frame_type,
        FrameType::DataArrow,
        "{}",
        describe(&scoped)
    );
    let sub = s.request(FrameType::WatchSub, tlv(&[(SUBTREE, node_handle(drawn))]));
    assert_eq!(sub.frame_type, FrameType::Ack, "{}", describe(&sub));
    // A second task completes; an event of the watched subtree reaches the
    // session.
    let second = node_of(&create_under(&mut s, "task", Some(drawn)));
    assert_eq!(
        set_text(&mut s, second, "title", "t").frame_type,
        FrameType::Ack
    );
    assert_eq!(
        set_i64(&mut s, second, "amount", 10).frame_type,
        FrameType::Ack
    );
    let done = transition(&mut s, second, "finish");
    assert_eq!(done.frame_type, FrameType::Ack, "{}", describe(&done));
    let events = s.events();
    assert!(
        events.iter().any(|e| e.get(EVENT_NODE).is_some()),
        "a watch event names its node: {events:?}"
    );
    s.ping();

    let (sent, received) = s.wire_tape();
    s.bye();
    let kernel = handle.shutdown().expect("kernel back");
    assert!(kernel.slot_of(&drawn).is_ok(), "the session wrote");

    let (sent_frames, sent_fields) = no_slot_in(&sent, true);
    let (got_frames, got_fields) = no_slot_in(&received, false);
    assert!(
        sent_frames > 12 && got_frames > 12,
        "{sent_frames} sent, {got_frames} received"
    );
    assert!(
        sent_fields >= 12 && got_fields >= 12,
        "{sent_fields} node fields sent, {got_fields} received: the tape names nodes"
    );
}

/// WPT-7.8 (SPEC-02 §12.68): `none` over a socket clears a `node_ref` that
/// is not `required` — the node reads none —; on a vector it is `SCHEMA`,
/// naming the rule; the type byte alone is `none`, more is not; and a node
/// that a cell of another node references is not deleted, with or without
/// `cascade` — the holders are counted and named by reference, path and
/// attribute, with the command that clears the first —; cleared, it is.
#[test]
fn wpt_7_8_none_clears_a_reference_and_the_holders_hold_the_delete() {
    use arrow::array::{Array, AsArray};
    use icelatte_core::value::Value;
    use icelatte_wire::value::NONE;

    let fx = database_with_finish("wpt-7-8");
    let tune = Tune::default();
    let handle = start(&fx, tune.clone(), uds_peer_engine(), false);
    let mut s = arrow_session(&fx, &tune, 1);
    let target = node_of(&s.create("project", None));
    let holders = [0, 1].map(|_| node_of(&s.create("project", None)));
    // The nodes a snapshot lists a cell of one attribute for. The snapshot's
    // scalars batch is wide — a column an attribute, a null an absent cell —
    // and a column is there only while some node holds a cell of it.
    let holders_of = |s: &mut Session, attr: &str| -> Vec<NodeRef> {
        let Answer::Arrow(_, streams) = s.read(FrameType::Snapshot, TlvMap::new()) else {
            panic!("SNAPSHOT answers Arrow")
        };
        let batch = &streams[2][0];
        let nodes = batch
            .column_by_name("node_id")
            .expect("node_id")
            .as_fixed_size_binary();
        let Some(cells) = batch.column_by_name(attr) else {
            return Vec::new();
        };
        (0..batch.num_rows())
            .filter(|row| !cells.is_null(*row))
            .map(|row| {
                icelatte_wire::handle::decode_reference(nodes.value(row)).expect("a reference")
            })
            .collect()
    };
    let nodes = |s: &mut Session| -> usize {
        let Answer::Arrow(_, streams) = s.read(FrameType::Snapshot, TlvMap::new()) else {
            panic!("SNAPSHOT answers Arrow")
        };
        streams[0][0].num_rows()
    };
    let set_owner = |s: &mut Session, node: NodeRef| {
        let mut value = Vec::new();
        icelatte_wire::value::encode_inline(&Value::NodeRef(target), &mut value);
        s.request(
            FrameType::AttrSet,
            tlv(&[
                (WRITE_NODE, node_handle(node)),
                (ATTR, b"owner".to_vec()),
                (VALUE, value),
            ]),
        )
    };
    let attr_set = |s: &mut Session, node: NodeRef, attr: &[u8], value: Vec<u8>| {
        s.request(
            FrameType::AttrSet,
            tlv(&[
                (WRITE_NODE, node_handle(node)),
                (ATTR, attr.to_vec()),
                (VALUE, value),
            ]),
        )
    };
    for holder in holders {
        assert_eq!(set_owner(&mut s, holder).frame_type, FrameType::Ack);
    }
    assert_eq!(
        holders_of(&mut s, "owner").len(),
        2,
        "two cells reference the target"
    );

    // `none`: the type byte alone.
    let cleared = attr_set(&mut s, holders[0], b"owner", vec![NONE]);
    assert_eq!(cleared.frame_type, FrameType::Ack, "{}", describe(&cleared));
    assert_eq!(
        holders_of(&mut s, "owner"),
        vec![holders[1]],
        "the cleared cell reads none"
    );
    // On a vector it is the kernel's word, and so is more than the byte.
    let task = node_of(&create_under(&mut s, "task", Some(holders[0])));
    let (code, hint, detail) = error_of(&attr_set(&mut s, task, b"log", vec![NONE]));
    assert_eq!(code, codes::SCHEMA, "{hint} / {detail}");
    assert!(hint.contains("`node_ref`"), "the rule is named: {hint}");
    let (code, hint, detail) = error_of(&attr_set(&mut s, task, b"owner", vec![NONE, 9]));
    assert_eq!(code, codes::INVALID_KEY, "{hint} / {detail}");

    // The holders hold the delete, with and without cascade.
    for cascade in [false, true] {
        let mut map = tlv(&[(WRITE_NODE, node_handle(target))]);
        if cascade {
            map.put(CASCADE, vec![1]);
        }
        let (code, hint, detail) = error_of(&s.request(FrameType::DeleteNode, map));
        assert_eq!(code, codes::HAS_DEPENDENTS, "{hint}");
        assert!(
            hint.contains("referenced by 1 nodes"),
            "the count is in the hint: {hint}"
        );
        assert!(
            detail.contains(r#""count":1"#)
                && detail.contains(&holders[1].text())
                && detail.contains(r#""attr":"owner""#)
                && detail.contains(r#""clear":"set node "#),
            "the holder by reference, path and attribute, and the command: {detail}"
        );
    }
    assert_eq!(nodes(&mut s), 4, "nothing is deleted");

    // Cleared, the delete goes through.
    assert_eq!(
        attr_set(&mut s, holders[1], b"owner", vec![NONE]).frame_type,
        FrameType::Ack
    );
    assert!(
        holders_of(&mut s, "owner").is_empty(),
        "no cell references it"
    );
    let deleted = s.request(
        FrameType::DeleteNode,
        tlv(&[(WRITE_NODE, node_handle(target))]),
    );
    assert_eq!(deleted.frame_type, FrameType::Ack, "{}", describe(&deleted));
    s.bye();
    let kernel = handle.shutdown().expect("kernel back");
    assert!(kernel.slot_of(&target).is_err(), "the target is gone");
    assert!(
        kernel.slot_of(&holders[0]).is_ok() && kernel.slot_of(&holders[1]).is_ok(),
        "the holders stay"
    );
}

/// WPT-7.9 (SPEC-02 §12.68): unique values over a socket. `create_attribute`
/// carries `0x0245 unique` and `SCHEMA_READ`'s attributes table carries the
/// column; a second holder is `ALREADY_EXISTS`, naming the holder, and
/// nothing of the write is in the state; the tightening is `SCHEMA` with the
/// count, the plan and the commit agreeing, nothing deleted; and
/// `vector<node_ref>` is `SCHEMA`.
#[test]
fn wpt_7_9_unique_values_cross_the_wire() {
    use arrow::array::{Array, AsArray};
    use icelatte_schema::entities::{
        AttrType, AttributeDef, AttributeSet, ElemType, Monotonicity, ScalarType, SetKind,
        UniqueScope,
    };
    use icelatte_schema::key::Key;
    use icelatte_schema::txn::SchemaOp;
    use icelatte_wire::schema;

    const SCHEMA_EPOCH: u16 = 0x0123;
    const A_SCHEMA_EPOCH: u16 = 0x0113;
    let fx = database("wpt-7-9");
    let tune = Tune::default();
    let handle = start(&fx, tune.clone(), uds_peer_engine(), false);
    let mut s = arrow_session(&fx, &tune, 1);
    let key = |text: &str| Key::parse(text).expect("a key");
    // The catalog's epoch, as `SCHEMA_READ`'s header carries it.
    let catalog_epoch = |s: &mut Session| -> u64 {
        match s.read(FrameType::SchemaRead, TlvMap::new()) {
            Answer::Arrow(header, _) => header.get_u64(A_SCHEMA_EPOCH).expect("a schema epoch"),
            other => panic!("{}", answer_describe(&other)),
        }
    };
    // The nodes a snapshot lists a cell of one attribute for.
    let holders_of = |s: &mut Session, attr: &str| -> Vec<NodeRef> {
        let Answer::Arrow(_, streams) = s.read(FrameType::Snapshot, TlvMap::new()) else {
            panic!("SNAPSHOT answers Arrow")
        };
        let batch = &streams[2][0];
        let nodes = batch
            .column_by_name("node_id")
            .expect("node_id")
            .as_fixed_size_binary();
        let Some(cells) = batch.column_by_name(attr) else {
            return Vec::new();
        };
        (0..batch.num_rows())
            .filter(|row| !cells.is_null(*row))
            .map(|row| {
                icelatte_wire::handle::decode_reference(nodes.value(row)).expect("a reference")
            })
            .collect()
    };
    let project = node_of(&s.create("project", None));
    let a = node_of(&create_under(&mut s, "task", Some(project)));
    let b = node_of(&create_under(&mut s, "task", Some(project)));

    // A value unique in a graph, on an attribute the task type takes.
    let ops = vec![
        SchemaOp::CreateAttribute(AttributeDef {
            key: key("ticket"),
            attr_type: AttrType::Scalar(ScalarType::String),
            required: false,
            default: None,
            codec_override: None,
            monotonicity: Monotonicity::None,
            write_scope: None,
            unique: UniqueScope::Graph,
        }),
        SchemaOp::CreateAttributeSet(AttributeSet {
            key: key("tickets"),
            kind: SetKind::ScalarSet,
            members: vec![key("ticket")],
            write_scope: None,
        }),
        SchemaOp::AlterNodeType {
            type_key: key("task"),
            add_sets: vec![key("tickets")],
            remove_sets: vec![],
        },
    ];
    let Answer::Ack(ack) = s.read(FrameType::SchemaTxn, ops_frame(&ops)) else {
        panic!("SCHEMA_TXN is an ACK")
    };
    assert!(ack.get_u64(SCHEMA_EPOCH) >= Some(2), "{ack:?}");
    let Answer::Arrow(_, streams) = s.read(FrameType::SchemaRead, TlvMap::new()) else {
        panic!("SCHEMA_READ answers Arrow")
    };
    let attributes = table_of(&streams, "attributes");
    let unique = column_strings(attributes, "key")
        .into_iter()
        .zip(column_strings(attributes, "unique"))
        .find(|(k, _)| k == "ticket")
        .expect("the attribute is listed");
    assert_eq!(unique.1, "graph", "the `unique` column is carried");

    // A second holder: refused by name, nothing of the write in the state.
    assert_eq!(
        set_text(&mut s, a, "ticket", "T-1").frame_type,
        FrameType::Ack
    );
    let (code, hint, detail) = error_of(&set_text(&mut s, b, "ticket", "T-1"));
    assert_eq!(code, codes::ALREADY_EXISTS, "{hint}");
    assert!(
        hint.contains("held by") && hint.contains(&a.text()),
        "{hint}"
    );
    assert!(
        detail.contains(r#""attr":"ticket""#) && detail.contains(r#""scope":"graph""#),
        "{detail}"
    );
    assert_eq!(
        holders_of(&mut s, "ticket"),
        vec![a],
        "nothing of the write is in the state"
    );

    // The tightening: the plan and the commit say the same, with the count.
    assert_eq!(
        set_text(&mut s, a, "title", "same").frame_type,
        FrameType::Ack
    );
    assert_eq!(
        set_text(&mut s, b, "title", "same").frame_type,
        FrameType::Ack
    );
    let tighten = SchemaOp::AlterAttributeUnique {
        attr_key: key("title"),
        unique: UniqueScope::Parent,
    };
    let Answer::Ack(plan) = s.read(
        FrameType::SchemaPlan,
        ops_frame(std::slice::from_ref(&tighten)),
    ) else {
        panic!("SCHEMA_PLAN is an ACK")
    };
    let rows = schema::decode_results(&plan).expect("the report");
    assert!(!rows[0].accepted, "{:?}", rows[0]);
    assert_eq!(
        rows[0].r13,
        Some((
            "UNIQUE_DUPLICATES".to_string(),
            "op[0]: {\"duplicates\":1,\"attr\":\"title\"}".to_string()
        )),
        "the entry says how many stand: {:?}",
        rows[0]
    );
    let epoch = catalog_epoch(&mut s);
    let reply = s.request(
        FrameType::SchemaTxn,
        ops_frame(std::slice::from_ref(&tighten)),
    );
    let (code, _, detail) = error_of(&reply);
    assert_eq!(code, codes::SCHEMA, "{detail}");
    assert!(
        detail.contains(r#""duplicates":1"#) && detail.contains(r#""attr":"title""#),
        "the commit says what the plan said: {detail}"
    );
    assert_eq!(
        catalog_epoch(&mut s),
        epoch,
        "nothing applied, nothing deleted"
    );

    // Drained, the tightening goes through and binds the next write.
    assert_eq!(
        set_text(&mut s, b, "title", "other").frame_type,
        FrameType::Ack
    );
    let Answer::Ack(_) = s.read(FrameType::SchemaTxn, ops_frame(&[tighten])) else {
        panic!("SCHEMA_TXN is an ACK")
    };
    assert_eq!(catalog_epoch(&mut s), epoch + 1);
    let (code, hint, _) = error_of(&set_text(&mut s, a, "title", "other"));
    assert_eq!(code, codes::ALREADY_EXISTS, "{hint}");

    // A vector of references: refused at the transaction, the reason named.
    let reply = s.request(
        FrameType::SchemaTxn,
        ops_frame(&[SchemaOp::CreateAttribute(AttributeDef {
            key: key("refs"),
            attr_type: AttrType::Vector {
                elem: ElemType::Scalar(ScalarType::NodeRef),
            },
            required: false,
            default: None,
            codec_override: None,
            monotonicity: Monotonicity::None,
            write_scope: None,
            unique: UniqueScope::None,
        })]),
    );
    let (code, _, detail) = error_of(&reply);
    assert_eq!(code, codes::SCHEMA, "{detail}");
    assert!(detail.contains("refs"), "the attribute is named: {detail}");
    s.bye();
    let kernel = handle.shutdown().expect("kernel back");
    assert!(
        !kernel
            .state()
            .catalog()
            .attributes
            .contains_key(&key("refs")),
        "nothing of it is in the catalog"
    );
}
