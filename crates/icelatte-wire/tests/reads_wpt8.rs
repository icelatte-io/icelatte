//! T-406 — the read plane at the codec (SPEC-02 §8, §12.13): WPT-8.3's
//! codec half — a cursor's Arrow schema is identical across its pages and
//! the pages concatenate without a gap — and a `DATA_ARROW` frame through
//! the frame codec. The live halves (WPT-8.1, 8.2, 8.4 over sockets) are
//! `icelatte`'s `reads` tests.

use arrow::array::AsArray;
use arrow::array::types::{Float64Type, Int64Type, UInt64Type};
use icelatte_core::value::Value;
use icelatte_schema::key::Key;
use icelatte_tx::read::{Batch, CellRow, CellType, ColumnSchema};
use icelatte_wire::arrow::{ArrowFrame, column_batch, read_stream, stream};
use icelatte_wire::commands::codes;
use icelatte_wire::frame::{Frame, FrameType, parse_frame};
use icelatte_wire::reads::{self, ArrowMeta, Options, arrow_header, read_tags};
use icelatte_wire::tlv::TlvMap;

/// The test's naming: a slot names the reference whose low 32 bits it is.
fn names(slot: u32) -> Result<icelatte_core::ids::NodeRef, icelatte_wire::arrow::PayloadError> {
    Ok(icelatte_core::ids::NodeRef::from_random_bits(u128::from(
        slot,
    )))
}

/// The test's resolver: a reference is itself; an address names none.
fn resolve(
    handle: &icelatte_wire::handle::Handle,
) -> Result<icelatte_core::ids::NodeRef, icelatte_wire::commands::CommandError> {
    match handle {
        icelatte_wire::handle::Handle::Reference(r) => Ok(*r),
        icelatte_wire::handle::Handle::Address(a) => Err(icelatte_wire::commands::CommandError {
            code: icelatte_wire::commands::codes::NOT_FOUND,
            hint: format!("no node has the address `{a}`"),
            detail: String::new(),
        }),
    }
}

/// The slot a 16-byte reference names under the test's naming: its low 32 bits.
fn named_slot(reference: &[u8]) -> u32 {
    let bytes = <[u8; 16]>::try_from(reference).expect("16 bytes");
    u32::try_from(u128::from_be_bytes(bytes) & 0xFFFF_FFFF).expect("a slot")
}

fn key(s: &str) -> Key {
    Key::parse(s).expect("a key")
}

fn page(rows: Vec<CellRow>, remaining: bool) -> Batch {
    Batch {
        schema: ColumnSchema {
            attr: key("temp"),
            value_type: "vector<f64>".into(),
            vector: true,
            cell: CellType::Scalar(icelatte_schema::entities::ScalarType::F64),
        },
        rows,
        remaining,
    }
}

fn rows(from: u64, to: u64) -> Vec<CellRow> {
    (from..to)
        .map(|k| CellRow {
            node: 4,
            attr: icelatte_core::ids::AttrId(3),
            k,
            lsn: k + 1,
            value: Value::F64(k as f64 / 10.0),
        })
        .collect()
}

/// WPT-8.3 (codec): one cursor, three pages — the schema is byte-identical
/// in every page, the rows come in one ascending `(node, k)` sequence, and
/// the pages concatenate to exactly the column: no duplicate, no loss.
#[test]
fn wpt_8_3_the_schema_is_stable_across_a_cursors_pages() {
    let whole = rows(0, 2500);
    let pages = [
        page(rows(0, 1000), true),
        page(rows(1000, 2000), true),
        page(rows(2000, 2500), false),
    ];
    let mut schemas = Vec::new();
    let mut back: Vec<(u32, u64, f64)> = Vec::new();
    for page in &pages {
        let batch = column_batch(page, &names).expect("the batch");
        let schema = batch.schema();
        let names: Vec<&str> = schema.fields().iter().map(|f| f.name().as_str()).collect();
        assert_eq!(names, vec!["node_id", "k", "temp", "lsn"]);
        schemas.push(schema.metadata().get("icelatte.kind").cloned());
        let bytes = stream(&batch).expect("ipc");
        let read = read_stream(&bytes).expect("the batches");
        assert_eq!(read.len(), 1);
        let read = &read[0];
        assert_eq!(read.schema(), schema, "the stream carries the schema");
        // `node_id` is the node's reference, 16 bytes (SPEC-02 §12.64 (c)).
        assert_eq!(
            read.column(0).data_type(),
            &arrow::datatypes::DataType::FixedSizeBinary(icelatte_wire::arrow::REFERENCE_BYTES)
        );
        let nodes = read.column(0).as_fixed_size_binary();
        let ks = read.column(1).as_primitive::<UInt64Type>();
        let values = read.column(2).as_primitive::<Float64Type>();
        for i in 0..read.num_rows() {
            back.push((named_slot(nodes.value(i)), ks.value(i), values.value(i)));
        }
    }
    assert_eq!(schemas.len(), 3);
    assert!(schemas.windows(2).all(|w| w[0] == w[1]), "stable metadata");
    let expected: Vec<(u32, u64, f64)> = whole
        .iter()
        .map(|r| {
            (
                r.node,
                r.k,
                match r.value {
                    Value::F64(v) => v,
                    _ => unreachable!(),
                },
            )
        })
        .collect();
    assert_eq!(back, expected, "no duplicate, no loss, in order");
    assert!(
        back.windows(2).all(|w| (w[0].1) < (w[1].1)),
        "one ascending (node, k) sequence"
    );
}

/// A `DATA_ARROW` frame is a frame like any other: it crosses the frame
/// codec, and comes apart into its header and its streams.
#[test]
fn a_data_arrow_frame_crosses_the_frame_codec() {
    let batch = column_batch(&page(rows(0, 3), false), &names).expect("the batch");
    let ipc = stream(&batch).expect("ipc");
    let frame = ArrowFrame::one(arrow_header(12, ArrowMeta::EMPTY), ipc);
    let wire = Frame::new(FrameType::DataArrow, frame.encode());
    let bytes = wire.encode();
    let (header, payload) = bytes.split_at(5);
    let back = parse_frame(header[0], payload.to_vec()).expect("the frame back");
    assert_eq!(back.frame_type, FrameType::DataArrow);
    let (header, streams) = ArrowFrame::decode(&back.payload).expect("the payload");
    assert_eq!(header.request_id_value(), Some(12));
    assert_eq!(streams.len(), 1);
    let read = read_stream(streams[0]).expect("the batches");
    assert_eq!(read[0].num_rows(), 3);

    let i64 = Batch {
        schema: ColumnSchema {
            attr: key("n"),
            value_type: "i64".into(),
            vector: false,
            cell: CellType::Scalar(icelatte_schema::entities::ScalarType::I64),
        },
        rows: vec![CellRow {
            node: 1,
            attr: icelatte_core::ids::AttrId(1),
            k: 0,
            lsn: 1,
            value: Value::I64(7),
        }],
        remaining: false,
    };
    let read = read_stream(&stream(&column_batch(&i64, &names).expect("the batch")).expect("ipc"))
        .expect("the batches");
    assert_eq!(read[0].column(2).as_primitive::<Int64Type>().value(0), 7);
}

/// §12.11, §12.27: the read frames' refusals are the registry's codes, and
/// `SCHEMA_READ` is a frame of the read block.
#[test]
fn read_refusals_and_the_schema_read_frame() {
    let mut t = TlvMap::new();
    t.put_u64(0x0001, 1);
    t.put(read_tags::INDEX, vec![reads::INDEX_SHARED_KEY]);
    let err = reads::decode_read(FrameType::CursorOpen, &t, &resolve).expect_err("no key type");
    assert_eq!(err.code, codes::INVALID_KEY);
    assert!(err.hint.contains("key_type"), "{}", err.hint);
    let read =
        reads::decode_read(FrameType::SchemaRead, &TlvMap::new(), &resolve).expect("schema read");
    assert_eq!(read.options, Options::Plain);
    assert!(matches!(
        read.read,
        icelatte_tx::read::Read::SchemaRead { at_epoch: None }
    ));
}

/// WPT-8.7 (`DEC-74`), the codec: `NODE_READ`'s ACK carries the node's path
/// under its own tag; `ALIAS_OF`'s request names one node — a reference or an
/// address, as written — and no node is refused; its ACK carries the alias,
/// or no alias tag at all.
#[test]
fn wpt_8_7_the_path_and_the_alias_ride_their_own_tags() {
    use icelatte_tx::kernel::Address;
    use icelatte_tx::read::{NodeRow, NodeView, Read};
    use icelatte_wire::handle::Handle;

    let view = NodeView {
        node: NodeRow {
            node: 7,
            graph: 1,
            type_code: 1,
            state: 0,
            epoch: 4,
            parent: None,
            type_key: Some(key("project")),
            state_key: None,
        },
        path: "/pm/release/docs".to_string(),
        graph: Some(key("pm")),
        scalars: vec![],
        vectors: vec![],
    };
    let payload =
        reads::node_read_payload(&view, &|slot| names(slot), &view.path).expect("the ACK");
    let ack = TlvMap::decode(&payload).expect("the ACK's TLV");
    assert_eq!(
        ack.get_str(icelatte_wire::handle::address_book::PATH),
        Some("/pm/release/docs"),
        "the path is the payload's own argument"
    );
    assert_eq!(ack.get_str(read_tags::TYPE_KEY), Some("project"));

    // A reference names the node it is.
    let mut request = TlvMap::new();
    request.put(
        read_tags::NODE,
        Handle::Reference(icelatte_core::ids::NodeRef::from_random_bits(7)).encode(),
    );
    assert_eq!(
        reads::decode_read(FrameType::AliasOf, &request, &resolve)
            .expect("the request")
            .read,
        Read::<icelatte_core::ids::NodeRef>::AliasOf {
            node: icelatte_core::ids::NodeRef::from_random_bits(7),
        }
    );
    // An address is carried as it was written, for the kernel to resolve.
    let as_address = |handle: &Handle| -> Result<Address, icelatte_wire::commands::CommandError> {
        Ok(match handle {
            Handle::Address(a) => Address(a.clone()),
            Handle::Reference(r) => Address(r.text()),
        })
    };
    let mut request = TlvMap::new();
    request.put(
        read_tags::NODE,
        Handle::Address("@backlog".to_string()).encode(),
    );
    assert_eq!(
        reads::decode_read(FrameType::AliasOf, &request, &as_address)
            .expect("the request")
            .read,
        Read::<Address>::AliasOf {
            node: Address("@backlog".to_string()),
        }
    );
    // No node named: refused.
    let refused =
        reads::decode_read(FrameType::AliasOf, &TlvMap::new(), &resolve).expect_err("no node");
    assert_eq!(refused.code, codes::INVALID_KEY, "{refused}");
    assert!(refused.hint.contains("node"), "{refused}");

    // The ACK: the alias, or nothing of it.
    let some = TlvMap::decode(&reads::alias_payload(Some("backlog"))).expect("the TLV");
    assert_eq!(
        some.get_str(icelatte_wire::handle::address_book::ALIAS),
        Some("backlog")
    );
    let none = TlvMap::decode(&reads::alias_payload(None)).expect("the TLV");
    assert!(
        none.get_str(icelatte_wire::handle::address_book::ALIAS)
            .is_none()
    );
}
