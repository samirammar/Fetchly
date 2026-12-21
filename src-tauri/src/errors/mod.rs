//! Core error taxonomy helpers (T-405). IPC mapping of internal errors to
//! UI-safe `ApiError` values lives in `crate::app::error` (T-105).

pub mod classify;

pub use classify::{
    IoErrorContext, StderrContext, classify_engine_failure, classify_io_error,
    classify_io_error_in, classify_process_error, classify_stderr, failure_summary,
    log_classified_failure,
};
