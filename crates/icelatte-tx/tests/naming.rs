//! T-430.25 — the name, the alias, the path and the session context
//! (SPEC-01 §19 DEC-70 (2)–(4); SPEC-02 §12.65–§12.66).
//!
//! A node is named in its group and renamed without a stored value changing;
//! an alias names one node and moves; a path is derived; one function
//! resolves an address in the session's context before any check; the views
//! are rebuilt from the journal to the same answers.

mod common;

use common::{key, named, options, subject, test_dir};
use icelatte_core::ids::NodeId;
use icelatte_core::value::Value;
use icelatte_schema::entities::{Grant, GrantTarget, Role, Scope};
use icelatte_schema::txn::SchemaOp;
use icelatte_tx::kernel::Address;
use icelatte_tx::{Kernel, KernelError, ReadReply, Reply};

/// Every command here names its nodes by addresses as they are written.
type Command = icelatte_tx::Command<Address>;
use icelatte_validate::RequiredScope as S;
use std::path::Path;

fn roles() -> Vec<SchemaOp> {
    vec![SchemaOp::CreateRole(Role {
        key: key("reader"),
        scopes: vec![Scope::ReadSubtree],
    })]
}

fn open(name: &str) -> (icelatte_tests::scratch::Scratch, Kernel) {
    let dir = test_dir(name);
    let mut kernel = Kernel::create(&dir, 1, options()).expect("create database");
    let mut ops = common::schema_ops();
    ops.extend(roles());
    kernel
        .execute_addressed(0, &subject(), &Command::SchemaTxn { ops })
        .expect("schema");
    (dir, kernel)
}

/// A node named `name`, under `parent`, addressed as written.
fn make(
    kernel: &mut Kernel,
    name: &str,
    node_type: &str,
    parent: Option<&str>,
) -> Result<icelatte_core::ids::NodeRef, KernelError> {
    let made = kernel.execute_addressed(
        0,
        &subject(),
        &Command::CreateNode {
            graph: key("pm"),
            node_type: key(node_type),
            parent: parent.map(|p| Address(p.to_string())),
            reference: None,
            name: Some(key(name)),
            attrs: vec![],
        },
    );
    match made {
        Ok(Reply::Created(node)) => Ok(node),
        Ok(other) => panic!("a creation answers Created, got {other:?}"),
        Err(e) => Err(e),
    }
}

fn run(kernel: &mut Kernel, command: Command) -> Result<Reply, KernelError> {
    kernel.execute_addressed(0, &subject(), &command)
}

fn slot(kernel: &Kernel, address: &str) -> Result<NodeId, KernelError> {
    kernel.resolve_address(0, &subject(), address)
}

/// The name of a node is unique in its group — among siblings, or for a
/// root among the roots of its graph —, never a reserved word, and taken
/// by the kernel when the creator gives none (SPEC-01 §19 DEC-70 (2)).
#[test]
fn a_name_is_unique_in_its_group_and_never_a_reserved_word() {
    let (_dir, mut kernel) = open("naming-name");
    let release = make(&mut kernel, "release", "project", None).expect("a root");
    assert_eq!(kernel.name_of(&release).expect("a name"), "release");

    let held = make(&mut kernel, "release", "project", None).expect_err("a root's name is taken");
    assert_eq!(held.code, icelatte_tx::codes::ALREADY_EXISTS, "{held}");
    assert!(
        held.hint.contains(&release.text()) && held.hint.contains("`release`"),
        "the refusal names the holder and the name: {held}"
    );

    // A child's name is unique among the children of one parent: the same
    // name under another parent is another node's to take.
    make(&mut kernel, "docs", "task", Some(&release.text())).expect("a child");
    let other = make(&mut kernel, "other", "project", None).expect("another root");
    let same = make(&mut kernel, "docs", "task", Some(&other.text()));
    assert!(same.is_ok(), "the same name under another parent: {same:?}");
    let twice =
        make(&mut kernel, "docs", "task", Some(&release.text())).expect_err("a sibling's name");
    assert_eq!(twice.code, icelatte_tx::codes::ALREADY_EXISTS, "{twice}");

    let reserved = make(&mut kernel, "under", "project", None).expect_err("a reserved word");
    assert_eq!(reserved.code, icelatte_tx::codes::INVALID_KEY, "{reserved}");
    assert!(reserved.detail.contains("under"), "{reserved}");

    // No name given: `n` and the reference's 32 digits.
    let unnamed = match run(
        &mut kernel,
        Command::CreateNode {
            graph: key("pm"),
            node_type: key("project"),
            parent: None,
            reference: None,
            name: None,
            attrs: vec![],
        },
    )
    .expect("a nameless creation")
    {
        Reply::Created(node) => node,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        kernel.name_of(&unnamed).expect("a name"),
        format!("n{}", unnamed.text().replace('-', ""))
    );
    kernel.close().expect("close");
}

/// `RENAME_NODE` re-addresses the subtree and changes no stored value: a
/// grant and a `node_ref` cell name the same reference before and after,
/// and no event comes of it (SPEC-02 §12.65).
#[test]
fn a_rename_re_addresses_the_subtree_and_no_stored_value_changes() {
    let (dir, mut kernel) = open("naming-rename");
    let release = make(&mut kernel, "release", "project", None).expect("a root");
    let docs = make(&mut kernel, "docs", "task", Some(&release.text())).expect("a child");
    let draft = make(&mut kernel, "draft", "subtask", Some(&docs.text())).expect("a grandchild");
    assert_eq!(kernel.path_of(&docs).expect("a path"), "/pm/release/docs");

    // A grant on the child, and the root's reference to it.
    run(
        &mut kernel,
        Command::Grant {
            grant: Grant {
                role: key("reader"),
                subject: "bob".into(),
                target: GrantTarget::Node(docs),
            },
        },
    )
    .expect("the grant");
    run(
        &mut kernel,
        Command::AttrSet {
            node: Address(release.text()),
            attr: key("owner"),
            value: Value::NodeRef(docs),
        },
    )
    .expect("the reference");

    let before = kernel.last_lsn();
    let renamed = run(
        &mut kernel,
        Command::RenameNode {
            node: Address(docs.text()),
            name: key("manual"),
        },
    )
    .expect("the rename");
    assert_eq!(
        kernel.last_lsn(),
        before + 3,
        "one unit: BEGIN, RENAME_NODE, COMMIT"
    );
    match renamed {
        Reply::Addressed { node, path } => {
            assert_eq!(node, docs);
            assert_eq!(path, "/pm/release/manual");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(kernel.path_of(&docs).expect("a path"), "/pm/release/manual");
    assert_eq!(
        kernel.path_of(&draft).expect("a path"),
        "/pm/release/manual/draft",
        "the subtree is re-addressed"
    );
    assert_eq!(
        kernel.path_of(&release).expect("a path"),
        "/pm/release",
        "the parent's is not"
    );

    // No stored value changed: the grant and the cell name the reference.
    let grant = kernel
        .state()
        .schema
        .catalog
        .grants
        .iter()
        .find(|g| g.subject == "bob")
        .expect("the grant stands");
    assert_eq!(grant.target, GrantTarget::Node(docs));
    let read = kernel
        .read_addressed(
            0,
            &subject(),
            &icelatte_tx::Read::NodeRead {
                node: Address(release.text()),
            },
        )
        .expect("the root");
    let ReadReply::Node(view) = read else {
        panic!("NODE_READ answers a node")
    };
    let owner = view
        .scalars
        .iter()
        .find(|(k, _)| k.as_str() == "owner")
        .map(|(_, v)| v.clone())
        .expect("the cell");
    assert_eq!(owner, Value::NodeRef(docs));

    // No event comes of the address book.
    let events = kernel.watch_events_since(before, usize::MAX);
    assert!(
        events.iter().all(|e| e.lsn <= before),
        "a rename raises no event: {events:?}"
    );
    kernel.checkpoint().expect("checkpoint");
    let live = common::digest(kernel.state());
    kernel.close().expect("close");

    // The views rebuild from the journal to the same answers.
    let (back, _) = Kernel::open(&dir, options()).expect("reopen");
    assert_eq!(back.path_of(&docs).expect("a path"), "/pm/release/manual");
    assert_eq!(back.name_of(&draft).expect("a name"), "draft");
    assert_eq!(common::digest(back.state()), live);
    back.close().expect("close");
}

/// `MOVE_NODE` puts the node, with everything below it, under another
/// parent — checked as a creation under that parent is, and for a parent
/// that is the node or lies below it (SPEC-02 §12.65).
#[test]
fn a_move_puts_the_subtree_under_another_parent() {
    let (_dir, mut kernel) = open("naming-move");
    let release = make(&mut kernel, "release", "project", None).expect("a root");
    let docs = make(&mut kernel, "docs", "task", Some(&release.text())).expect("a child");
    let draft = make(&mut kernel, "draft", "subtask", Some(&docs.text())).expect("a grandchild");
    let other = make(&mut kernel, "other", "project", None).expect("another root");
    let guides = make(&mut kernel, "guides", "task", Some(&other.text())).expect("a child there");

    let moved = run(
        &mut kernel,
        Command::MoveNode {
            node: Address(docs.text()),
            parent: Address(other.text()),
        },
    )
    .expect("the move");
    assert_eq!(
        moved,
        Reply::Addressed {
            node: docs,
            path: "/pm/other/docs".into()
        }
    );
    assert_eq!(
        kernel.path_of(&draft).expect("a path"),
        "/pm/other/docs/draft"
    );
    // A name the new parent's child holds: refused, the holder named.
    run(
        &mut kernel,
        Command::MoveNode {
            node: Address(docs.text()),
            parent: Address(release.text()),
        },
    )
    .expect("back under the first parent");
    make(&mut kernel, "docs", "task", Some(&other.text())).expect("a `docs` there");
    let taken = run(
        &mut kernel,
        Command::MoveNode {
            node: Address(docs.text()),
            parent: Address(other.text()),
        },
    )
    .expect_err("the name is taken under that parent");
    assert_eq!(taken.code, icelatte_tx::codes::ALREADY_EXISTS, "{taken}");

    // A parent that is the node itself, or below it.
    for (node, parent) in [(docs.text(), docs.text()), (docs.text(), draft.text())] {
        let refused = run(
            &mut kernel,
            Command::MoveNode {
                node: Address(node),
                parent: Address(parent),
            },
        )
        .expect_err("a cycle");
        assert_eq!(refused.code, icelatte_tx::codes::CYCLE, "{refused}");
    }
    // A parent below the node is a cycle, whoever moves: the root cannot
    // go under its own child.
    let below = run(
        &mut kernel,
        Command::MoveNode {
            node: Address(release.text()),
            parent: Address(docs.text()),
        },
    )
    .expect_err("a parent below the node");
    assert_eq!(below.code, icelatte_tx::codes::CYCLE, "{below}");
    // Checked as a creation is: a project does not go under a task.
    let contained = run(
        &mut kernel,
        Command::MoveNode {
            node: Address(release.text()),
            parent: Address(guides.text()),
        },
    )
    .expect_err("containment");
    assert_eq!(
        contained.code,
        icelatte_tx::codes::CONTAINMENT,
        "{contained}"
    );
    kernel.close().expect("close");
}

/// An alias names exactly one node, is set and moved by `SET_ALIAS`, and
/// removed without a node; a node holds at most one (SPEC-01 §19 DEC-70 (3)).
#[test]
fn an_alias_names_one_node_and_moves() {
    let (dir, mut kernel) = open("naming-alias");
    let release = make(&mut kernel, "release", "project", None).expect("a root");
    let docs = make(&mut kernel, "docs", "task", Some(&release.text())).expect("a child");
    let set = |kernel: &mut Kernel, alias: &str, node: Option<&icelatte_core::ids::NodeRef>| {
        run(
            kernel,
            Command::SetAlias {
                alias: key(alias),
                node: node.map(|n| Address(n.text())),
            },
        )
    };
    set(&mut kernel, "backlog", Some(&docs)).expect("set");
    assert_eq!(kernel.alias_of(&docs), Some("backlog"));
    assert_eq!(kernel.state().node_of_alias("backlog"), Some(docs));
    assert_eq!(
        slot(&kernel, "@backlog").expect("the alias resolves"),
        slot(&kernel, &docs.text()).expect("the reference")
    );

    // A node holds at most one alias.
    let twice = set(&mut kernel, "pending", Some(&docs)).expect_err("one alias a node");
    assert_eq!(twice.code, icelatte_tx::codes::ALREADY_EXISTS, "{twice}");
    assert!(
        twice.hint.contains("backlog") && twice.hint.contains(&docs.text()),
        "{twice}"
    );

    // Moved: the alias names the other node, and the first one no longer.
    let moved = set(&mut kernel, "backlog", Some(&release)).expect("moved");
    assert_eq!(moved, Reply::Ok);
    assert_eq!(kernel.alias_of(&release), Some("backlog"));
    assert_eq!(kernel.alias_of(&docs), None);

    let none = set(&mut kernel, "backlog", None).expect("removed");
    assert_eq!(none, Reply::Ok);
    assert_eq!(kernel.state().node_of_alias("backlog"), None);
    let missing = set(&mut kernel, "backlog", None).expect_err("nothing to remove");
    assert_eq!(missing.code, icelatte_tx::codes::NOT_FOUND, "{missing}");
    let refused = slot(&kernel, "@backlog").expect_err("the alias names no node");
    assert_eq!(refused.code, icelatte_tx::codes::NOT_FOUND, "{refused}");

    // Rebuilt from the journal.
    set(&mut kernel, "kept", Some(&docs)).expect("set again");
    kernel.close().expect("close");
    let (back, _) = Kernel::open(&dir, options()).expect("reopen");
    assert_eq!(
        back.alias_of(&docs),
        Some("kept"),
        "the alias is in the journal"
    );
    back.close().expect("close");
}

/// A grant on `@alias` stores the reference; moving the alias moves no
/// right (SPEC-01 §19 DEC-70 (3); ACCESS-CONTROL §5.4).
#[test]
fn a_grant_on_an_alias_stores_the_reference_and_moving_the_alias_moves_no_right() {
    let (_dir, mut kernel) = open("naming-grant");
    let release = make(&mut kernel, "release", "project", None).expect("a root");
    let docs = make(&mut kernel, "docs", "task", Some(&release.text())).expect("a child");
    run(
        &mut kernel,
        Command::SetAlias {
            alias: key("backlog"),
            node: Some(Address(docs.text())),
        },
    )
    .expect("set");
    let aliased = kernel
        .state()
        .node_of_alias("backlog")
        .expect("the alias names a node");
    run(
        &mut kernel,
        Command::Grant {
            grant: Grant {
                role: key("reader"),
                subject: "bob".into(),
                target: GrantTarget::Node(aliased),
            },
        },
    )
    .expect("the grant on the alias");
    let bob = icelatte_tx::Subject::scoped("bob", vec![S::ReadSubtree]);
    assert!(
        kernel.resolve_address(0, &bob, "@backlog").is_ok(),
        "bob reads the node the alias names"
    );
    // The alias moves to the root: bob's right stays with the child.
    run(
        &mut kernel,
        Command::SetAlias {
            alias: key("backlog"),
            node: Some(Address(release.text())),
        },
    )
    .expect("moved");
    assert!(
        kernel.resolve_address(0, &bob, &docs.text()).is_ok(),
        "the right did not move: bob still reads the child"
    );
    let refused = kernel
        .resolve_address(0, &bob, "@backlog")
        .expect_err("the alias names the root now");
    assert_eq!(refused.code, icelatte_tx::codes::FORBIDDEN, "{refused}");
    assert!(
        refused.hint.contains(&release.text())
            && refused.hint.contains("/pm/release")
            && refused.hint.contains("@backlog"),
        "by name — the reference, the path and the alias: {refused}"
    );
    kernel.close().expect("close");
}

/// One function resolves an address (SPEC-02 §12.66): by the first
/// character, then by shape; a relative path against the session's base.
#[test]
fn an_address_resolves_by_its_first_character_and_shape() {
    let (_dir, mut kernel) = open("naming-address");
    let release = make(&mut kernel, "release", "project", None).expect("a root");
    let docs = make(&mut kernel, "docs", "task", Some(&release.text())).expect("a child");
    let draft = make(&mut kernel, "draft", "subtask", Some(&docs.text())).expect("a grandchild");
    let at = |kernel: &Kernel, address: &str| slot(kernel, address).map(|s| named(kernel, s));

    assert_eq!(at(&kernel, &docs.text()).expect("a reference"), docs.text());
    assert_eq!(
        at(&kernel, "@docs").expect_err("no such alias").code,
        icelatte_tx::codes::NOT_FOUND
    );
    run(
        &mut kernel,
        Command::SetAlias {
            alias: key("backlog"),
            node: Some(Address(docs.text())),
        },
    )
    .expect("set");
    assert_eq!(at(&kernel, "@backlog").expect("an alias"), docs.text());
    assert_eq!(
        at(&kernel, "/pm/release/docs").expect("an absolute path"),
        docs.text()
    );
    assert_eq!(
        at(&kernel, "/pm/release/docs/draft").expect("deeper"),
        draft.text()
    );
    assert_eq!(
        at(&kernel, "/pm").expect_err("a graph is no node").code,
        icelatte_tx::codes::NOT_FOUND
    );
    assert_eq!(
        at(&kernel, "/").expect_err("the root is no node").code,
        icelatte_tx::codes::NOT_FOUND
    );
    assert_eq!(
        at(&kernel, "/pm/release/none")
            .expect_err("no child of that name")
            .code,
        icelatte_tx::codes::NOT_FOUND
    );
    let not_found = at(&kernel, "/pm/release/none").expect_err("again");
    assert!(not_found.hint.contains("`/pm/release/none`"), "{not_found}");
    // A bare relative path begins with a graph's key: one that is a key
    // and no graph is `NOT_FOUND`; a base that names a node takes a name.
    assert_eq!(
        at(&kernel, "no/graph")
            .expect_err("a graph that is not")
            .code,
        icelatte_tx::codes::NOT_FOUND
    );
    assert_eq!(
        at(&kernel, "release")
            .expect_err("a name where a graph's key is looked for")
            .code,
        icelatte_tx::codes::NOT_FOUND
    );

    // Not the grammar's.
    for bad in ["@not a key", "/pm//docs", "pm/re-lease", ""] {
        let refused = at(&kernel, bad).expect_err("not an address");
        assert_eq!(
            refused.code,
            icelatte_tx::codes::INVALID_KEY,
            "{bad}: {refused}"
        );
    }

    // A relative path, against the base: the Database's root when none was
    // set — a relative address there begins with a graph's key.
    assert_eq!(
        at(&kernel, "pm/release/docs").expect("from the Database's root"),
        docs.text()
    );
    assert_eq!(
        at(&kernel, "./pm/release").expect("a dot at the Database's root"),
        release.text()
    );
    assert_eq!(
        kernel
            .context(0, Some(&key("root")), Some(&docs.text()))
            .expect("the base is set"),
        vec![("root".to_string(), docs.text())]
    );
    assert_eq!(at(&kernel, ".").expect("the base"), docs.text());
    assert_eq!(at(&kernel, "./draft").expect("down"), draft.text());
    assert_eq!(at(&kernel, "..").expect("up"), release.text());
    assert_eq!(
        at(&kernel, "../docs/draft").expect("up and down"),
        draft.text()
    );
    assert_eq!(
        at(&kernel, "draft").expect("a bare name against the base"),
        draft.text()
    );
    // Above a root `..` stays at that root; above the Database's root it
    // stays there.
    kernel
        .context(0, Some(&key("root")), Some("/pm/release"))
        .expect("the base is a root");
    assert_eq!(at(&kernel, "..").expect("above a root"), release.text());
    assert_eq!(at(&kernel, ".").expect("the root"), release.text());

    // The context is read by `context` alone, key by key.
    assert_eq!(
        kernel
            .context(0, Some(&key("root")), None)
            .expect("one entry"),
        vec![("root".to_string(), "/pm/release".to_string())]
    );
    assert_eq!(
        kernel.context(0, None, None).expect("the whole context"),
        vec![("root".to_string(), "/pm/release".to_string())]
    );
    let unset = kernel
        .context(0, Some(&key("base")), None)
        .expect_err("never set");
    assert_eq!(unset.code, icelatte_tx::codes::NOT_FOUND, "{unset}");
    assert!(unset.hint.contains("`base`"), "{unset}");
    let reserved = kernel
        .context(0, Some(&key("under")), Some("x"))
        .expect_err("a reserved key");
    assert_eq!(reserved.code, icelatte_tx::codes::INVALID_KEY, "{reserved}");
    let gone = kernel
        .context(0, Some(&key("root")), Some("/pm/none"))
        .expect_err("a base that does not resolve");
    assert_eq!(gone.code, icelatte_tx::codes::NOT_FOUND, "{gone}");

    // A base whose node is deleted afterwards takes the base back to the
    // Database's root.
    kernel
        .context(0, Some(&key("root")), Some(&docs.text()))
        .expect("the base is the child");
    run(
        &mut kernel,
        Command::DeleteNode {
            node: Address(draft.text()),
            cascade: false,
        },
    )
    .expect("the grandchild goes");
    run(
        &mut kernel,
        Command::DeleteNode {
            node: Address(docs.text()),
            cascade: false,
        },
    )
    .expect("the base goes");
    assert_eq!(
        at(&kernel, "pm/release").expect("a relative path from the Database's root again"),
        release.text()
    );
    kernel.close().expect("close");
}

/// The context belongs to the session: another session's is its own, a
/// reattached one keeps it, and nothing of it is journaled — a script that
/// sets it means the same when replayed (SPEC-02 §12.66).
#[test]
fn the_context_is_the_session_s_own_and_is_journaled_never() {
    let (_dir, mut kernel) = open("naming-context");
    let release = make(&mut kernel, "release", "project", None).expect("a root");
    let docs = make(&mut kernel, "docs", "task", Some(&release.text())).expect("a child");
    let before = kernel.last_lsn();
    kernel
        .context(7, Some(&key("root")), Some(&docs.text()))
        .expect("session 7 sets its base");
    kernel
        .context(7, Some(&key("view")), Some("mine"))
        .expect("and a value");
    assert_eq!(
        kernel.last_lsn(),
        before,
        "nothing of the context is journaled"
    );
    assert!(
        kernel.context_of(8).entries().is_empty(),
        "another session's context is its own"
    );
    assert_eq!(
        kernel.context_of(7).entries(),
        vec![
            ("root".to_string(), docs.text()),
            ("view".to_string(), "mine".to_string())
        ],
        "in key order"
    );
    // A living base stands through a committed unit — with the entry that
    // set it.
    kernel
        .context(0, Some(&key("root")), Some(&docs.text()))
        .expect("the base");
    run(
        &mut kernel,
        Command::AttrSet {
            node: Address(release.text()),
            attr: key("title"),
            value: Value::str("t").expect("a title"),
        },
    )
    .expect("a write under the base");
    assert_eq!(kernel.context_of(0).base(), Some(docs), "the base stands");
    assert!(
        kernel
            .context_of(0)
            .entries()
            .iter()
            .any(|(k, _)| k == "root"),
        "and the entry that set it"
    );
    // The base's node deleted: the base is the Database's root again, and
    // the entry goes with it.
    run(
        &mut kernel,
        Command::DeleteNode {
            node: Address(docs.text()),
            cascade: true,
        },
    )
    .expect("the base's node goes");
    assert_eq!(kernel.context_of(0).base(), None, "the base is gone");
    assert!(
        !kernel
            .context_of(0)
            .entries()
            .iter()
            .any(|(k, _)| k == "root"),
        "and the entry that set it: {:?}",
        kernel.context_of(0).entries()
    );
    // The session ends: its context goes with it.
    kernel.forget_session(7);
    assert!(kernel.context_of(7).entries().is_empty());
    kernel.close().expect("close");
}

/// A deleted node's name is free again, and its alias names no node
/// (SPEC-01 §19 DEC-70 (2), (3)).
#[test]
fn a_deleted_node_frees_its_name_and_its_alias() {
    let (_dir, mut kernel) = open("naming-deleted");
    let release = make(&mut kernel, "release", "project", None).expect("a root");
    let docs = make(&mut kernel, "docs", "task", Some(&release.text())).expect("a child");
    run(
        &mut kernel,
        Command::SetAlias {
            alias: key("backlog"),
            node: Some(Address(docs.text())),
        },
    )
    .expect("set");
    run(
        &mut kernel,
        Command::DeleteNode {
            node: Address(docs.text()),
            cascade: false,
        },
    )
    .expect("deleted");
    assert_eq!(kernel.state().node_of_alias("backlog"), None);
    assert_eq!(
        slot(&kernel, "@backlog").expect_err("no node").code,
        icelatte_tx::codes::NOT_FOUND
    );
    let again = make(&mut kernel, "docs", "task", Some(&release.text())).expect("the name is free");
    assert_ne!(again, docs, "a reference is never given twice");
    kernel.close().expect("close");
}

/// The three records apply at replay as they applied live: the same
/// commands leave the same names, aliases and paths on a fresh copy, and a
/// reopened database answers what the live one did.
#[test]
fn the_views_rebuild_from_the_journal_to_the_same_answers() {
    type Answers = Vec<(String, String, Option<String>)>;
    let log = |dir: &Path| -> (
        Answers,
        String,
        icelatte_core::ids::NodeRef,
        icelatte_core::ids::NodeRef,
    ) {
        let mut kernel = Kernel::create(dir, 1, options()).expect("create database");
        let mut ops = common::schema_ops();
        ops.extend(roles());
        kernel
            .execute_addressed(0, &subject(), &Command::SchemaTxn { ops })
            .expect("schema");
        let release = make(&mut kernel, "release", "project", None).expect("a root");
        let docs = make(&mut kernel, "docs", "task", Some(&release.text())).expect("a child");
        run(
            &mut kernel,
            Command::SetAlias {
                alias: key("backlog"),
                node: Some(Address(docs.text())),
            },
        )
        .expect("set");
        run(
            &mut kernel,
            Command::RenameNode {
                node: Address("@backlog".into()),
                name: key("manual"),
            },
        )
        .expect("renamed through the alias");
        let answers = |kernel: &Kernel| -> Answers {
            [release, docs]
                .map(|r| {
                    (
                        kernel.name_of(&r).expect("a name"),
                        kernel.path_of(&r).expect("a path"),
                        kernel.alias_of(&r).map(str::to_string),
                    )
                })
                .to_vec()
        };
        let live = answers(&kernel);
        let digest = common::digest(kernel.state());
        kernel.close().expect("close");
        (live, digest, release, docs)
    };
    let a = test_dir("naming-journal-a");
    let b = test_dir("naming-journal-b");
    let (live, digest, release, docs) = log(&a);
    assert_eq!(
        log(&b),
        (live.clone(), digest.clone(), release, docs),
        "the same commands, the same answers"
    );
    assert_eq!(
        live,
        vec![
            ("release".to_string(), "/pm/release".to_string(), None),
            (
                "manual".to_string(),
                "/pm/release/manual".to_string(),
                Some("backlog".to_string())
            ),
        ]
    );
    // A reopened database answers what the live one did.
    let back = Kernel::open(&a, options()).expect("reopen").0;
    assert_eq!(
        (
            back.name_of(&docs).expect("a name"),
            back.path_of(&docs).expect("a path"),
            back.alias_of(&docs).map(str::to_string)
        ),
        (
            "manual".to_string(),
            "/pm/release/manual".to_string(),
            Some("backlog".to_string())
        )
    );
    assert_eq!(common::digest(back.state()), digest);
    back.close().expect("close");
}

/// `NODE_READ` answers the node's path, and `ALIAS_OF` its alias — or that
/// it has none —; a node that is not there is `NOT_FOUND`, a node the
/// subject may not read is `FORBIDDEN` by name, as every read's (DEC-74).
#[test]
fn a_node_s_path_and_alias_are_read_by_its_reference() {
    let (_dir, mut kernel) = open("naming-read");
    let release = make(&mut kernel, "release", "project", None).expect("a root");
    let docs = make(&mut kernel, "docs", "task", Some(&release.text())).expect("a child");
    run(
        &mut kernel,
        Command::SetAlias {
            alias: key("backlog"),
            node: Some(Address(release.text())),
        },
    )
    .expect("set");

    let read = |kernel: &mut Kernel, address: &str| -> Result<icelatte_tx::NodeView, KernelError> {
        match kernel.read_addressed(
            0,
            &subject(),
            &icelatte_tx::Read::NodeRead {
                node: Address(address.to_string()),
            },
        )? {
            ReadReply::Node(view) => Ok(view),
            other => panic!("NODE_READ answers a node, got {other:?}"),
        }
    };
    for (address, path) in [
        (docs.text(), "/pm/release/docs"),
        ("/pm/release/docs".to_string(), "/pm/release/docs"),
        ("./pm/release".to_string(), "/pm/release"),
        ("@backlog".to_string(), "/pm/release"),
    ] {
        assert_eq!(
            read(&mut kernel, &address).expect("the node").path,
            path,
            "{address}"
        );
    }
    // The name is the last segment of the path.
    let named = read(&mut kernel, &docs.text()).expect("the node");
    assert_eq!(
        named.path.rsplit('/').next(),
        Some(kernel.name_of(&docs).expect("a name").as_str())
    );

    let alias_of = |kernel: &mut Kernel, address: &str, who: &icelatte_tx::Subject| match kernel
        .read_addressed(
            0,
            who,
            &icelatte_tx::Read::AliasOf {
                node: Address(address.to_string()),
            },
        ) {
        Ok(ReadReply::Alias(alias)) => Ok(alias),
        Ok(other) => panic!("ALIAS_OF answers an alias, got {other:?}"),
        Err(e) => Err(e),
    };
    assert_eq!(
        alias_of(&mut kernel, "@backlog", &subject()).expect("the alias"),
        Some(key("backlog"))
    );
    assert_eq!(
        alias_of(&mut kernel, &docs.text(), &subject()).expect("no alias"),
        None
    );
    let missing = alias_of(&mut kernel, "@nope", &subject()).expect_err("no node");
    assert_eq!(missing.code, icelatte_tx::codes::NOT_FOUND, "{missing}");
    assert!(missing.hint.contains("`@nope`"), "{missing}");
    // A subject that may read the child only: the root's alias is refused by
    // name — the reference and the path of the node it names.
    run(
        &mut kernel,
        Command::Grant {
            grant: Grant {
                role: key("reader"),
                subject: "bob".into(),
                target: GrantTarget::Node(docs),
            },
        },
    )
    .expect("the grant");
    let bob = icelatte_tx::Subject::scoped("bob", vec![S::ReadSubtree]);
    assert_eq!(
        alias_of(&mut kernel, &docs.text(), &bob).expect("bob reads the child"),
        None
    );
    let refused =
        alias_of(&mut kernel, "@backlog", &bob).expect_err("the root is not bob's to read");
    assert_eq!(refused.code, icelatte_tx::codes::FORBIDDEN, "{refused}");
    assert!(
        refused.hint.contains(&release.text()) && refused.hint.contains("/pm/release"),
        "{refused}"
    );
    // By the reference alone the root is not bob's to read either.
    let refused = alias_of(&mut kernel, &release.text(), &bob).expect_err("not bob's node");
    assert_eq!(refused.code, icelatte_tx::codes::FORBIDDEN, "{refused}");
    // Every attempt is counted under its own read: three answered, the one
    // that named no node refused.
    let reads = kernel.metrics().reads;
    let alias_of_count = |outcome: fn(&icelatte_tx::OpCounters) -> u64| {
        reads
            .iter()
            .find(|(kind, _)| *kind == icelatte_tx::ReadKind::AliasOf)
            .map(|(_, counters)| outcome(counters))
            .expect("ALIAS_OF is counted")
    };
    assert_eq!(alias_of_count(|c| c.committed), 3, "{reads:?}");
    assert_eq!(alias_of_count(|c| c.refused), 1, "{reads:?}");
    kernel.close().expect("close");
}
