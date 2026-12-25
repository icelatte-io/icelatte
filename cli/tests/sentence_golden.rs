//! The sentence, pinned (SPEC-02 §12.67; `engineering/NODE-ADDRESSING.md`
//! §5; T-430.26). Every sentence of the table is parsed here and its parse
//! is the whole output — the verb and what each slot holds; a line that does
//! not parse is refused naming the slot. A change to the grammar is a
//! visible change here.

use icelatte_cli::sentence::{self, Next, Pair, Value};

fn line(text: &str) -> String {
    let words = icelatte_cli::syntax::split_line(1, text).expect("tokenizes");
    shown(&sentence::parse(&words))
}

fn shown(parsed: &Result<sentence::Line, sentence::Usage>) -> String {
    match parsed {
        Ok(line) => {
            let mut said = String::new();
            said.push_str(line.verb.id);
            for slot in line.verb.slots {
                if let Some(value) = line.slots.get(slot.name) {
                    said.push(' ');
                    said.push_str(slot.name);
                    said.push('=');
                    said.push_str(&shown_value(value));
                }
            }
            said
        }
        Err(usage) => format!("usage: {usage}"),
    }
}

fn shown_value(value: &Value) -> String {
    match value {
        Value::One(value) => value.clone(),
        Value::Flag => "given".to_string(),
        Value::List(values) => format!("[{}]", values.join(", ")),
        Value::Pair(a, b) => format!("({a}, {b})"),
        Value::Pairs(pairs) => format!(
            "Pairs([{}])",
            pairs
                .iter()
                .map(|pair| match pair {
                    Pair::Scalar(attr, value) => format!("{attr} {value}"),
                    Pair::Vector(attr, keys, values) => {
                        format!(
                            "{attr} for keys ({}) values ({})",
                            keys.join(", "),
                            values.join(", ")
                        )
                    }
                })
                .collect::<Vec<_>>()
                .join("; ")
        ),
        Value::Rows(rows) => format!(
            "Rows([{}])",
            rows.iter()
                .map(|row| {
                    format!(
                        "({}{}",
                        if row.skip == 0 {
                            String::new()
                        } else {
                            format!("{}, ", row.skip)
                        },
                        row.cells
                            .iter()
                            .map(|(attr, value)| format!("{attr} {value}"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ) + ")"
                })
                .collect::<Vec<_>>()
                .join(" ")
        ),
        Value::Ranges(ranges) => format!(
            "Ranges([{}])",
            ranges
                .iter()
                .map(|(attr, min, max)| format!("{attr} from {min} to {max}"))
                .collect::<Vec<_>>()
                .join("; ")
        ),
    }
}

#[test]
fn every_sentence_of_the_table_parses() {
    for (text, parsed) in [
        // A node.
        (
            "create node projects of type project in graph pm set title 'Projects'",
            "create-node name=projects type=project graph=pm set=Pairs([title Projects])",
        ),
        (
            "create node task_42 of type task under /pm/projects/alpha set title 'Fix the tap', \
             amount 12, done false, owner @bob",
            "create-node name=task_42 type=task parent=/pm/projects/alpha \
             set=Pairs([title Fix the tap; amount 12; done false; owner @bob])",
        ),
        (
            "create node task_43 of type task under ../beta with alias t43 set title X",
            "create-node name=task_43 type=task parent=../beta alias=t43 set=Pairs([title X])",
        ),
        (
            "create node sensor_7 of type sensor in graph plant set temperature for keys (0, 1, 2) \
             values (20.1, 20.2, 20.9)",
            "create-node name=sensor_7 type=sensor graph=plant \
             set=Pairs([temperature for keys (0, 1, 2) values (20.1, 20.2, 20.9)])",
        ),
        (
            "create node n1 of type note under @backlog set title 'x', owner none",
            "create-node name=n1 type=note parent=@backlog set=Pairs([title x; owner none])",
        ),
        (
            "read node 06c92459-307a-4a60-92e0-35877d28b227",
            "read-node address=06c92459-307a-4a60-92e0-35877d28b227",
        ),
        (
            "set node /pm/tasks/1 title 'a b', owner none",
            "set-node address=/pm/tasks/1 set=Pairs([title a b; owner none])",
        ),
        ("rename node /pm/a to b", "rename-node address=/pm/a name=b"),
        (
            "move node /pm/a under /pm/b",
            "move-node address=/pm/a parent=/pm/b",
        ),
        (
            "delete node @x with cascade",
            "delete-node address=@x cascade=given",
        ),
        (
            "alias backlog /pm/release",
            "alias alias=backlog address=/pm/release",
        ),
        ("alias backlog none", "alias alias=backlog address=none"),
        ("alias of @backlog", "alias-of address=@backlog"),
        // Edges, cells, rows, a transition.
        (
            "link /pm/a to @b as guard with aux 2 with guard running, done with lag 500 \
             with predicate p1",
            "link from=/pm/a to=@b kind=guard aux=2 guard=(running, done) lag=500 predicate=p1",
        ),
        ("unlink edge 7", "unlink edge=7"),
        (
            "append cells to /pm/s/1 log for keys (0, 1) values (1, 2)",
            "append-cells to=/pm/s/1 vector=log keys=[0, 1] values=[1, 2]",
        ),
        (
            "append cells to /pm/s/1 log values (1, 2)",
            "append-cells to=/pm/s/1 vector=log values=[1, 2]",
        ),
        (
            "append cells to /pm/s/1 log for keys (0,1,2) values (20.1,20.2,20.9)",
            "append-cells to=/pm/s/1 vector=log keys=[0, 1, 2] values=[20.1, 20.2, 20.9]",
        ),
        (
            "append rows to /pm/s/1 in samples rows ( ( ts 1000, temp 20.1 ), \
             ( 2, ts 1003, temp 20.3 ) )",
            "append-rows to=/pm/s/1 set=samples rows=Rows([(ts 1000, temp 20.1) (2, ts 1003, temp 20.3)])",
        ),
        (
            "fire complete on /pm/tasks/1 as human with '{ score = 5 }'",
            "fire transition=complete node=/pm/tasks/1 actor=human payload={ score = 5 }",
        ),
        ("fire start on @t1", "fire transition=start node=@t1"),
        // Rights.
        (
            "grant viewer to bob on graph pm",
            "grant role=viewer subject=bob target=graph:pm",
        ),
        (
            "grant owner to bob on database",
            "grant role=owner subject=bob target=database",
        ),
        (
            "grant viewer to bob on /pm/tasks/1",
            "grant role=viewer subject=bob target=node:/pm/tasks/1",
        ),
        (
            "revoke viewer from bob on /pm/tasks/1",
            "revoke role=viewer subject=bob target=node:/pm/tasks/1",
        ),
        // Reads and watches.
        (
            "snapshot in graph pm under /pm/projects at epoch 120",
            "snapshot graph=pm subtree=/pm/projects epoch=120",
        ),
        ("blockers of @x", "blockers address=@x"),
        (
            "history of /pm/tasks/1 from 100 to 200",
            "history address=/pm/tasks/1 from=100 to=200",
        ),
        (
            "watch since 120 kinds state, attr under /pm/projects",
            "watch since=120 kind=[state, attr] subtree=/pm/projects",
        ),
        ("end watch 1", "end-watch watch=1"),
        ("list watches", "list-watches"),
        // Cursors.
        (
            "cursor of column amount of type task in state running under /pm/projects \
             in graph pm with attr title in set meta from 0 to 9 on value from 1 on value to 10 \
             with kernel top 3 greatest limit 20",
            "cursor-column attr=amount type=task state=running subtree=/pm/projects graph=pm \
             presence=title set=meta k from=0 k to=9 value from=1 value to=10 kernel=top:3:greatest limit=20",
        ),
        (
            "cursor of column amount with kernel latest limit 5",
            "cursor-column attr=amount kernel=latest limit=5",
        ),
        (
            "cursor of column amount with kernel aggregate avg",
            "cursor-column attr=amount kernel=aggregate:avg",
        ),
        (
            "cursor of column amount with kernel top 4 least",
            "cursor-column attr=amount kernel=top:4:least",
        ),
        (
            "cursor of key type ordinal showing log, reading of /pm/s/1 where temp from 10 to 20, \
             ts from 1 to 2 limit 5",
            "cursor-key key_type=ordinal showing=[log, reading] of=/pm/s/1 \
             where=Ranges([temp from 10 to 20; ts from 1 to 2]) limit=5",
        ),
        (
            "cursor of key type ordinal under /pm/s",
            "cursor-key key_type=ordinal under=/pm/s",
        ),
        (
            "open cursor of column amount of type task",
            "open-cursor-column attr=amount type=task",
        ),
        (
            "open cursor of key type ordinal showing log",
            "open-cursor-key key_type=ordinal showing=[log]",
        ),
        (
            "fetch cursor 1 rows 100 bytes 4096",
            "fetch-cursor cursor=1 rows=100 bytes=4096",
        ),
        ("close cursor 1", "close-cursor cursor=1"),
        // The session's.
        ("context", "context"),
        ("context root", "context key=root"),
        (
            "context root /pm/release",
            "context key=root value=/pm/release",
        ),
        ("begin txn", "begin-txn"),
        ("commit txn", "commit-txn"),
        ("rollback txn", "rollback-txn"),
        // The database's.
        ("checkpoint", "checkpoint"),
        ("reindex", "reindex"),
        ("verify", "verify"),
        (
            "advance time to 1700000000000000",
            "advance-time to_us=1700000000000000",
        ),
        ("status", "status"),
        ("status of database demo", "status database=demo"),
        ("create database demo", "create-database key=demo"),
        ("list databases", "list-databases"),
        ("drop database demo", "drop-database key=demo"),
        (
            "export database demo to /backup/demo",
            "export-database key=demo to=/backup/demo",
        ),
        (
            "import database demo from /backup/demo",
            "import-database key=demo from=/backup/demo",
        ),
        (
            "rebuild database demo from snapshot with confirm",
            "rebuild-database key=demo from snapshot=given confirm=given",
        ),
        // The schema's.
        (
            "plan schema s.txt with explain in verbose",
            "plan-schema file=s.txt explain=given shape=verbose",
        ),
        ("plan schema -", "plan-schema file=-"),
        ("apply schema s.txt", "apply-schema file=s.txt"),
        ("advise schema", "advise-schema"),
        (
            "reconcile schema spec.txt with apply",
            "reconcile-schema file=spec.txt apply=given",
        ),
        ("install bundle tracker", "install-bundle name=tracker"),
        ("list bundles", "list-bundles"),
        ("dump schema", "dump-schema"),
        // The Host's.
        ("create user bob", "create-user name=bob"),
        ("set password for user bob", "set-password name=bob"),
        (
            "drop user bob of database demo",
            "drop-user name=bob database=demo",
        ),
        ("list users", "list-users"),
        (
            "export audit from a.log, b.log to out.jsonl",
            "export-audit from=[a.log, b.log] to=out.jsonl",
        ),
        ("verify audit out.jsonl", "verify-audit file=out.jsonl"),
        // The shell's.
        ("help create node", "help command=[create, node]"),
        ("help", "help"),
        ("exit", "exit"),
        ("quit", "quit"),
    ] {
        assert_eq!(line(text), parsed, "{text}");
    }
}

/// An attribute key meets no reserved word: the list is pairs to the end
/// of the line (SPEC-02 §12.67 (7)).
#[test]
fn an_attribute_key_equal_to_an_introducer_is_an_attribute() {
    assert_eq!(
        line("set node @x set 1, of 2, none 3, values 4, for 5, keys 6, from 7, to 8, in 9"),
        "set-node address=@x set=Pairs([set 1; of 2; none 3; values 4; for 5; keys 6; from 7; \
         to 8; in 9])"
    );
    assert_eq!(
        line("create node n of type t in graph g set set 1, of 2"),
        "create-node name=n type=t graph=g set=Pairs([set 1; of 2])"
    );
    // A string is a value whatever it says.
    assert_eq!(
        line("set node @x title 'for', note 'under', text 'a, b'"),
        "set-node address=@x set=Pairs([title for; note under; text a, b])"
    );
    assert_eq!(
        line("create node 'of type' of type t in graph g"),
        "create-node name=of type type=t graph=g"
    );
    // `''` is a quote inside a string.
    assert_eq!(
        line("set node @x title 'It''s here'"),
        "set-node address=@x set=Pairs([title It's here])"
    );
}

/// A line that misses a value, carries an unknown word, or repeats a slot
/// is a usage error naming the slot (SPEC-02 §12.67 (9)).
#[test]
fn a_line_that_does_not_parse_is_refused_naming_the_slot() {
    for (text, said) in [
        (
            "create node n of type",
            "usage: `of type <type>` needs a value — the sentence is: create node <name> of type <type> [under <address>] [in graph <graph>] [with alias <alias>] [set <assignment> {, <assignment>}]",
        ),
        (
            "create node n under /p",
            "usage: `of type <type>` is missing — it comes before `under` — the sentence is: create node <name> of type <type> [under <address>] [in graph <graph>] [with alias <alias>] [set <assignment> {, <assignment>}]",
        ),
        (
            "create node of type t",
            "usage: <name> is missing: `of` is a word of the sentence, not a value — the sentence is: create node <name> of type <type> [under <address>] [in graph <graph>] [with alias <alias>] [set <assignment> {, <assignment>}]",
        ),
        (
            "create node n of type t with colour red",
            "usage: `with` begins a slot and is not written whole here: `with alias` — the sentence is: create node <name> of type <type> [under <address>] [in graph <graph>] [with alias <alias>] [set <assignment> {, <assignment>}]",
        ),
        (
            "create node n of type t colour red",
            "usage: `colour` `red`: unknown here — the sentence is: create node <name> of type <type> [under <address>] [in graph <graph>] [with alias <alias>] [set <assignment> {, <assignment>}]",
        ),
        (
            "create node n of type t with reference 06c92459-307a-4a60-92e0-35877d28b227",
            "usage: `with` begins a slot and is not written whole here: `with alias` — the sentence is: create node <name> of type <type> [under <address>] [in graph <graph>] [with alias <alias>] [set <assignment> {, <assignment>}]",
        ),
        (
            "create node n of type t in graph pm with reference 06c92459-307a-4a60-92e0-35877d28b227 set title x",
            "usage: `with` begins a slot and is not written whole here: `with alias` — the sentence is: create node <name> of type <type> [under <address>] [in graph <graph>] [with alias <alias>] [set <assignment> {, <assignment>}]",
        ),
        (
            "create node n of type t in graph g under p",
            "usage: `under <address>` comes earlier in the sentence — the sentence is: create node <name> of type <type> [under <address>] [in graph <graph>] [with alias <alias>] [set <assignment> {, <assignment>}]",
        ),
        (
            "link a to b as guard with aux 1 with aux 2",
            "usage: `with aux <n>` is given twice — the sentence is: link <address> to <address> as and | or | kofn | guard | inhibit | xor | mirror | weighted [with aux <n>] [with guard <value>, <value>] [with lag <ms>] [with predicate <key>]",
        ),
        (
            "read node",
            "usage: <address> is missing — the sentence is: read node <address>",
        ),
        (
            "read node (",
            "usage: <address> is missing: `(` is not a value — the sentence is: read node <address>",
        ),
        (
            "fire complete on /x as robot",
            "usage: `as human | agent`: `robot` is not one of: human | agent — the sentence is: fire <transition> on <address> [as human | agent] [with <payload>]",
        ),
        (
            "grant r to s on graph",
            "usage: `on <target>` needs a value — the sentence is: grant <role> to <subject> on <target>",
        ),
        (
            "append cells to /x log values (1, )",
            "usage: `values ( <value> {, <value>} )` needs a value: `)` is not a value — the sentence is: append cells to <address> <attr> [for keys ( <value> {, <value>} )] values ( <value> {, <value>} )",
        ),
        (
            "append cells to /x log for keys (1) values (1, 2)",
            "usage: `for keys ( … )` and `values ( … )`: 1 key and 2 values — as many of one as of the other — the sentence is: append cells to <address> <attr> [for keys ( <value> {, <value>} )] values ( <value> {, <value>} )",
        ),
        (
            "cursor of column amount with kernel top x greatest",
            "usage: `top` takes a count: `top <n> greatest | least`, not `x` — the sentence is: cursor of column <attr> [of type <type>] [in state <state>] [under <address>] [in graph <graph>] [with attr <attr>] [in set <set>] [from <n>] [to <n>] [on value from <v>] [on value to <v>] [with kernel latest | top <n> greatest | top <n> least | aggregate <fn>] [limit <n>]",
        ),
        (
            "cursor of column amount with kernel sideways",
            "usage: `with kernel`: `sideways` is not one of: latest | top <n> greatest | top <n> least | aggregate <fn> — the sentence is: cursor of column <attr> [of type <type>] [in state <state>] [under <address>] [in graph <graph>] [with attr <attr>] [in set <set>] [from <n>] [to <n>] [on value from <v>] [on value to <v>] [with kernel latest | top <n> greatest | top <n> least | aggregate <fn>] [limit <n>]",
        ),
        (
            "watch kinds state,",
            "usage: `kinds <kind> {, <kind>}` needs a value — the sentence is: watch [since <lsn>] [kinds <kind> {, <kind>}] [under <address>]",
        ),
        (
            "set node @x title",
            "usage: a value is missing after `title` — the sentence is: set node <address> <scalar> <value> {, <scalar> <value>}",
        ),
        (
            "set node @x title 'a',",
            "usage: an attribute is missing after `,` — the sentence is: set node <address> <scalar> <value> {, <scalar> <value>}",
        ),
        (
            "alias backlog",
            "usage: <address> is missing — the sentence is: alias <alias> <address>",
        ),
        (
            "create-node --graph pm",
            "usage: unknown command `create-node`; `help` lists the commands",
        ),
        (
            "create table x",
            "usage: `create` is the first word of a command; after it: `database`, `node`, `user`",
        ),
        (
            "snapshot --graph pm",
            "usage: `--graph` `pm`: unknown here — the sentence is: snapshot [in graph <graph>] [under <address>] [at epoch <lsn>]",
        ),
        ("", "usage: no command on this line"),
        (
            "status extra",
            "usage: `extra`: unknown here — the sentence is: status [of database <database>]",
        ),
        (
            "create node n of type t",
            "usage: a root is made `in graph <graph>` — the sentence is: create node <name> of type <type> [under <address>] [in graph <graph>] [with alias <alias>] [set <assignment> {, <assignment>}]",
        ),
        (
            "cursor of column amount in state open",
            "usage: `in state <state>` comes with `of type <type>` — the sentence is: cursor of column <attr> [of type <type>] [in state <state>] [under <address>] [in graph <graph>] [with attr <attr>] [in set <set>] [from <n>] [to <n>] [on value from <v>] [on value to <v>] [with kernel latest | top <n> greatest | top <n> least | aggregate <fn>] [limit <n>]",
        ),
        (
            "cursor of key type k of /a under /b",
            "usage: `of <address>` and `under <address>`: one of the two — the sentence is: cursor of key type <key_type> [showing <attr> {, <attr>}] [of <address>] [under <address>] [where <attr> from <min> to <max> {, …}] [limit <n>]",
        ),
        (
            "create node n of type t in graph g set log for values (1)",
            "usage: `keys` is expected here, not `values` — the sentence is: create node <name> of type <type> [under <address>] [in graph <graph>] [with alias <alias>] [set <assignment> {, <assignment>}]",
        ),
        (
            "link a to b as guard with guard running, done with lag 500 with aux 1",
            "usage: `with aux <n>` comes earlier in the sentence — the sentence is: link <address> to <address> as and | or | kofn | guard | inhibit | xor | mirror | weighted [with aux <n>] [with guard <value>, <value>] [with lag <ms>] [with predicate <key>]",
        ),
        (
            "snapshot in graph pm in graph g",
            "usage: `in graph <graph>` is given twice — the sentence is: snapshot [in graph <graph>] [under <address>] [at epoch <lsn>]",
        ),
        (
            "append rows to /x in s rows ( ( a 1, ), ( b 2 ) )",
            "usage: `rows ( <row> {, <row>} )` needs a value: `)` is not a value — the sentence is: append rows to <address> in <set> rows ( <row> {, <row>} )",
        ),
        (
            "grant r to s on graph",
            "usage: `on <target>` needs a value — the sentence is: grant <role> to <subject> on <target>",
        ),
        (
            "watch kinds state, bogus",
            "usage: `kinds <kind> {, <kind>}`: `bogus` is not one of: state | attr | struct | action | enabled | timer — the sentence is: watch [since <lsn>] [kinds <kind> {, <kind>}] [under <address>]",
        ),
        (
            "plan schema s.txt in terse",
            "usage: `in compact | verbose`: `terse` is not one of: compact | verbose — the sentence is: plan schema <file> [with explain] [in compact | verbose]",
        ),
    ] {
        assert_eq!(line(text), said, "{text}");
    }
}

/// The published words: every introducer of the table, sorted, and no
/// verb's word among them that is not one.
#[test]
fn the_reserved_set_is_the_introducers_alone() {
    let words = sentence::introducers();
    assert_eq!(
        words,
        [
            "alias",
            "apply",
            "as",
            "at",
            "attr",
            "aux",
            "bytes",
            "cascade",
            "confirm",
            "database",
            "epoch",
            "explain",
            "for",
            "from",
            "graph",
            "guard",
            "in",
            "kernel",
            "keys",
            "kinds",
            "lag",
            "limit",
            "none",
            "of",
            "on",
            "predicate",
            "rows",
            "set",
            "showing",
            "since",
            "snapshot",
            "state",
            "to",
            "type",
            "under",
            "value",
            "values",
            "where",
            "with",
        ]
        .iter()
        .map(|w| (*w).to_string())
        .collect::<Vec<_>>()
    );
    // And it is the set the kernel refuses a name and an alias from.
    assert_eq!(icelatte_schema::key::RESERVED_WORDS, words);
}

/// What Tab may offer: a verb's words, then the introducers, then a value
/// by its slot (SPEC-02 §12.67, "Completion and help come from the grammar").
#[test]
fn what_comes_next_is_read_from_the_table() {
    let first = sentence::expecting(&[]);
    assert!(first.contains(&Next::Word("create")) && first.contains(&Next::Word("read")));
    assert!(
        !first.contains(&Next::Word("node")),
        "the second word is offered after the first"
    );
    assert_eq!(
        sentence::expecting(&["create".into()]),
        vec![
            Next::Word("database"),
            Next::Word("node"),
            Next::Word("user")
        ]
    );
    let after = sentence::expecting(&["create".into(), "node".into()]);
    assert_eq!(after, vec![Next::Value(sentence::Of::Key)]);
    let after = sentence::expecting(&["create".into(), "node".into(), "n".into()]);
    assert_eq!(after, vec![Next::Word("of")]);
    let after = sentence::expecting(
        [
            "create".to_string(),
            "node".into(),
            "n".into(),
            "of".into(),
            "type".into(),
            "t".into(),
        ]
        .as_slice(),
    );
    assert_eq!(
        after,
        vec![
            Next::Word("in"),
            Next::Word("set"),
            Next::Word("under"),
            Next::Word("with"),
        ]
    );
    let after = sentence::expecting(["link".to_string(), "a".to_string(), "to".into()].as_slice());
    assert_eq!(after, vec![Next::Value(sentence::Of::Address)]);
    let after = sentence::expecting(["read".to_string(), "node".into()].as_slice());
    assert_eq!(after, vec![Next::Value(sentence::Of::Address)]);
}

/// The help is printed from the table: the sentence, its slots, an address,
/// a value and one example (`engineering/NODE-ADDRESSING.md` §5.2).
#[test]
fn the_help_is_the_table() {
    let said = sentence::help(sentence::verb("create-node").expect("the verb"));
    assert_eq!(
        said,
        r#"create node — make a node, under a parent or as a root of a graph

USAGE
  create node <name> of type <type> [under <address>] [in graph <graph>] [with alias <alias>] [set <assignment> {, <assignment>}]

SLOTS
  <name>            the node's name — the key grammar; unlike the name
                    of any sibling
  of type <type>    the node type, a key of the catalog
  [under <address>] the parent; absent makes the node a root
  [in graph <graph>]
                    the graph; absent takes the parent's, and is required
                    for a root
  [with alias <alias>]
                    an alias for the node; unlike any alias, at most one
                    to a node
  [set <assignment> {, <assignment>}]
                    the node's cells: `<scalar> <value>`, or a vector's
                    `<vector> for keys ( … ) values ( … )`

ADDRESS
  <reference>         16 bytes as a UUID        06c92459-307a-4a60-92e0-35877d28b227
  @<alias>            an alias of the database  @backlog
  /<path>             from the root             /pm/projects/alpha
  .  ..  <name>  <name>/…                      from the context's base: ../beta, ./task_1

VALUE
  number              12   12.5   -3
  boolean             true   false
  string              'text'      ('' is a quote inside)
  enum, record        the literal grammar of the attribute's type — a record in single quotes
  node reference      an address, or none

EXAMPLES
  create node task_42 of type task under /pm/projects/alpha set title 'Fix the tap', amount 12
"#
    );
    let said = sentence::help(sentence::verb("checkpoint").expect("the verb"));
    assert_eq!(
        said,
        r#"checkpoint — fold the journal into the derived files

USAGE
  checkpoint

EXAMPLES
  checkpoint
"#
    );
}

/// Every sentence has its example, and the example parses.
#[test]
fn every_example_parses() {
    for verb in sentence::VERBS {
        let words = icelatte_cli::syntax::split_line(1, verb.example).expect("tokenizes");
        let parsed = sentence::parse(&words).unwrap_or_else(|e| panic!("{}: {e}", verb.id));
        assert_eq!(parsed.verb.id, verb.id, "{}", verb.example);
    }
}

#[test]
fn the_words_are_split_at_their_edges() {
    use icelatte_cli::sentence::Tok;
    let toks =
        |words: &[&str]| sentence::lex(&words.iter().map(|w| w.to_string()).collect::<Vec<_>>());
    assert_eq!(
        toks(&["(0,1,2)"]),
        vec![
            Tok::Open,
            Tok::Word("0".into()),
            Tok::Comma,
            Tok::Word("1".into()),
            Tok::Comma,
            Tok::Word("2".into()),
            Tok::Close
        ]
    );
    assert_eq!(
        toks(&["(", "0,", "1", ")"]),
        vec![
            Tok::Open,
            Tok::Word("0".into()),
            Tok::Comma,
            Tok::Word("1".into()),
            Tok::Close
        ]
    );
    assert_eq!(
        toks(&["'(a,b)'"]),
        vec![Tok::Str("(a,b)".into())],
        "a string is one value"
    );
    assert_eq!(
        toks(&["a)(b"]),
        vec![Tok::Word("a)(b".into())],
        "inside a word they are characters"
    );
    assert_eq!(
        toks(&["'x',"]),
        vec![Tok::Str("x".into()), Tok::Comma],
        "a comma after a string is the separator"
    );
    assert_eq!(
        toks(&["('a,b')"]),
        vec![Tok::Open, Tok::Str("a,b".into()), Tok::Close],
        "a string inside brackets is still one value, its comma no separator"
    );
    assert_eq!(
        toks(&[",(b"]),
        vec![Tok::Comma, Tok::Open, Tok::Word("b".into())],
        "a comma that opens a word separates"
    );
}
