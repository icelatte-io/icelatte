//! The schema planner's words (TASKS.md T-428; SPEC-01 §16): what each op
//! of a plan does and uses, whether the catalog takes it, and — where it
//! does not — why, and the way out. One [`Narration`] per op feeds every
//! face of `schema plan` — the compact table, the verbose table, `--explain`
//! and the records an agent reads — so no two of them can disagree.
//!
//! Verdicts gate; this module only words them. An advisory
//! (`icelatte_schema::advisor`) is worded beside them and never blocks.

use icelatte_schema::advisor::Advisory;
use icelatte_schema::catalog::Catalog;
use icelatte_schema::entities::{AttrType, ElemType, ScalarType, SchemaError};
use icelatte_schema::key::Key;
use icelatte_schema::txn::{OpResult, SchemaOp};
use std::collections::BTreeMap;

/// What one op does, and what came of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Narration {
    pub op_index: usize,
    /// The op's verb: `create`, `drop`, `add`…
    pub verb: &'static str,
    /// What it does it to: `the graph `pm` — "Project management"`.
    pub object: String,
    /// What it uses, each with where that is: ``enum `prio` (op 0)``.
    pub uses: Vec<String>,
    pub verdict: Verdict,
}

impl Narration {
    /// The imperative line a table shows: `create the graph `pm``.
    pub fn intent(&self) -> String {
        format!("{} {}", self.verb, self.object)
    }

    /// The same op as a sentence: `creates the graph `pm``.
    pub fn sentence(&self) -> String {
        format!("{}s {}", self.verb, self.object)
    }
}

/// Whether the catalog takes an op, and — where it does not — why, and the
/// way out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Accepted,
    Refused { reason: String, fix: String },
}

impl Verdict {
    pub fn accepted(&self) -> bool {
        matches!(self, Self::Accepted)
    }

    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Accepted => None,
            Self::Refused { reason, .. } => Some(reason),
        }
    }

    pub fn fix(&self) -> Option<&str> {
        match self {
            Self::Accepted => None,
            Self::Refused { fix, .. } => Some(fix),
        }
    }
}

/// What the plan would leave behind: how many ops the catalog takes, and
/// what it gains and loses, by kind, in a fixed order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NetEffect {
    pub accepted: usize,
    pub refused: usize,
    /// Kind and how many more (or fewer) of it the catalog would hold.
    pub changes: Vec<(String, i64)>,
}

impl NetEffect {
    /// `+1 graph, +4 attributes, −1 index`; `nothing` when the plan changes
    /// no count.
    pub fn text(&self) -> String {
        if self.changes.is_empty() {
            return "nothing".to_string();
        }
        self.changes
            .iter()
            .map(|(kind, delta)| format!("{delta:+} {}", counted(kind, *delta)))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// The catalog's answer to an op as a plan carries it: taken, or refused
/// with the refusal's text and the live reference it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub op_index: usize,
    pub accepted: bool,
    pub error: Option<String>,
    pub r13: Option<String>,
}

/// One narration per op — and one more for the catalog as a whole where the
/// plan would leave it not compiling (the trailing verdict of a plan).
/// `answers` are the catalog's (the kernel's, or the server's over the wire)
/// and decide; `local` is the same plan read against the schema alone, which
/// carries each refusal's kind where the schema alone refused; `live` is the
/// catalog the plan starts from.
pub fn narrate(
    ops: &[SchemaOp],
    answers: &[Answer],
    local: &[OpResult],
    live: &Catalog,
) -> Vec<Narration> {
    let answer = |at: usize| answers.iter().find(|result| result.op_index == at);
    let typed = |at: usize| local.iter().find(|result| result.op_index == at);
    // What the plan itself declares, by namespace and key, and where.
    let mut declared: BTreeMap<(&'static str, Key), usize> = BTreeMap::new();
    let mut narrations = Vec::with_capacity(ops.len() + 1);
    for (at, op) in ops.iter().enumerate() {
        let verdict = match answer(at).filter(|result| !result.accepted) {
            None => Verdict::Accepted,
            Some(refused) => {
                let kind = typed(at)
                    .filter(|result| !result.accepted)
                    .and_then(|result| result.error.as_ref());
                let r13 = refused.r13.as_deref();
                let (reason, fix) = match kind {
                    Some(_) => remedy(op, kind, r13),
                    // The schema alone takes the op: what refused it is live
                    // data — a cell, a node — which only the catalog counts.
                    None => (
                        format!(
                            "{}: {}",
                            what(op),
                            refused
                                .error
                                .clone()
                                .unwrap_or_else(|| "refused by the live catalog".to_string())
                        ),
                        r13.map_or_else(
                            || {
                                "the refusal names what is wrong in the data: fix that, or change the op"
                                    .to_string()
                            },
                            |r13| {
                                format!(
                                    "something live still uses it ({r13}): deprecate it, drain what uses it, then remove"
                                )
                            },
                        ),
                    ),
                };
                Verdict::Refused { reason, fix }
            }
        };
        let uses = references(op)
            .into_iter()
            .map(|(namespace, key)| {
                let where_ = match declared.get(&(namespace, key.clone())) {
                    Some(by) => format!("op {}", by + 1),
                    None if in_live(live, namespace, &key) => "live".to_string(),
                    None => "declared by no line above".to_string(),
                };
                format!("{namespace} `{key}` ({where_})")
            })
            .collect();
        if verdict.accepted() {
            if let Some((namespace, key)) = creates(op) {
                declared.insert((namespace, key.clone()), at);
            }
            // A model's line declares each of its states.
            if let SchemaOp::CreateStateModel(model) = op {
                for state in &model.states {
                    declared.insert(("state", state.key.clone()), at);
                }
            }
        }
        let (verb, object) = describe(op);
        narrations.push(Narration {
            op_index: at,
            verb,
            object,
            uses,
            verdict,
        });
    }
    // The trailing verdict: the catalog as a whole would not compile.
    if let Some(whole) = answers.iter().find(|result| result.op_index == ops.len())
        && !whole.accepted
    {
        // The schema alone knows the kind of what does not compile; the
        // catalog's text stands where it does not.
        let (reason, fix) = match typed(ops.len()).and_then(|result| result.error.as_ref()) {
            Some(kind) => {
                let (reason, fix) =
                    remedy_for(Some(kind), None, "the catalog as a whole".to_string());
                (
                    format!("the catalog as a whole would not compile — {reason}"),
                    fix,
                )
            }
            None => (
                whole.error.clone().unwrap_or_else(|| {
                    "the catalog as a whole would not compile".to_string()
                }),
                "the refusal names what the catalog lacks — a state model before its transitions, a type before its index; declare it on a line above".to_string(),
            ),
        };
        narrations.push(Narration {
            op_index: ops.len(),
            verb: "compile",
            object: "the catalog as the plan would leave it".to_string(),
            uses: Vec::new(),
            verdict: Verdict::Refused { reason, fix },
        });
    }
    narrations
}

/// What the accepted ops would add and remove, by kind.
pub fn net_effect(narrations: &[Narration], ops: &[SchemaOp]) -> NetEffect {
    let mut counts: BTreeMap<&'static str, i64> = BTreeMap::new();
    let mut accepted = 0;
    for narration in narrations {
        if !narration.verdict.accepted() || narration.op_index >= ops.len() {
            continue;
        }
        accepted += 1;
        for (kind, delta) in effect(&ops[narration.op_index]) {
            *counts.entry(kind).or_default() += delta;
        }
    }
    let mut changes: Vec<(String, i64)> = counts
        .into_iter()
        .filter(|(_, delta)| *delta != 0)
        .map(|(kind, delta)| (kind.to_string(), delta))
        .collect();
    changes.sort_by_key(|(kind, _)| registry_order(kind));
    NetEffect {
        accepted,
        refused: narrations.iter().filter(|n| !n.verdict.accepted()).count(),
        changes,
    }
}

/// The kinds of the op registry in registry order (SPEC-01 §16): the order
/// the net effect names them in.
const REGISTRY: [&str; 15] = [
    "graph",
    "key type",
    "enum",
    "enum value",
    "record type",
    "attribute",
    "attribute set",
    "state model",
    "state",
    "transition",
    "node type",
    "index",
    "rule",
    "role",
    "grant",
];

fn registry_order(kind: &str) -> usize {
    REGISTRY
        .iter()
        .position(|known| *known == kind)
        .unwrap_or(REGISTRY.len())
}

/// A kind's name in the plural when there are several.
fn counted(kind: &str, delta: i64) -> String {
    if delta.abs() == 1 {
        kind.to_string()
    } else if kind == "index" {
        "indices".to_string()
    } else {
        format!("{kind}s")
    }
}

/// The prose of `--explain`: one sentence per op, then the plan's effect,
/// then the advisories.
pub fn explain(narrations: &[Narration], net: &NetEffect, advisories: &[Advisory]) -> String {
    let mut text = String::new();
    for narration in narrations {
        let verdict = match &narration.verdict {
            Verdict::Accepted => "Accepted".to_string(),
            Verdict::Refused { reason, .. } => format!("Refused: {reason}"),
        };
        let uses = if narration.uses.is_empty() {
            String::new()
        } else {
            format!(" It uses {}.", narration.uses.join(", "))
        };
        text.push_str(&format!(
            "Op {} {}. {verdict}.{uses}\n",
            narration.op_index + 1,
            narration.sentence()
        ));
        if let Some(fix) = narration.verdict.fix() {
            text.push_str(&format!("  The way out: {fix}.\n"));
        }
    }
    let total = net.accepted + net.refused;
    let advisories = if advisories.is_empty() {
        String::new()
    } else {
        format!(
            "\nAdvisories — they never block:{}",
            advisories
                .iter()
                .map(|advisory| format!(
                    "\n{} ({}) on `{}`: {} The fix: {}",
                    advisory.id.name(),
                    advisory.severity,
                    advisory.key,
                    advisory.reason,
                    advisory.fix
                ))
                .collect::<String>()
        )
    };
    text.push_str(&format!(
        "In all, {} of {total} op(s) accepted; the plan would change: {}{}.{}\n",
        net.accepted,
        net.text(),
        if net.refused > 0 {
            "; a refused op applies nothing — the txn is atomic"
        } else {
            ""
        },
        advisories
    ));
    text
}

// -- what an op is -------------------------------------------------------------

/// The verb and the object of an op, in the grammar's own words.
fn describe(op: &SchemaOp) -> (&'static str, String) {
    match op {
        SchemaOp::CreateGraph(g) => (
            "create",
            format!("the graph `{}` — \"{}\"", g.key, g.display_name),
        ),
        SchemaOp::DropGraph { key } => ("drop", format!("the graph `{key}`")),
        SchemaOp::CreateEnum(e) => (
            "create",
            format!(
                "the enum `{}` of {}",
                e.key,
                e.values
                    .iter()
                    .map(|v| format!("`{v}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ),
        SchemaOp::AddEnumValue { enum_key, value } => (
            "add",
            format!("the value `{value}` to the enum `{enum_key}`"),
        ),
        SchemaOp::DeprecateEnumValue { enum_key, value } => (
            "deprecate",
            format!("the value `{value}` of the enum `{enum_key}`"),
        ),
        SchemaOp::RemoveEnumValue { enum_key, value } => (
            "remove",
            format!("the value `{value}` from the enum `{enum_key}`"),
        ),
        SchemaOp::CreateRecord(r) => (
            "create",
            format!(
                "the record type `{}` of the fields {}",
                r.key,
                r.fields
                    .iter()
                    .map(|(name, ty)| format!("`{name}` ({})", elem_text(ty)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ),
        SchemaOp::AddRecordField {
            record_key,
            name,
            elem: ty,
        } => (
            "add",
            format!(
                "the field `{name}` ({}) to the record `{record_key}`",
                elem_text(ty)
            ),
        ),
        SchemaOp::RemoveRecordField { record_key, field } => (
            "remove",
            format!("the field `{field}` from the record `{record_key}`"),
        ),
        SchemaOp::CreateKeyType(k) => (
            "create",
            format!(
                "the key type `{}` ({} {})",
                k.key,
                match k.density {
                    icelatte_schema::entities::Density::Dense => "dense",
                    icelatte_schema::entities::Density::Sparse => "sparse",
                },
                match k.axis {
                    icelatte_schema::entities::AxisKind::Ordinal => "ordinal",
                    icelatte_schema::entities::AxisKind::Temporal => "temporal",
                }
            ),
        ),
        SchemaOp::CreateAttribute(a) => (
            "create",
            format!(
                "the attribute `{}` ({}){}{}{}{}",
                a.key,
                attr_type(&a.attr_type),
                if a.required { ", required" } else { "" },
                match a.default {
                    Some(_) => ", with a default",
                    None => "",
                },
                match a.monotonicity {
                    icelatte_schema::entities::Monotonicity::None => "",
                    icelatte_schema::entities::Monotonicity::Increasing => {
                        ", monotonicity increasing"
                    }
                    icelatte_schema::entities::Monotonicity::Decreasing => {
                        ", monotonicity decreasing"
                    }
                },
                if matches!(a.unique, icelatte_schema::entities::UniqueScope::None) {
                    String::new()
                } else {
                    format!(", unique by {}", a.unique)
                }
            ),
        ),
        SchemaOp::AlterAttributeCodec { attr_key, codec } => (
            "set",
            format!("the codec of the attribute `{attr_key}` to `{codec}`"),
        ),
        SchemaOp::AlterAttributeUnique { attr_key, unique } => (
            "set",
            match unique {
                icelatte_schema::entities::UniqueScope::None => {
                    format!("the attribute `{attr_key}` no longer unique")
                }
                other => format!("the attribute `{attr_key}` unique by {other}"),
            },
        ),
        SchemaOp::CreateAttributeSet(s) => (
            "create",
            format!(
                "the {} set `{}` of {}",
                match s.kind {
                    icelatte_schema::entities::SetKind::ScalarSet => "scalar",
                    icelatte_schema::entities::SetKind::TableSet => "table",
                },
                s.key,
                s.members
                    .iter()
                    .map(|m| format!("`{m}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ),
        SchemaOp::CreateStateModel(m) => (
            "create",
            format!(
                "the {} model `{}` of {}, starting at `{}`",
                match m.class {
                    icelatte_schema::entities::ModelClass::Finalizing => "finalizing",
                    icelatte_schema::entities::ModelClass::Endless => "endless",
                },
                m.key,
                m.states
                    .iter()
                    .map(|state| {
                        let end = if state.success_terminal {
                            "@success"
                        } else if state.failure_terminal {
                            "@failure"
                        } else {
                            ""
                        };
                        format!("`{}{end}`", state.key)
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
                m.initial
            ),
        ),
        SchemaOp::AddState { model_key, state } => (
            "add",
            format!("the state `{}` to the model `{model_key}`", state.key),
        ),
        SchemaOp::AddTransition(t) => ("create", format!("the transition {}", transition(t))),
        SchemaOp::AlterTransitionTiming {
            transition_key,
            timing,
        } => (
            "retime",
            match timing_text(timing).strip_prefix("; ") {
                Some(timing) => format!("the transition `{transition_key}` ({timing})"),
                None => format!("the transition `{transition_key}` (no lag, no deadline)"),
            },
        ),
        SchemaOp::DeprecateState {
            model_key,
            state_key,
        } => (
            "deprecate",
            format!("the state `{state_key}` of the model `{model_key}`"),
        ),
        SchemaOp::RemoveState {
            model_key,
            state_key,
        } => (
            "remove",
            format!("the state `{state_key}` of the model `{model_key}`"),
        ),
        SchemaOp::CreateNodeType(n) => (
            "create",
            format!(
                "the node type `{}` — \"{}\"{}; the model `{}`, the key type `{}`{}",
                n.key,
                n.display_name,
                n.parent_type
                    .as_ref()
                    .map_or_else(String::new, |parent| format!(", under the type `{parent}`")),
                n.state_model,
                n.key_type,
                if n.attribute_sets.is_empty() {
                    String::new()
                } else {
                    format!(
                        ", the sets {}",
                        n.attribute_sets
                            .iter()
                            .map(|s| format!("`{s}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }
            ),
        ),
        SchemaOp::DeprecateNodeType { type_key } => {
            ("deprecate", format!("the node type `{type_key}`"))
        }
        SchemaOp::AlterNodeType {
            type_key,
            add_sets,
            remove_sets,
        } => {
            let said = |sets: &[Key], how: &str| {
                (!sets.is_empty()).then(|| {
                    let named: Vec<String> = sets.iter().map(|s| format!("`{s}`")).collect();
                    format!(": the sets {} {how}", named.join(", "))
                })
            };
            (
                "alter",
                format!(
                    "the node type `{type_key}`{}",
                    [said(add_sets, "attached"), said(remove_sets, "detached"),]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<String>>()
                        .join(",")
                ),
            )
        }
        SchemaOp::CreateIndex(i) => ("create", format!("the index `{}` ({:?})", i.key, i.kind)),
        SchemaOp::DropIndex { index_key } => ("drop", format!("the index `{index_key}`")),
        SchemaOp::CreateRule(r) => ("create", format!("the rule `{}`", r.key)),
        SchemaOp::RemoveRule { rule_key } => ("remove", format!("the rule `{rule_key}`")),
        SchemaOp::CreateRole(r) => ("create", format!("the role `{}`", r.key)),
        SchemaOp::GrantOp(g) => ("grant", format!("the role `{}` to `{}`", g.role, g.subject)),
        SchemaOp::Revoke { role, subject, .. } => {
            ("revoke", format!("the role `{role}` from `{subject}`"))
        }
        SchemaOp::DeprecateAttribute { attr_key } => {
            ("deprecate", format!("the attribute `{attr_key}`"))
        }
        SchemaOp::RemoveAttribute { attr_key } => ("remove", format!("the attribute `{attr_key}`")),
    }
}

fn transition(t: &icelatte_schema::entities::Transition) -> String {
    let actors = if t.actors.is_empty() {
        "engine-only".to_string()
    } else {
        t.actors
            .iter()
            .map(|a| format!("{a:?}").to_lowercase())
            .collect::<Vec<_>>()
            .join(" or ")
    };
    format!(
        "`{}` (`{}` → `{}` in the model `{}`{}; {actors}){}",
        t.key,
        t.from,
        t.to,
        t.model,
        timing_text(&t.timing),
        if t.requirements.is_empty() {
            String::new()
        } else {
            format!(
                "; requires {}",
                t.requirements
                    .iter()
                    .map(|r| format!("`{r}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    )
}

fn timing_text(t: &icelatte_schema::entities::TransitionTiming) -> String {
    let mut said = Vec::new();
    if let Some(lag) = t.lag_ms {
        said.push(format!("lag {lag} ms"));
    }
    if let Some(deadline) = t.deadline_ms {
        said.push(format!("deadline {deadline} ms"));
    }
    if said.is_empty() {
        String::new()
    } else {
        format!("; {}", said.join(", "))
    }
}

fn scalar(t: &ScalarType) -> String {
    match t {
        ScalarType::Bool => "bool".to_string(),
        ScalarType::I64 => "i64".to_string(),
        ScalarType::F64 => "f64".to_string(),
        ScalarType::Decimal { precision, scale } => {
            format!("decimal({precision},{scale})")
        }
        ScalarType::String => "string".to_string(),
        ScalarType::Bytes => "bytes".to_string(),
        ScalarType::Timestamp => "timestamp".to_string(),
        ScalarType::Duration => "duration".to_string(),
        ScalarType::NodeRef => "node_ref".to_string(),
    }
}

fn elem_text(t: &ElemType) -> String {
    match t {
        ElemType::Scalar(s) => scalar(s),
        ElemType::Enum(k) => format!("enum:{k}"),
    }
}

fn attr_type(t: &AttrType) -> String {
    match t {
        AttrType::Scalar(s) => scalar(s),
        AttrType::Enum(k) => format!("enum:{k}"),
        AttrType::Record(k) => format!("record `{k}`"),
        AttrType::Vector { elem: e } => format!("vector<{}>", elem_text(e)),
    }
}

// -- what an op uses and what it creates ------------------------------------------

/// A namespace of the catalog, as a plan names it.
type Uses = Vec<(&'static str, Key)>;

fn references(op: &SchemaOp) -> Uses {
    let mut uses: Uses = Vec::new();
    let attr = |a: &icelatte_schema::entities::AttributeDef, uses: &mut Uses| match &a.attr_type {
        AttrType::Enum(k) => uses.push(("enum", k.clone())),
        AttrType::Record(k) => uses.push(("record type", k.clone())),
        AttrType::Vector {
            elem: ElemType::Enum(k),
        } => uses.push(("enum", k.clone())),
        AttrType::Scalar(_) | AttrType::Vector { .. } => {}
    };
    let transition_refs = |t: &icelatte_schema::entities::Transition, uses: &mut Uses| {
        uses.push(("state model", t.model.clone()));
        uses.push(("state", t.from.clone()));
        uses.push(("state", t.to.clone()));
        uses.extend(t.requirements.iter().map(|r| ("rule", r.clone())));
        if let Some(target) = &t.timing.on_deadline {
            uses.push(("transition", target.clone()));
        }
    };
    match op {
        SchemaOp::AddEnumValue { enum_key, .. }
        | SchemaOp::DeprecateEnumValue { enum_key, .. }
        | SchemaOp::RemoveEnumValue { enum_key, .. } => uses.push(("enum", enum_key.clone())),
        SchemaOp::AddRecordField { record_key, .. }
        | SchemaOp::RemoveRecordField { record_key, .. } => {
            uses.push(("record type", record_key.clone()))
        }
        SchemaOp::CreateAttribute(a) => attr(a, &mut uses),
        SchemaOp::CreateAttributeSet(s) => {
            uses.extend(s.members.iter().map(|m| ("attribute", m.clone())))
        }
        SchemaOp::AddTransition(t) => transition_refs(t, &mut uses),
        SchemaOp::AlterTransitionTiming { transition_key, .. } => {
            uses.push(("transition", transition_key.clone()))
        }
        SchemaOp::AddState { model_key, .. }
        | SchemaOp::DeprecateState { model_key, .. }
        | SchemaOp::RemoveState { model_key, .. } => uses.push(("state model", model_key.clone())),
        SchemaOp::CreateNodeType(n) => {
            uses.push(("state model", n.state_model.clone()));
            uses.push(("key type", n.key_type.clone()));
            if let Some(parent) = &n.parent_type {
                uses.push(("node type", parent.clone()));
            }
            uses.extend(
                n.attribute_sets
                    .iter()
                    .map(|s| ("attribute set", s.clone())),
            );
        }
        SchemaOp::AlterNodeType {
            type_key,
            add_sets,
            remove_sets,
        } => {
            uses.push(("node type", type_key.clone()));
            uses.extend(
                add_sets
                    .iter()
                    .chain(remove_sets)
                    .map(|s| ("attribute set", s.clone())),
            );
        }
        SchemaOp::CreateIndex(i) => match &i.kind {
            icelatte_schema::entities::IndexKind::ByState { type_key } => {
                uses.push(("node type", type_key.clone()))
            }
            icelatte_schema::entities::IndexKind::AttrPresence { attr } => {
                uses.push(("attribute", attr.clone()))
            }
            icelatte_schema::entities::IndexKind::SetPresence { set_key } => {
                uses.push(("attribute set", set_key.clone()))
            }
        },
        SchemaOp::DropIndex { index_key } => uses.push(("index", index_key.clone())),
        SchemaOp::CreateRule(r) => match &r.form {
            icelatte_schema::entities::PredicateForm::AttrCmp { attr, .. }
            | icelatte_schema::entities::PredicateForm::AttrPresent { attr }
            | icelatte_schema::entities::PredicateForm::CellCountGte { attr, .. }
            | icelatte_schema::entities::PredicateForm::CellFieldCountGte { attr, .. }
            | icelatte_schema::entities::PredicateForm::LatestCmp { attr, .. }
            | icelatte_schema::entities::PredicateForm::EpochGte { attr, .. }
            | icelatte_schema::entities::PredicateForm::SetMember { attr, .. }
            | icelatte_schema::entities::PredicateForm::StrEq { attr, .. }
            | icelatte_schema::entities::PredicateForm::StrPrefix { attr, .. } => {
                uses.push(("attribute", attr.clone()))
            }
            icelatte_schema::entities::PredicateForm::ChildrenState { .. } => {}
        },
        SchemaOp::RemoveRule { rule_key } => uses.push(("rule", rule_key.clone())),
        SchemaOp::GrantOp(g) => uses.push(("role", g.role.clone())),
        SchemaOp::Revoke { role, .. } => uses.push(("role", role.clone())),
        SchemaOp::AlterAttributeCodec { attr_key, .. }
        | SchemaOp::AlterAttributeUnique { attr_key, .. }
        | SchemaOp::DeprecateAttribute { attr_key }
        | SchemaOp::RemoveAttribute { attr_key } => uses.push(("attribute", attr_key.clone())),
        SchemaOp::DeprecateNodeType { type_key } => uses.push(("node type", type_key.clone())),
        SchemaOp::DropGraph { key } => uses.push(("graph", key.clone())),
        SchemaOp::CreateGraph(_)
        | SchemaOp::CreateEnum(_)
        | SchemaOp::CreateRecord(_)
        | SchemaOp::CreateKeyType(_)
        | SchemaOp::CreateStateModel(_)
        | SchemaOp::CreateRole(_) => {}
    }
    uses
}

/// The namespace and key an additive op creates.
fn creates(op: &SchemaOp) -> Option<(&'static str, Key)> {
    let made = match op {
        SchemaOp::CreateGraph(g) => ("graph", g.key.clone()),
        SchemaOp::CreateEnum(e) => ("enum", e.key.clone()),
        SchemaOp::CreateRecord(r) => ("record type", r.key.clone()),
        SchemaOp::CreateKeyType(k) => ("key type", k.key.clone()),
        SchemaOp::CreateAttribute(a) => ("attribute", a.key.clone()),
        SchemaOp::CreateAttributeSet(s) => ("attribute set", s.key.clone()),
        SchemaOp::CreateStateModel(m) => ("state model", m.key.clone()),
        SchemaOp::AddTransition(t) => ("transition", t.key.clone()),
        SchemaOp::CreateNodeType(n) => ("node type", n.key.clone()),
        SchemaOp::CreateIndex(i) => ("index", i.key.clone()),
        SchemaOp::CreateRule(r) => ("rule", r.key.clone()),
        SchemaOp::CreateRole(r) => ("role", r.key.clone()),
        SchemaOp::AddState { state, .. } => ("state", state.key.clone()),
        SchemaOp::AddEnumValue { value, .. } => ("enum value", value.clone()),
        _ => return None,
    };
    Some(made)
}

fn in_live(catalog: &Catalog, namespace: &str, key: &Key) -> bool {
    match namespace {
        "graph" => catalog.graphs.contains_key(key),
        "enum" => catalog.enums.contains_key(key),
        "record type" => catalog.records.contains_key(key),
        "key type" => catalog.key_types.contains_key(key),
        "attribute" => catalog.attributes.contains_key(key),
        "attribute set" => catalog.attr_sets.contains_key(key),
        "state model" => catalog.state_models.contains_key(key),
        "transition" => catalog.transitions.contains_key(key),
        "node type" => catalog.node_types.contains_key(key),
        "index" => catalog.indices.contains_key(key),
        "rule" => catalog.rules.contains_key(key),
        "role" => catalog.roles.contains_key(key),
        // A state belongs to its model: it is live when any model holds it.
        "state" => catalog
            .state_models
            .values()
            .any(|model| model.states.iter().any(|state| &state.key == key)),
        _ => false,
    }
}

/// The op as a name: its verb and object, for a sentence about it.
fn what(op: &SchemaOp) -> String {
    let (verb, object) = describe(op);
    format!("{verb} {object}")
}

/// What an op adds or removes, by kind.
fn effect(op: &SchemaOp) -> Vec<(&'static str, i64)> {
    match op {
        SchemaOp::CreateGraph(_) => vec![("graph", 1)],
        SchemaOp::DropGraph { .. } => vec![("graph", -1)],
        SchemaOp::CreateEnum(_) => vec![("enum", 1)],
        SchemaOp::AddEnumValue { .. } => vec![("enum value", 1)],
        SchemaOp::RemoveEnumValue { .. } => vec![("enum value", -1)],
        SchemaOp::CreateRecord(_) => vec![("record type", 1)],
        SchemaOp::CreateKeyType(_) => vec![("key type", 1)],
        SchemaOp::CreateAttribute(_) => vec![("attribute", 1)],
        SchemaOp::RemoveAttribute { .. } => vec![("attribute", -1)],
        SchemaOp::CreateAttributeSet(_) => vec![("attribute set", 1)],
        SchemaOp::CreateStateModel(m) => vec![("state model", 1), ("state", m.states.len() as i64)],
        SchemaOp::AddState { .. } => vec![("state", 1)],
        SchemaOp::RemoveState { .. } => vec![("state", -1)],
        SchemaOp::AddTransition(_) => vec![("transition", 1)],
        SchemaOp::CreateNodeType(_) => vec![("node type", 1)],
        SchemaOp::CreateIndex(_) => vec![("index", 1)],
        SchemaOp::DropIndex { .. } => vec![("index", -1)],
        SchemaOp::CreateRule(_) => vec![("rule", 1)],
        SchemaOp::RemoveRule { .. } => vec![("rule", -1)],
        SchemaOp::CreateRole(_) => vec![("role", 1)],
        SchemaOp::GrantOp(_) => vec![("grant", 1)],
        SchemaOp::Revoke { .. } => vec![("grant", -1)],
        _ => Vec::new(),
    }
}

// -- the way out ------------------------------------------------------------------

/// Why the catalog refused the op, and the way out — from the refusal's
/// kind, and from the live reference (`r13`) where one is named.
fn remedy(op: &SchemaOp, kind: Option<&SchemaError>, r13: Option<&str>) -> (String, String) {
    let (namespace, key) = creates(op).unzip();
    let what = key.map_or_else(
        || "this op".to_string(),
        |key| format!("the {} `{key}`", namespace.unwrap_or("definition")),
    );
    remedy_for(kind, r13, what)
}

/// [`remedy`] for a named thing: an op's own, or the catalog as a whole.
fn remedy_for(kind: Option<&SchemaError>, r13: Option<&str>, what: String) -> (String, String) {
    match kind {
        Some(SchemaError::AlreadyExists { namespace, key }) => (
            format!("{what} is already there: {namespace} `{key}` exists in the live catalog"),
            "nothing is applied twice: drop the line, or change what it declares with an alter op".to_string(),
        ),
        Some(SchemaError::NotFound { namespace, key }) => (
            format!("the {namespace} `{key}` this op names is not declared"),
            "declare it on a line above — or fix the name".to_string(),
        ),
        Some(SchemaError::UnresolvedSetMember { set, attr }) => (
            format!("the set `{set}` names the attribute `{attr}`, which is not declared"),
            format!("declare it on a line above — `attr create {attr} <type>` — or fix the name"),
        ),
        Some(SchemaError::UnresolvedMonotonicity { rule, attr }) => (
            format!("the rule `{rule}` orders the attribute `{attr}`, which declares no monotonicity"),
            format!(
                "declare the attribute with one — `attr create {attr} <type> --monotonicity increasing`, or `decreasing` — on the line that creates it, or compare something else"
            ),
        ),
        Some(SchemaError::R13InUse) => (
            format!(
                "something live still uses {what}{}",
                r13.map_or_else(String::new, |r13| format!(" ({r13})"))
            ),
            "deprecate it, drain what uses it, then remove — or remove the reference first".to_string(),
        ),
        Some(SchemaError::Deprecated { namespace, key }) => (
            format!(
                "the {namespace} `{key}` is deprecated: new use is refused, what exists is untouched"
            ),
            "use its replacement — or remove the deprecation".to_string(),
        ),
        Some(SchemaError::FinalizingMissingTerminal { key, .. }) => (
            format!("the finalizing model `{key}` declares no final state"),
            "give it one — `done@success` or `failed@failure`".to_string(),
        ),
        Some(SchemaError::EndlessHasTerminal { key }) => (
            format!(
                "the endless model `{key}` declares a final state, and an endless one has none"
            ),
            "drop the `@success` or `@failure` mark — or make the model finalizing".to_string(),
        ),
        Some(SchemaError::InitialStateInvalid { key, state }) => (
            format!("the model `{key}` starts at `{state}`, which is not one of its states"),
            "name one of the model's states as `--initial`".to_string(),
        ),
        Some(SchemaError::MachineOnlyActorSet { key }) => (
            format!("the engine-only transition `{key}` names an actor"),
            "drop `--actor` — or name one if a human or an agent fires it".to_string(),
        ),
        Some(SchemaError::BackwardRank { model, from, to, .. }) => (
            format!(
                "in the finalizing model `{model}`, `{from}` ranks above `{to}`: a transition never goes back"
            ),
            "reverse the transition — or make the model endless".to_string(),
        ),
        Some(SchemaError::TypeCycle { key }) => (
            format!("the node type `{key}` is its own ancestor"),
            "fix `--parent`: a type cannot sit under itself".to_string(),
        ),
        Some(SchemaError::SelectBranchNeedsInvoker { transition, .. }) => (
            format!("the transition `{transition}` reads a chosen branch, and nothing invokes it"),
            "give the transition an `--actor` — or drop `select_branch`".to_string(),
        ),
        Some(SchemaError::MixedSet { key }) => (
            format!("the set `{key}` mixes scalar and vector attributes"),
            "a set holds one kind: split it into a scalar set and a table set".to_string(),
        ),
        Some(SchemaError::FinalizingCycle { model }) => (
            format!("the finalizing model `{model}` loops"),
            "break the loop — or make the model endless".to_string(),
        ),
        Some(SchemaError::UnreachableState { model, state }) => (
            format!("no transition reaches the state `{state}` of the model `{model}`"),
            "add a transition into it — or drop the state".to_string(),
        ),
        Some(e @ (SchemaError::InvalidKey(_) | SchemaError::DisplayName(_))) => (
            format!("{what} is not a key or a name the grammar takes: {e}"),
            "keys match `^[a-z][a-z0-9_]{0,63}$` and a display name has a length: fix it on this line".to_string(),
        ),
        Some(other) => (
            format!("{what} is refused: {other}"),
            "the refusal names what is wrong: fix it on this line".to_string(),
        ),
        None => (
            format!("{what} is refused"),
            "the catalog gives no reason".to_string(),
        ),
    }
}

// -- how a plan is shown ----------------------------------------------------------

/// How a plan is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// One row per op: what a script reads.
    Compact,
    /// Each op with what it uses, the way out of every refusal, the net
    /// effect and the advisories.
    Verbose,
    /// A sentence per op, from the same narrations.
    Explain,
}

impl Shape {
    /// What `--format` and `--explain` ask for. Without either, a person at
    /// a terminal reads the verbose plan and a script reads the compact one.
    pub fn choose(format: Option<&str>, explain: bool, on_terminal: bool) -> Result<Self, String> {
        let shape = match format {
            Some("compact") => Self::Compact,
            Some("verbose") => Self::Verbose,
            Some(other) => {
                return Err(format!(
                    "`--format {other}` is not a shape of a plan; it takes compact or verbose"
                ));
            }
            None if explain || on_terminal => Self::Verbose,
            None => Self::Compact,
        };
        if explain && shape == Self::Compact {
            return Err(
                "`with explain` and `in compact` ask for two outputs: one of them".to_string(),
            );
        }
        Ok(if explain { Self::Explain } else { shape })
    }
}

/// Write the narrations, the net effect and the advisories in the stream's
/// format: a table a person reads, or the records an agent reads.
pub fn show(
    narrations: &[Narration],
    net: &NetEffect,
    advisories: &[Advisory],
    shape: Shape,
    out: &mut crate::output::Out,
) {
    if out.is_json() {
        for narration in narrations {
            out.record(&[
                ("kind", serde_json::json!("op")),
                ("op", serde_json::json!(narration.op_index + 1)),
                ("act", serde_json::json!(narration.verb)),
                ("what", serde_json::json!(narration.object)),
                ("uses", serde_json::json!(narration.uses)),
                ("accepted", serde_json::json!(narration.verdict.accepted())),
                (
                    "reason",
                    narration
                        .verdict
                        .reason()
                        .map_or(serde_json::Value::Null, |reason| serde_json::json!(reason)),
                ),
                (
                    "fix",
                    narration
                        .verdict
                        .fix()
                        .map_or(serde_json::Value::Null, |fix| serde_json::json!(fix)),
                ),
            ]);
        }
        let changes: serde_json::Map<String, serde_json::Value> = net
            .changes
            .iter()
            .map(|(kind, delta)| (kind.clone(), serde_json::json!(delta)))
            .collect();
        out.record(&[
            ("kind", serde_json::json!("net_effect")),
            ("accepted", serde_json::json!(net.accepted)),
            ("refused", serde_json::json!(net.refused)),
            ("changes", serde_json::Value::Object(changes)),
        ]);
        show_advisories(advisories, out);
        return;
    }
    match shape {
        Shape::Explain => {
            for line in explain(narrations, net, advisories).lines() {
                out.note(line);
            }
        }
        Shape::Verbose => {
            let rows: Vec<Vec<crate::output::Dual>> = narrations
                .iter()
                .map(|narration| {
                    vec![
                        (narration.op_index + 1).into(),
                        narration.intent().into(),
                        narration.uses.join(", ").into(),
                        if narration.verdict.accepted() {
                            "accepted".into()
                        } else {
                            "refused".into()
                        },
                    ]
                })
                .collect();
            // Rows where they fit the width; cards where they do not
            // (`engineering/TERMINAL-PRESENTATION.md` §9). Without a width — a
            // pipe, a file — the rows stand as ever.
            let data: Vec<Vec<String>> = rows
                .iter()
                .map(|row| row.iter().map(|cell| cell.1.clone()).collect())
                .collect();
            let (layout, _) =
                crate::present::fit(&["op", "what", "uses", "verdict"], &data, out.width());
            if let (Some(width), false) = (out.width(), layout == crate::present::Layout::Aligned) {
                let numbers: Vec<String> = narrations
                    .iter()
                    .map(|narration| (narration.op_index + 1).to_string())
                    .collect();
                let number_width = numbers.last().map(|n| n.len()).unwrap_or(1);
                for ((narration, number), row) in narrations.iter().zip(&numbers).zip(&data) {
                    let status = if narration.verdict.accepted() {
                        "accepted".to_string()
                    } else {
                        format!(
                            "refused — {}",
                            narration.verdict.reason().unwrap_or_default()
                        )
                    };
                    let description: Vec<(&str, String)> = if narration.uses.is_empty() {
                        Vec::new()
                    } else {
                        vec![("uses", row[2].clone())]
                    };
                    let way_out = (!narration.verdict.accepted())
                        .then(|| narration.verdict.fix().unwrap_or_default())
                        .filter(|fix| !fix.is_empty());
                    for line in crate::present::card(
                        number,
                        number_width,
                        &row[1],
                        &status,
                        &description,
                        way_out,
                        width,
                    ) {
                        out.note(&line);
                    }
                }
            } else {
                out.table(&["op", "what", "uses", "verdict"], &rows);
                for narration in narrations.iter().filter(|n| !n.verdict.accepted()) {
                    out.note(&format!(
                        "op {}: {}",
                        narration.op_index + 1,
                        narration.verdict.reason().unwrap_or_default()
                    ));
                    out.note(&format!(
                        "    the way out: {}",
                        narration.verdict.fix().unwrap_or_default()
                    ));
                }
            }
            out.note("");
            out.note_wrapped(&format!(
                "net effect: {} — {} of {} op(s) accepted{}",
                net.text(),
                net.accepted,
                net.accepted + net.refused,
                if net.refused > 0 {
                    "; a refused op applies nothing — the txn is atomic"
                } else {
                    ""
                }
            ));
            if !advisories.is_empty() {
                out.note("");
                out.note("advisories — they never block:");
                for advisory in advisories {
                    out.note_wrapped(&format!(
                        "{}  {}  `{}`",
                        advisory.id.name(),
                        advisory.severity,
                        advisory.key
                    ));
                    out.note_wrapped(&format!("    {}", advisory.reason));
                    out.note_wrapped(&format!("    the fix: {}", advisory.fix));
                }
            }
        }
        Shape::Compact => {}
    }
}

/// The advisories as the records an agent reads.
pub fn show_advisories(advisories: &[Advisory], out: &mut crate::output::Out) {
    for advisory in advisories {
        out.record(&[
            ("kind", serde_json::json!("advisory")),
            ("id", serde_json::json!(advisory.id.name())),
            ("severity", serde_json::json!(advisory.severity.name())),
            ("key", serde_json::json!(advisory.key.to_string())),
            ("reason", serde_json::json!(advisory.reason)),
            ("fix", serde_json::json!(advisory.fix)),
        ]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use icelatte_schema::entities::{
        AttributeDef, AttributeSet, GraphSchema, Monotonicity, NamedRule, PredicateForm, SetKind,
        State, StateModel,
    };
    use icelatte_schema::txn::SchemaState;
    use icelatte_schema::{advisor, entities};

    fn key(text: &str) -> Key {
        Key::parse(text).expect("a key")
    }

    fn graph() -> SchemaOp {
        SchemaOp::CreateGraph(GraphSchema {
            key: key("pm"),
            display_name: "Project management".to_string(),
            created_at_us: 0,
        })
    }

    fn attribute(name: &str, attr_type: AttrType) -> SchemaOp {
        SchemaOp::CreateAttribute(AttributeDef {
            key: key(name),
            attr_type,
            required: name == "rank",
            default: None,
            codec_override: None,
            monotonicity: Monotonicity::None,
            write_scope: None,
            unique: icelatte_schema::entities::UniqueScope::None,
        })
    }

    fn set(name: &str, members: &[&str]) -> SchemaOp {
        SchemaOp::CreateAttributeSet(AttributeSet {
            key: key(name),
            kind: SetKind::ScalarSet,
            members: members.iter().map(|m| key(m)).collect(),
            write_scope: None,
        })
    }

    /// A plan the catalog takes whole: a graph, an enum, two attributes and
    /// the set that holds them.
    fn clean_ops() -> Vec<SchemaOp> {
        vec![
            graph(),
            SchemaOp::CreateEnum(entities::EnumType {
                key: key("prio"),
                values: vec![key("low"), key("high")],
            }),
            attribute("rank", AttrType::Enum(key("prio"))),
            attribute("title", AttrType::Scalar(entities::ScalarType::String)),
            set("meta", &["rank", "title"]),
        ]
    }

    /// The same, with the set naming an attribute no line declared.
    fn gapped_ops() -> Vec<SchemaOp> {
        vec![
            graph(),
            SchemaOp::CreateEnum(entities::EnumType {
                key: key("prio"),
                values: vec![key("low"), key("high")],
            }),
            attribute("rank", AttrType::Enum(key("prio"))),
            set("meta", &["rank", "notes"]),
        ]
    }

    fn read(ops: &[SchemaOp], live: &Catalog) -> (Vec<Narration>, Vec<Answer>) {
        let (local, _) = SchemaState::new(live.clone()).plan_staged(ops);
        let answers: Vec<Answer> = local
            .iter()
            .map(|result| Answer {
                op_index: result.op_index,
                accepted: result.accepted,
                error: result.error.as_ref().map(ToString::to_string),
                r13: result.r13.as_ref().map(ToString::to_string),
            })
            .collect();
        (narrate(ops, &answers, &local, live), answers)
    }

    #[test]
    fn every_op_is_worded_with_what_it_uses_and_where_that_is() {
        let ops = clean_ops();
        let (narrations, answers) = read(&ops, &Catalog::fresh());
        assert_eq!(
            narrations.len(),
            ops.len(),
            "one per op, none trailing: the plan compiles"
        );
        assert!(answers.iter().all(|answer| answer.accepted));
        assert_eq!(
            narrations[0].intent(),
            "create the graph `pm` — \"Project management\""
        );
        assert_eq!(
            narrations[0].sentence(),
            "creates the graph `pm` — \"Project management\""
        );
        assert_eq!(narrations[0].uses, Vec::<String>::new());
        assert_eq!(
            narrations[2].uses,
            ["enum `prio` (op 2)"],
            "a cross-reference into the plan itself"
        );
        assert_eq!(
            narrations[2].intent(),
            "create the attribute `rank` (enum:prio), required"
        );
        assert_eq!(
            narrations[3].intent(),
            "create the attribute `title` (string)"
        );
        assert_eq!(
            narrations[4].uses,
            ["attribute `rank` (op 3)", "attribute `title` (op 4)"]
        );
        assert_eq!(
            narrations[4].intent(),
            "create the scalar set `meta` of `rank`, `title`"
        );
        for narration in &narrations {
            assert_eq!(narration.verdict, Verdict::Accepted);
        }
    }

    #[test]
    fn a_set_naming_an_undeclared_attribute_is_seen_before_the_whole_is_refused() {
        let ops = gapped_ops();
        let (narrations, answers) = read(&ops, &Catalog::fresh());
        // The catalog takes the op and refuses the txn at its compile.
        assert!(answers[..4].iter().all(|answer| answer.accepted));
        assert_eq!(answers.len(), 5, "the trailing verdict");
        assert_eq!(narrations.len(), 5);
        assert_eq!(
            narrations[3].uses,
            [
                "attribute `rank` (op 3)",
                "attribute `notes` (declared by no line above)"
            ],
            "the plan itself says what no line declares"
        );
        assert_eq!(
            narrations[3].verdict,
            Verdict::Accepted,
            "and the verdict stays the catalog's"
        );
        let Verdict::Refused { reason, fix } = &narrations[4].verdict else {
            panic!("the whole is refused: {:?}", narrations[4]);
        };
        assert_eq!(
            narrations[4].intent(),
            "compile the catalog as the plan would leave it"
        );
        assert_eq!(
            reason,
            "the catalog as a whole would not compile — the set `meta` names the attribute `notes`, which is not declared"
        );
        assert_eq!(
            fix,
            "declare it on a line above — `attr create notes <type>` — or fix the name"
        );
        let net = net_effect(&narrations, &ops);
        assert_eq!((net.accepted, net.refused), (4, 1));
        assert_eq!(
            net.text(),
            "+1 graph, +1 enum, +1 attribute, +1 attribute set"
        );
        let text = explain(&narrations, &net, &[]);
        assert!(
            text.contains(
                "Op 4 creates the scalar set `meta` of `rank`, `notes`. Accepted. It uses"
            ),
            "{text}"
        );
        assert!(text.contains("Op 5 compiles the catalog as the plan would leave it. Refused: the catalog as a whole would not compile — the set `meta`"), "{text}");
    }

    #[test]
    fn a_refusal_says_why_and_the_way_out_from_its_kind() {
        let ops = vec![
            graph(),
            attribute("amount", AttrType::Scalar(entities::ScalarType::I64)),
            SchemaOp::CreateRule(NamedRule {
                key: key("amount_gte_10"),
                form: PredicateForm::AttrCmp {
                    attr: key("amount"),
                    op: entities::CmpOp::Gte,
                    value: icelatte_core::value::Value::I64(10),
                },
            }),
            graph(),
        ];
        let (narrations, answers) = read(&ops, &Catalog::fresh());
        // The rule is taken op by op and the txn refused at its compile; the
        // second graph is refused as it stands.
        assert_eq!(
            answers.iter().map(|a| a.accepted).collect::<Vec<_>>(),
            [true, true, true, false, false]
        );
        assert_eq!(
            narrations[2].uses,
            ["attribute `amount` (op 2)"],
            "a rule over the attribute the line above declared"
        );
        assert_eq!(narrations[2].verdict, Verdict::Accepted);
        assert_eq!(
            narrations[3].verdict,
            Verdict::Refused {
                reason: "the graph `pm` is already there: graph `pm` exists in the live catalog".to_string(),
                fix: "nothing is applied twice: drop the line, or change what it declares with an alter op".to_string(),
            },
            "already there is said first-class"
        );
        assert!(narrations[3].uses.is_empty(), "a graph uses nothing");
        assert_eq!(
            narrations[4].verdict,
            Verdict::Refused {
                reason: "the catalog as a whole would not compile — the rule `amount_gte_10` orders the attribute `amount`, which declares no monotonicity".to_string(),
                fix: "declare the attribute with one — `attr create amount <type> --monotonicity increasing`, or `decreasing` — on the line that creates it, or compare something else".to_string(),
            },
            "the compile refusal carries the kind's own way out"
        );
        let net = net_effect(&narrations, &ops);
        assert_eq!((net.accepted, net.refused), (3, 2));
        assert_eq!(
            net.text(),
            "+1 graph, +1 attribute, +1 rule",
            "the rule is taken op by op: it counts, though the txn is refused as a whole"
        );
    }

    #[test]
    fn a_refusal_the_schema_alone_does_not_make_names_the_live_catalog() {
        let mut live = Catalog::fresh();
        live.attributes.insert(
            key("title"),
            AttributeDef {
                key: key("title"),
                attr_type: AttrType::Scalar(entities::ScalarType::String),
                required: false,
                default: None,
                codec_override: None,
                monotonicity: Monotonicity::None,
                write_scope: None,
                unique: icelatte_schema::entities::UniqueScope::None,
            },
        );
        let ops = vec![SchemaOp::RemoveAttribute {
            attr_key: key("title"),
        }];
        // The schema alone takes the op: what refuses it is a live cell.
        let local = vec![OpResult {
            op_index: 0,
            accepted: true,
            error: None,
            r13: None,
        }];
        let answers = vec![Answer {
            op_index: 0,
            accepted: false,
            error: Some("R13_IN_USE: 3 live cells hold it".to_string()),
            r13: Some("nodes/42/cells/title".to_string()),
        }];
        let narrations = narrate(&ops, &answers, &local, &live);
        assert_eq!(
            narrations[0].verdict,
            Verdict::Refused {
                reason: "remove the attribute `title`: R13_IN_USE: 3 live cells hold it".to_string(),
                fix: "something live still uses it (nodes/42/cells/title): deprecate it, drain what uses it, then remove".to_string(),
            }
        );
        assert_eq!(narrations[0].uses, ["attribute `title` (live)"]);
        // Without a live reference named, the way out is the refusal's own.
        let answers = vec![Answer {
            op_index: 0,
            accepted: false,
            error: None,
            r13: None,
        }];
        assert_eq!(
            narrate(&ops, &answers, &local, &live)[0].verdict,
            Verdict::Refused {
                reason: "remove the attribute `title`: refused by the live catalog".to_string(),
                fix: "the refusal names what is wrong in the data: fix that, or change the op"
                    .to_string(),
            }
        );
    }

    #[test]
    fn a_state_model_and_its_transitions_are_worded_with_what_they_use() {
        let mut ops = clean_ops();
        ops.push(SchemaOp::CreateStateModel(StateModel {
            key: key("flow"),
            class: entities::ModelClass::Finalizing,
            states: vec![
                State {
                    key: key("open"),
                    name: "open".to_string(),
                    success_terminal: false,
                    failure_terminal: false,
                },
                State {
                    key: key("done"),
                    name: "done".to_string(),
                    success_terminal: true,
                    failure_terminal: false,
                },
            ],
            initial: key("open"),
        }));
        ops.push(SchemaOp::AddTransition(entities::Transition {
            key: key("finish"),
            model: key("flow"),
            from: key("open"),
            to: key("done"),
            requirements: Vec::new(),
            actors: vec![entities::ActorClass::Human],
            payload_type: None,
            timing: entities::TransitionTiming {
                lag_ms: Some(500),
                ..Default::default()
            },
            effects: Vec::new(),
        }));
        ops.push(SchemaOp::CreateKeyType(entities::KeyTypeDef {
            key: key("ordinal"),
            density: entities::Density::Dense,
            axis: entities::AxisKind::Ordinal,
        }));
        ops.push(SchemaOp::CreateNodeType(entities::NodeType {
            key: key("task"),
            display_name: "Task".to_string(),
            parent_type: None,
            state_model: key("flow"),
            attribute_sets: vec![key("meta")],
            key_type: key("ordinal"),
            state_locks: Vec::new(),
        }));
        let (narrations, answers) = read(&ops, &Catalog::fresh());
        assert_eq!(answers.len(), 9, "eight ops, and no trailing verdict");
        assert!(answers.iter().all(|answer| answer.accepted), "{answers:?}");
        assert_eq!(
            narrations[5].intent(),
            "create the finalizing model `flow` of `open`, `done@success`, starting at `open`"
        );
        assert_eq!(
            narrations[6].intent(),
            "create the transition `finish` (`open` → `done` in the model `flow`; lag 500 ms; human)"
        );
        assert_eq!(
            narrations[6].uses,
            [
                "state model `flow` (op 6)",
                "state `open` (op 6)",
                "state `done` (op 6)"
            ],
            "a state's place is its model's line, said by what the plan declares of models"
        );
        assert_eq!(
            narrations[8].intent(),
            "create the node type `task` — \"Task\"; the model `flow`, the key type `ordinal`, the sets `meta`"
        );
        assert_eq!(
            narrations[8].uses,
            [
                "state model `flow` (op 6)",
                "key type `ordinal` (op 8)",
                "attribute set `meta` (op 5)"
            ],
            "the key type the plan declares"
        );
        let net = net_effect(&narrations, &ops);
        assert_eq!(
            net.text(),
            "+1 graph, +1 key type, +1 enum, +2 attributes, +1 attribute set, +1 state model, +2 states, +1 transition, +1 node type"
        );
    }

    #[test]
    fn the_explanation_is_worded_from_the_same_narrations() {
        let ops = gapped_ops();
        let (narrations, _) = read(&ops, &Catalog::fresh());
        let net = net_effect(&narrations, &ops);
        let advisory = Advisory {
            id: advisor::AdvisoryId::SetUnbound,
            severity: advisor::Severity::Warn,
            key: key("meta"),
            reason: "the attribute set `meta` is declared and no node type carries it".to_string(),
            fix: "attach it to a node type".to_string(),
        };
        let text = explain(&narrations, &net, std::slice::from_ref(&advisory));
        let shown: Vec<&str> = text.lines().collect();
        #[rustfmt::skip]
        const EXPECTED: [&str; 9] = [
            "Op 1 creates the graph `pm` — \"Project management\". Accepted.",
            "Op 2 creates the enum `prio` of `low`, `high`. Accepted.",
            "Op 3 creates the attribute `rank` (enum:prio), required. Accepted. It uses enum `prio` (op 2).",
            "Op 4 creates the scalar set `meta` of `rank`, `notes`. Accepted. It uses attribute `rank` (op 3), attribute `notes` (declared by no line above).",
            "Op 5 compiles the catalog as the plan would leave it. Refused: the catalog as a whole would not compile — the set `meta` names the attribute `notes`, which is not declared.",
            "  The way out: declare it on a line above — `attr create notes <type>` — or fix the name.",
            "In all, 4 of 5 op(s) accepted; the plan would change: +1 graph, +1 enum, +1 attribute, +1 attribute set; a refused op applies nothing — the txn is atomic.",
            "Advisories — they never block:",
            "ADV-SET-UNBOUND (warn) on `meta`: the attribute set `meta` is declared and no node type carries it The fix: attach it to a node type",
        ];
        for (at, (left, right)) in shown.iter().zip(EXPECTED).enumerate() {
            assert_eq!(left.as_bytes(), right.as_bytes(), "line {at}: {left:?}");
        }
        assert_eq!(shown, EXPECTED);
        // What the table says and what the prose say is one verdict.
        for narration in &narrations {
            let line = shown
                .iter()
                .find(|line| line.starts_with(&format!("Op {} ", narration.op_index + 1)))
                .expect("a sentence per op");
            assert_eq!(
                line.contains("Refused:"),
                !narration.verdict.accepted(),
                "{line}"
            );
            assert!(line.contains(&narration.sentence()), "{line}");
            if let Some(reason) = narration.verdict.reason() {
                assert!(line.contains(reason), "{line}");
            }
        }
    }

    #[test]
    fn a_shape_is_chosen_for_a_person_or_a_script_and_never_two_outputs() {
        assert_eq!(Shape::choose(None, false, true), Ok(Shape::Verbose));
        assert_eq!(Shape::choose(None, false, false), Ok(Shape::Compact));
        assert_eq!(
            Shape::choose(Some("compact"), false, true),
            Ok(Shape::Compact)
        );
        assert_eq!(
            Shape::choose(Some("verbose"), false, false),
            Ok(Shape::Verbose)
        );
        assert_eq!(Shape::choose(None, true, false), Ok(Shape::Explain));
        assert_eq!(
            Shape::choose(Some("verbose"), true, true),
            Ok(Shape::Explain)
        );
        assert!(Shape::choose(Some("compact"), true, false).is_err());
        assert!(Shape::choose(Some("terse"), false, true).is_err());
        assert_eq!(
            NetEffect {
                accepted: 0,
                refused: 0,
                changes: vec![
                    ("index".to_string(), -2),
                    ("graph".to_string(), 1),
                    ("role".to_string(), 3)
                ],
            }
            .text(),
            "-2 indices, +1 graph, +3 roles"
        );
        assert_eq!(
            NetEffect {
                accepted: 0,
                refused: 0,
                changes: Vec::new(),
            }
            .text(),
            "nothing"
        );
    }

    #[test]
    fn the_records_an_agent_reads_carry_the_same_facts() {
        use crate::output::{Format, Out};
        let ops = gapped_ops();
        let (narrations, _) = read(&ops, &Catalog::fresh());
        let net = net_effect(&narrations, &ops);
        let advisory = Advisory {
            id: advisor::AdvisoryId::SetUnbound,
            severity: advisor::Severity::Warn,
            key: key("meta"),
            reason: "no node type carries it".to_string(),
            fix: "attach it to a node type".to_string(),
        };
        let mut out = Out::new(Format::Json);
        show(
            &narrations,
            &net,
            std::slice::from_ref(&advisory),
            Shape::Verbose,
            &mut out,
        );
        let text = out.finish();
        let lines: Vec<serde_json::Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).expect("json"))
            .collect();
        assert_eq!(lines.len(), narrations.len() + 2);
        assert_eq!(lines[2]["uses"], serde_json::json!(["enum `prio` (op 2)"]));
        assert_eq!(lines[2]["act"], "create");
        assert_eq!(lines[4]["accepted"], false);
        assert!(
            lines[4]["reason"]
                .as_str()
                .expect("reason")
                .contains("`notes`")
        );
        assert!(
            lines[3]["fix"].is_null(),
            "an accepted op has no way out to name"
        );
        assert_eq!(
            lines[5],
            serde_json::json!({"accepted": 4, "changes": {"attribute": 1, "attribute set": 1, "enum": 1, "graph": 1}, "kind": "net_effect", "refused": 1})
        );
        assert_eq!(
            lines[6],
            serde_json::json!({"fix": "attach it to a node type", "id": "ADV-SET-UNBOUND", "key": "meta", "kind": "advisory", "reason": "no node type carries it", "severity": "warn"})
        );
        // The same records whether a person asked for prose or not.
        let mut explained = Out::new(Format::Json);
        show(
            &narrations,
            &net,
            std::slice::from_ref(&advisory),
            Shape::Explain,
            &mut explained,
        );
        assert_eq!(explained.finish(), text);
        let mut table = Out::new(Format::Text);
        show(&narrations, &net, &[], Shape::Verbose, &mut table);
        let table = table.finish();
        assert!(table.contains("net effect: +1 graph, +1 enum, +1 attribute, +1 attribute set — 4 of 5 op(s) accepted"), "{table}");
        assert!(
            table.contains("the way out: declare it on a line above — `attr create notes <type>`"),
            "{table}"
        );
        let mut prose = Out::new(Format::Text);
        show(&narrations, &net, &[], Shape::Explain, &mut prose);
        assert_eq!(prose.finish(), explain(&narrations, &net, &[]));
        let mut compact = Out::new(Format::Text);
        show(&narrations, &net, &[], Shape::Compact, &mut compact);
        assert_eq!(
            compact.finish(),
            "",
            "the compact table is written by the command, from its rows"
        );
    }
}
