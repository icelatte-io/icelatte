//! IcelatteDB admin plane: gRPC control plane — health, metrics (Prometheus
//! exposition), `plan_schema_txn` dry-run, storage ops, audit export
//! (SPEC-02 §11). Owns the tonic/tokio stack for its listener (SPEC-02 §12.8).

/// The compiled `proto/admin.proto` (`icelatte.admin.v1`): the services'
/// clients and servers, and their messages.
pub mod pb {
    pub mod icelatte {
        pub mod admin {
            pub mod v1 {
                include!(concat!(env!("OUT_DIR"), "/icelatte.admin.v1.rs"));
            }
        }
    }
}

pub mod server;

pub use server::{
    AdminAnswer, AdminCall, AdminError, AdminOptions, AdminServer, AdminServerError, AdminSource,
    Caller, DatabaseStatus, OpPlan, Plan, StandingCheckpoint,
};
