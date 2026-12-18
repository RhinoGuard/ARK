//! Secret-safe error categories for Storage journal and transaction state handling.

use core::fmt;

/// Typed, secret-safe error categories for WAL append and transaction lifecycle operations.
///
/// Variants never embed plaintext, keys, nonces, or filesystem paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageJournalError {
    /// Caller request or input metadata failed structural or bounds validation.
    InvalidRequestOrBounds,
    /// An operation was attempted in an illegal transaction state.
    IllegalTransition,
    /// A sequence number, operation index, transaction ID, or generation conflicted.
    SequenceOrGenerationConflict,
    /// A required durability barrier failed before commit acknowledgement.
    DurabilityBarrierFailed,
    /// `TxCommit` was appended, but `JournalFlushBarrier` failed or interrupted; outcome is indeterminate.
    CommitOutcomeUnknown,
    /// Appending a record to the underlying journal sink failed before `TxCommit` durability.
    JournalSinkFailed,
    /// An explicit resource limit (e.g., max ops per transaction) was exceeded.
    ResourceLimitExceeded,
    /// An unrecoverable integrity or invariant violation forced fail-closed termination.
    FailedClosed,
}

impl fmt::Display for StorageJournalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            Self::InvalidRequestOrBounds => "invalid storage journal request or bounds",
            Self::IllegalTransition => "illegal storage transaction state transition",
            Self::SequenceOrGenerationConflict => {
                "storage journal sequence, transaction id, or generation conflict"
            }
            Self::DurabilityBarrierFailed => "storage durability flush barrier failed",
            Self::CommitOutcomeUnknown => {
                "storage commit outcome unknown after flush barrier failure; recovery required"
            }
            Self::JournalSinkFailed => "storage journal append failed",
            Self::ResourceLimitExceeded => "storage journal resource limit exceeded",
            Self::FailedClosed => "storage journal entered fail-closed state",
        };
        f.write_str(msg)
    }
}

impl std::error::Error for StorageJournalError {}
