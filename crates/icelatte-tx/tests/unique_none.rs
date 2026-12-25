//! T-430.27 — unique values, `none`, and the holders (SPEC-01 §19 DEC-70
//! (5)–(7); SGT-3.9, SGT-3.10, SGT-7.4, SGT-7.5, SGT-16.6). A value declared
//! `unique` has one holder in its scope and a second is refused by name; a
//! `node_ref` that is not required is cleared by `none`; a node that other
//! nodes reference is not deleted until they are.

mod common;

use common::{key, options, subject};
use icelatte_core::ids::NodeRef;
use icelatte_core::value::Value;
use icelatte_schema::entities::{
    AttrType, AttributeDef, AttributeSet, ElemType, Monotonicity, ScalarType, SetKind, UniqueScope,
};
use icelatte_schema::txn::SchemaOp;
use icelatte_tx::codes::{ALREADY_EXISTS, HAS_DEPENDENTS, SCHEMA};
use icelatte_tx::{Command, Kernel, KernelError, Read, ReadReply, Reply};

fn attr(key_text: &str, ty: AttrType, required: bool, unique: UniqueScope) -> SchemaOp {
    SchemaOp::CreateAttribute(AttributeDef {
        key: key(key_text),
        attr_type: ty,
        required,
        default: None,
        codec_override: None,
        monotonicity: Monotonicity::None,
        write_scope: None,
        unique,
    })
}

fn set_of(key_text: &str, kind: SetKind, members: &[&str]) -> SchemaOp {
    SchemaOp::CreateAttributeSet(AttributeSet {
        key: key(key_text),
        kind,
        members: members.iter().map(|m| key(m)).collect(),
        write_scope: None,
    })
}

/// The fixture and what these tests read: a required `node_ref` on a task
/// (`guardian`), a value unique among the children of one parent (`code`),
/// one unique in a graph (`tag`), a vector unique in a node (`series`), and
/// one unique at a key across the nodes (`shared`).
fn lab(name: &str) -> (icelatte_tests::scratch::Scratch, Kernel) {
    let (dir, mut kernel) = common::kernel(name);
    let ops = vec![
        attr(
            "guardian",
            AttrType::Scalar(ScalarType::NodeRef),
            true,
            UniqueScope::None,
        ),
        attr(
            "code",
            AttrType::Scalar(ScalarType::String),
            false,
            UniqueScope::Parent,
        ),
        attr(
            "tag",
            AttrType::Scalar(ScalarType::String),
            false,
            UniqueScope::Graph,
        ),
        attr(
            "series",
            AttrType::Vector {
                elem: ElemType::Scalar(ScalarType::I64),
            },
            false,
            UniqueScope::Node,
        ),
        attr(
            "shared",
            AttrType::Vector {
                elem: ElemType::Scalar(ScalarType::I64),
            },
            false,
            UniqueScope::SharedKey,
        ),
        set_of("extra_root", SetKind::ScalarSet, &["code", "tag"]),
        set_of("extra", SetKind::ScalarSet, &["guardian", "code", "tag"]),
        set_of("extra_table", SetKind::TableSet, &["series", "shared"]),
        SchemaOp::AlterNodeType {
            type_key: key("project"),
            add_sets: vec![key("extra_root"), key("extra_table")],
            remove_sets: vec![],
        },
        SchemaOp::AlterNodeType {
            type_key: key("task"),
            add_sets: vec![key("extra"), key("extra_table")],
            remove_sets: vec![],
        },
    ];
    kernel
        .execute_slots(0, &subject(), &Command::SchemaTxn { ops })
        .expect("the schema of the tests");
    (dir, kernel)
}

fn text(value: &str) -> Value {
    Value::str(value).expect("a string")
}

/// A root project.
fn root(kernel: &mut Kernel, name: &str) -> NodeRef {
    let made = kernel
        .execute_slots(
            0,
            &subject(),
            &Command::CreateNode {
                name: Some(key(name)),
                graph: key("pm"),
                node_type: key("project"),
                parent: None,
                attrs: vec![(key("title"), text(name))],
            },
        )
        .expect("a root");
    match made {
        Reply::Created(node) => kernel.reference_of(node).expect("a reference"),
        other => panic!("a creation answers Created, got {other:?}"),
    }
}

/// A task under `parent`, guarded by it.
fn task(kernel: &mut Kernel, parent: NodeRef, name: &str) -> NodeRef {
    let made = kernel
        .execute(
            0,
            &subject(),
            &Command::CreateNode {
                name: Some(key(name)),
                graph: key("pm"),
                node_type: key("task"),
                parent: Some(parent),
                attrs: vec![
                    (key("title"), text(name)),
                    (key("guardian"), Value::NodeRef(parent)),
                ],
            },
        )
        .expect("a task");
    match made {
        Reply::Created(node) => node,
        other => panic!("a creation answers Created, got {other:?}"),
    }
}

fn set(kernel: &mut Kernel, node: NodeRef, attr: &str, value: Value) -> Result<Reply, KernelError> {
    kernel.execute(
        0,
        &subject(),
        &Command::AttrSet {
            node,
            attr: key(attr),
            value,
        },
    )
}

fn clear(kernel: &mut Kernel, node: NodeRef, attr: &str) -> Result<Reply, KernelError> {
    kernel.execute(
        0,
        &subject(),
        &Command::ClearAttr {
            node,
            attr: key(attr),
        },
    )
}

/// Cells appended to a vector: `(k, value)` pairs, the value an integer.
fn append(
    kernel: &mut Kernel,
    node: NodeRef,
    attr: &str,
    cells: Vec<(u64, i64)>,
) -> Result<Reply, KernelError> {
    kernel.execute(
        0,
        &subject(),
        &Command::CellsAppend {
            node,
            attr: key(attr),
            cells: cells.into_iter().map(|(k, v)| (k, Value::I64(v))).collect(),
        },
    )
}

fn rows(
    kernel: &mut Kernel,
    node: NodeRef,
    set_key: &str,
    rows: Vec<Vec<(&str, Value)>>,
) -> Result<Reply, KernelError> {
    kernel.execute(
        0,
        &subject(),
        &Command::RowAppend {
            node,
            set: key(set_key),
            rows: rows
                .into_iter()
                .map(|cells| icelatte_tx::Row {
                    k_skip: 0,
                    cells: cells.into_iter().map(|(k, v)| (key(k), v)).collect(),
                })
                .collect(),
        },
    )
}

fn scalars(kernel: &mut Kernel, node: NodeRef) -> Vec<(icelatte_schema::key::Key, Value)> {
    let read = kernel
        .read_as(0, &subject(), &Read::NodeRead { node })
        .expect("the node reads");
    match read {
        ReadReply::Node(view) => view.scalars,
        other => panic!("NODE_READ answers a node, got {other:?}"),
    }
}

fn alive(kernel: &Kernel, node: NodeRef) -> bool {
    kernel.slot_of(&node).is_ok()
}

/// SGT-7.4: a value is unique among the holders of its attribute in the
/// scope declared — a second holder is refused by name, nothing journaled,
/// and outside the scope the same value is another node's.
#[test]
fn a_second_holder_of_a_unique_value_is_refused_by_name_and_nothing_is_journaled() {
    let (_dir, mut kernel) = lab("unique-scopes");
    let first = root(&mut kernel, "first");
    let second = root(&mut kernel, "second");
    let a = task(&mut kernel, first, "a");
    let b = task(&mut kernel, first, "b");
    let c = task(&mut kernel, second, "c");

    // `parent`: among the children of one parent.
    set(&mut kernel, a, "code", text("x")).expect("the first holder");
    let lsn = kernel.last_lsn();
    let refused = set(&mut kernel, b, "code", text("x")).expect_err("a second holder");
    assert_eq!(refused.code, ALREADY_EXISTS, "{refused}");
    assert!(
        refused.hint.contains("held by /pm/first/a (") && refused.hint.contains("`code`"),
        "the holder by its path and its reference: {refused}"
    );
    assert!(refused.hint.contains(&a.text()), "{refused}");
    assert!(
        refused.detail.contains(r#""attr":"code""#)
            && refused.detail.contains(r#""scope":"parent""#),
        "the detail names the attribute, the scope and the holder: {refused}"
    );
    assert!(refused.detail.contains(&a.text()), "{refused}");
    assert_eq!(kernel.last_lsn(), lsn, "nothing is journaled");
    set(&mut kernel, c, "code", text("x")).expect("another parent: the same value");
    set(&mut kernel, second, "code", text("x")).expect("a root's group is the roots");
    // Writing the holder's own cell again is no second holder.
    set(&mut kernel, a, "code", text("x")).expect("its own cell");
    // `graph`: among the nodes of one graph.
    set(&mut kernel, a, "tag", text("t")).expect("the first holder");
    let refused = set(&mut kernel, c, "tag", text("t")).expect_err("a second holder");
    assert_eq!(refused.code, ALREADY_EXISTS, "{refused}");
    assert!(refused.detail.contains(r#""scope":"graph""#), "{refused}");

    // `node`: among the cells of one node's vector.
    append(&mut kernel, a, "series", vec![(1, 1), (2, 2)]).expect("the first cells");
    let lsn = kernel.last_lsn();
    let refused = append(&mut kernel, a, "series", vec![(3, 2)]).expect_err("the value again");
    assert_eq!(refused.code, ALREADY_EXISTS, "{refused}");
    assert_eq!(kernel.last_lsn(), lsn, "nothing is journaled");
    append(&mut kernel, b, "series", vec![(1, 1), (2, 2)]).expect("another node: the same values");
    // In one command, twice.
    let refused =
        append(&mut kernel, b, "series", vec![(3, 3), (4, 3)]).expect_err("twice in one command");
    assert_eq!(refused.code, ALREADY_EXISTS, "{refused}");

    set(&mut kernel, b, "tag", text("u")).expect("another value in the graph");

    // `shared_key`: among the cells at one key, across the nodes.
    append(&mut kernel, a, "shared", vec![(5, 5), (9, 9)]).expect("the first holder");
    let refused = append(&mut kernel, b, "shared", vec![(7, 7), (9, 9)]).expect_err("at the key");
    assert_eq!(refused.code, ALREADY_EXISTS, "{refused}");
    append(&mut kernel, b, "shared", vec![(10, 5)]).expect("another key: the same value");

    // A row is a write like any other: its cells meet the rule.
    let refused = rows(
        &mut kernel,
        b,
        "extra_table",
        vec![
            vec![("series", Value::I64(9))],
            vec![("series", Value::I64(9))],
        ],
    )
    .expect_err("twice in one batch of rows");
    assert_eq!(refused.code, ALREADY_EXISTS, "{refused}");

    // A creation's first cells meet it too.
    let refused = kernel
        .execute(
            0,
            &subject(),
            &Command::CreateNode {
                name: Some(key("d")),
                graph: key("pm"),
                node_type: key("task"),
                parent: Some(first),
                attrs: vec![
                    (key("title"), text("d")),
                    (key("guardian"), Value::NodeRef(first)),
                    (key("code"), text("x")),
                ],
            },
        )
        .expect_err("a creation's first cell");
    assert_eq!(refused.code, ALREADY_EXISTS, "{refused}");

    // Nothing of the refusals is in the state.
    assert_eq!(kernel.state().arrays().len(), 5, "no node was made");
    kernel.close().expect("close");
}

/// SGT-3.10: `none` clears a `node_ref` that is not required — no cell is
/// left and the node reads none; on a required one and on another type it
/// is `SCHEMA`, naming the rule; the cleared cell can be written again.
#[test]
fn none_clears_a_reference_and_is_refused_by_the_rule() {
    let (dir, mut kernel) = lab("none");
    let first = root(&mut kernel, "first");
    let a = task(&mut kernel, first, "a");
    set(&mut kernel, a, "owner", Value::NodeRef(first)).expect("the owner");
    assert!(
        scalars(&mut kernel, a)
            .iter()
            .any(|(k, v)| k.as_str() == "owner" && *v == Value::NodeRef(first)),
        "the owner reads"
    );
    clear(&mut kernel, a, "owner").expect("cleared");
    assert!(
        scalars(&mut kernel, a)
            .iter()
            .all(|(k, _)| k.as_str() != "owner"),
        "no cell is left: the node reads none"
    );
    set(&mut kernel, a, "owner", Value::NodeRef(first)).expect("written again");

    // A required reference is never absent.
    let lsn = kernel.last_lsn();
    let refused = clear(&mut kernel, a, "guardian").expect_err("required");
    assert_eq!(refused.code, SCHEMA, "{refused}");
    assert!(refused.hint.contains("required"), "{refused}");
    // `none` clears a reference alone.
    let refused = clear(&mut kernel, a, "title").expect_err("a string");
    assert_eq!(refused.code, SCHEMA, "{refused}");
    assert!(refused.hint.contains("`node_ref`"), "{refused}");
    let refused = clear(&mut kernel, a, "log").expect_err("a vector");
    assert_eq!(refused.code, SCHEMA, "{refused}");
    assert_eq!(kernel.last_lsn(), lsn, "nothing is journaled");

    // Replay and a checkpoint keep the cleared cell cleared.
    set(&mut kernel, a, "owner", Value::NodeRef(first)).expect("the owner again");
    clear(&mut kernel, a, "owner").expect("cleared again");
    kernel.checkpoint().expect("checkpoint");
    let live = common::digest(kernel.state());
    kernel.close().expect("close");
    let (mut reopened, _) = Kernel::open(&dir, options()).expect("reopen");
    assert_eq!(common::digest(reopened.state()), live, "one state");
    assert!(
        scalars(&mut reopened, a)
            .iter()
            .all(|(k, _)| k.as_str() != "owner"),
        "the cleared cell stays cleared"
    );
    set(&mut reopened, a, "owner", Value::NodeRef(first)).expect("written after the reopen");
    reopened.close().expect("close");
}

/// SGT-3.9: a node that other nodes reference is not deleted — with or
/// without cascade —, the holders counted and named with the command that
/// clears the first; cleared, the delete goes through.
#[test]
fn a_node_that_others_reference_is_not_deleted_until_the_references_are_cleared() {
    let (_dir, mut kernel) = lab("holders");
    let target = root(&mut kernel, "target");
    let holders: Vec<NodeRef> = (1..=7)
        .map(|i| root(&mut kernel, &format!("p{i}")))
        .collect();
    for holder in &holders {
        set(&mut kernel, *holder, "owner", Value::NodeRef(target)).expect("the owner");
    }
    let before = common::digest(kernel.state());
    for cascade in [false, true] {
        let refused = kernel
            .execute(
                0,
                &subject(),
                &Command::DeleteNode {
                    node: target,
                    cascade,
                },
            )
            .expect_err("referenced");
        assert_eq!(refused.code, HAS_DEPENDENTS, "{refused}");
        assert!(
            refused.hint.contains("referenced by 7 nodes"),
            "the count is in the hint: {refused}"
        );
        assert!(
            refused.detail.contains(r#""count":7"#) && refused.detail.contains(r#""attr":"owner""#),
            "the detail counts and names the attribute: {refused}"
        );
        for holder in holders.iter().take(5) {
            assert!(
                refused.detail.contains(&holder.text())
                    && refused
                        .detail
                        .contains(&format!("/pm/{}", holder_name(&kernel, *holder))),
                "the five shown name the holder by its reference and its path: {refused}"
            );
        }
        assert!(
            !refused.detail.contains(&holders[5].text()),
            "at most five are shown: {refused}"
        );
        assert!(
            refused
                .detail
                .contains(r#""clear":"set node /pm/p1 owner none""#),
            "the command that clears the first: {refused}"
        );
    }
    assert_eq!(common::digest(kernel.state()), before, "nothing is deleted");
    assert!(alive(&kernel, target), "the target is there");

    for holder in holders.iter().take(6) {
        clear(&mut kernel, *holder, "owner").expect("cleared");
    }
    let refused = kernel
        .execute(
            0,
            &subject(),
            &Command::DeleteNode {
                node: target,
                cascade: false,
            },
        )
        .expect_err("one holder is left");
    assert!(
        refused.hint.contains("referenced by 1 nodes") && refused.detail.contains(r#""count":1"#),
        "the one left: {refused}"
    );
    clear(&mut kernel, holders[6], "owner").expect("cleared");
    kernel
        .execute(
            0,
            &subject(),
            &Command::DeleteNode {
                node: target,
                cascade: false,
            },
        )
        .expect("deleted at last");
    assert!(!alive(&kernel, target), "the target is gone");
    kernel.close().expect("close");
}

fn holder_name(kernel: &Kernel, holder: NodeRef) -> String {
    kernel.name_of(&holder).expect("a name").to_string()
}

/// SGT-7.5, SGT-16.6: to declare `unique` on an attribute whose live cells
/// hold a value twice is refused, naming how many stand — the plan and the
/// commit agree, nothing is deleted; with no duplicate it is accepted, and
/// any scope back to `none` is free.
#[test]
fn the_tightening_names_the_duplicates_and_agrees_with_the_plan() {
    let (dir, mut kernel) = lab("tightening");
    let first = root(&mut kernel, "first");
    let a = task(&mut kernel, first, "a");
    let b = task(&mut kernel, first, "b");
    set(&mut kernel, a, "title", text("same")).expect("a title");
    set(&mut kernel, b, "title", text("same")).expect("the same title");
    let tighten = vec![SchemaOp::AlterAttributeUnique {
        attr_key: key("title"),
        unique: UniqueScope::Parent,
    }];
    let planned = kernel.schema_plan(&tighten);
    assert_eq!(planned.len(), 1, "{planned:?}");
    assert!(!planned[0].accepted, "the plan refuses: {:?}", planned[0]);
    let refusal = planned[0].r13.as_ref().expect("the rule is named");
    assert_eq!(refusal.rule, "UNIQUE_DUPLICATES", "{refusal}");
    assert!(
        refusal.path.contains(r#""duplicates":1"#) && refusal.path.contains(r#""attr":"title""#),
        "the entry says how many stand: {refusal}"
    );
    let epoch = kernel.last_lsn();
    let refused = kernel
        .execute_slots(
            0,
            &subject(),
            &Command::SchemaTxn {
                ops: tighten.clone(),
            },
        )
        .expect_err("the commit refuses");
    assert_eq!(refused.code, SCHEMA, "{refused}");
    assert!(
        refused.detail.contains(r#""duplicates":1"#)
            && refused.detail.contains(r#""attr":"title""#),
        "the commit says what the plan said: {refused}"
    );
    assert_eq!(kernel.last_lsn(), epoch, "nothing is journaled");
    assert!(
        scalars(&mut kernel, a)
            .iter()
            .any(|(k, v)| k.as_str() == "title" && *v == text("same")),
        "no cell is deleted"
    );

    // A scope the type takes alone: back to `none` is free, and so is a
    // tightening with no duplicate.
    kernel
        .execute_slots(
            0,
            &subject(),
            &Command::SchemaTxn {
                ops: vec![SchemaOp::AlterAttributeUnique {
                    attr_key: key("title"),
                    unique: UniqueScope::None,
                }],
            },
        )
        .expect("none is free");
    set(&mut kernel, b, "title", text("other")).expect("drained");
    kernel
        .execute_slots(0, &subject(), &Command::SchemaTxn { ops: tighten })
        .expect("tightened");
    let refused = set(&mut kernel, a, "title", text("other")).expect_err("unique now");
    assert_eq!(refused.code, ALREADY_EXISTS, "{refused}");

    // A scope the type does not take is the schema's word.
    let planned = kernel.schema_plan(&[SchemaOp::AlterAttributeUnique {
        attr_key: key("title"),
        unique: UniqueScope::SharedKey,
    }]);
    assert!(!planned[0].accepted, "{planned:?}");

    // The rule replays: reopened, the attribute is still `unique`.
    kernel.close().expect("close");
    let (reopened, _) = Kernel::open(&dir, options()).expect("reopen");
    assert_eq!(
        reopened.state().catalog().attributes[&key("title")].unique,
        UniqueScope::Parent
    );
    reopened.close().expect("close");
}

/// A vector of references is refused at the schema transaction: a reference
/// inside an append-only vector could not be cleared (SPEC-02 §12.68).
#[test]
fn a_vector_of_references_is_refused() {
    let (_dir, mut kernel) = lab("vector-of-refs");
    let refused = kernel
        .execute_slots(
            0,
            &subject(),
            &Command::SchemaTxn {
                ops: vec![attr(
                    "refs",
                    AttrType::Vector {
                        elem: ElemType::Scalar(ScalarType::NodeRef),
                    },
                    false,
                    UniqueScope::None,
                )],
            },
        )
        .expect_err("a vector of references");
    assert_eq!(refused.code, SCHEMA, "{refused}");
    assert!(refused.to_string().contains("refs"), "{refused}");
    kernel.close().expect("close");
}

/// A node moved under another parent meets that parent's group for the
/// values unique among its children (DEC-70 (5)).
#[test]
fn a_moved_node_meets_the_new_parents_unique_values() {
    let (_dir, mut kernel) = lab("move-unique");
    let first = root(&mut kernel, "first");
    let second = root(&mut kernel, "second");
    let a = task(&mut kernel, first, "a");
    let b = task(&mut kernel, second, "b");
    set(&mut kernel, a, "code", text("x")).expect("a code");
    set(&mut kernel, b, "code", text("y")).expect("another code");
    let a_slot = kernel.slot_of(&a).expect("a");
    let second_slot = kernel.slot_of(&second).expect("second");
    set(&mut kernel, b, "code", text("x")).expect("another parent's group holds it");
    let refused = kernel
        .execute_slots(
            0,
            &subject(),
            &Command::MoveNode {
                node: a_slot,
                parent: second_slot,
            },
        )
        .expect_err("the value is held under the new parent");
    assert_eq!(refused.code, ALREADY_EXISTS, "{refused}");
    assert!(refused.hint.contains("/pm/second/b"), "{refused}");
    set(&mut kernel, b, "code", text("z")).expect("drained");
    kernel
        .execute_slots(
            0,
            &subject(),
            &Command::MoveNode {
                node: a_slot,
                parent: second_slot,
            },
        )
        .expect("moved");
    kernel.close().expect("close");
}

#[test]
fn the_plan_of_a_clean_tightening_is_accepted() {
    let (_dir, kernel) = lab("clean-plan");
    let planned = kernel.schema_plan(&[SchemaOp::AlterAttributeUnique {
        attr_key: key("title"),
        unique: UniqueScope::Parent,
    }]);
    assert!(planned[0].accepted, "{:?}", planned[0]);
    kernel.close().expect("close");
}

/// A cleared cell is absent from a snapshot and the other cells stay
/// (SPEC-03 §9.17 (d)): the clear removes one cell, not the attribute's.
#[test]
fn a_snapshot_after_a_clear_keeps_the_other_cells() {
    let (_dir, mut kernel) = lab("snapshot-after-clear");
    let target = root(&mut kernel, "target");
    let p1 = root(&mut kernel, "p1");
    let p2 = root(&mut kernel, "p2");
    set(&mut kernel, p1, "owner", Value::NodeRef(target)).expect("the owner");
    set(&mut kernel, p2, "owner", Value::NodeRef(target)).expect("the owner");
    let scalars = |kernel: &mut Kernel| -> usize {
        match kernel
            .read_as(
                7,
                &subject(),
                &Read::<icelatte_core::ids::NodeId>::Snapshot {
                    graph: None,
                    subtree: None,
                    at_epoch: None,
                },
            )
            .expect("the snapshot reads")
        {
            ReadReply::Snapshot(view) => view.scalars.len(),
            other => panic!("SNAPSHOT answers a view, got {other:?}"),
        }
    };
    // Three titles and two owners.
    assert_eq!(scalars(&mut kernel), 5);
    clear(&mut kernel, p1, "owner").expect("cleared");
    assert_eq!(scalars(&mut kernel), 4, "the cleared cell alone is gone");
    kernel.close().expect("close");
}

/// A cleared cell is absent from a column read (SPEC-03 §9.17 (d)): from
/// the staging tail before a checkpoint, and from a part after one — where
/// the cell still lies, under a tombstone until the next checkpoint writes
/// the column without it.
#[test]
fn a_cleared_cell_is_absent_from_a_column_read_before_and_after_a_checkpoint() {
    use icelatte_tx::{Budget, CursorFilter, Selector};
    type ReadOfSlots = icelatte_tx::Read<icelatte_core::ids::NodeId>;
    let (dir, mut kernel) = lab("clear-column");
    let first = root(&mut kernel, "first");
    let a = task(&mut kernel, first, "a");
    let b = task(&mut kernel, first, "b");
    set(&mut kernel, a, "owner", Value::NodeRef(first)).expect("the owner");
    set(&mut kernel, b, "owner", Value::NodeRef(first)).expect("the owner");
    // The nodes a column read of `owner` lists, to the cursor's end.
    let column = |kernel: &mut Kernel| -> Vec<icelatte_core::ids::NodeId> {
        let mut read = |read: &ReadOfSlots| kernel.read_slots(0, read).expect("the read succeeds");
        let ReadReply::Cursor(cursor) = read(&ReadOfSlots::CursorOpen {
            attr: key("owner"),
            selector: Selector::All,
            filter: CursorFilter::default(),
            kernel: None,
        }) else {
            panic!("CURSOR_OPEN answers a cursor")
        };
        let mut nodes = Vec::new();
        loop {
            match read(&ReadOfSlots::CursorFetch {
                cursor,
                budget: Budget {
                    rows: 1,
                    bytes: usize::MAX,
                },
            }) {
                ReadReply::Batch(batch) => {
                    nodes.extend(
                        batch
                            .rows
                            .iter()
                            .map(|row| icelatte_core::ids::NodeId(row.node)),
                    );
                    if !batch.remaining {
                        break;
                    }
                }
                other => panic!("CURSOR_FETCH answers a batch, got {other:?}"),
            }
        }
        read(&ReadOfSlots::CursorClose { cursor });
        nodes
    };
    let slot = |kernel: &Kernel, node: NodeRef| kernel.slot_of(&node).expect("the node");
    assert_eq!(column(&mut kernel).len(), 2, "two cells");

    // Before a checkpoint: the staging tail carries the clear.
    clear(&mut kernel, a, "owner").expect("cleared");
    assert_eq!(
        column(&mut kernel),
        vec![slot(&kernel, b)],
        "from the staging tail"
    );

    // After a checkpoint the cells lie in the part. Written again and
    // cleared again, the part's cell is suppressed by a tombstone until the
    // next checkpoint writes the column without it.
    set(&mut kernel, a, "owner", Value::NodeRef(first)).expect("written again");
    assert_eq!(
        column(&mut kernel).len(),
        2,
        "the part's cells and the staged one"
    );
    kernel.checkpoint().expect("checkpoint");
    assert_eq!(column(&mut kernel).len(), 2, "the part's cells");
    clear(&mut kernel, a, "owner").expect("cleared again");
    assert_eq!(
        column(&mut kernel),
        vec![slot(&kernel, b)],
        "a tombstone over the part's cell"
    );
    kernel.close().expect("close");

    // Replayed: the same column.
    let mut reopened = common::reopen(&dir);
    assert_eq!(
        column(&mut reopened),
        vec![slot(&reopened, b)],
        "replay keeps it cleared"
    );
    reopened.checkpoint().expect("checkpoint");
    assert_eq!(
        column(&mut reopened),
        vec![slot(&reopened, b)],
        "and the next checkpoint writes the column without it"
    );
    reopened.close().expect("close");
}
