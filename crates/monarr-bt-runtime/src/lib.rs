#![forbid(unsafe_code)]

pub mod admission;
pub mod control;
pub mod db;
pub mod memory;
pub mod registry;
pub mod storage;

pub use admission::{AdmissionKind, AdmissionSnapshot, SharedAdmissionController};
pub use control::{ControlPlane, McpHttpAuthContext, McpHttpAuthError, McpHttpBridge};
pub use db::{rusqlite, Database, DatabaseOpenOptions, McpAuditRow};
pub use memory::{ContainerMemoryBudget, DEFAULT_HARD_RSS_BYTES, DEFAULT_SOFT_RSS_BYTES, MIB};
pub use registry::{ModuleRegistry, ModuleRestartPolicy};
pub use storage::{DeleteOutcome, FileIdentity, StorageEngine};
