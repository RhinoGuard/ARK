//! Logical journal record types, monotonic identifiers, and bounded WAL validation.
//!
//! This module implements the format-independent logical structures specified in
//! `docs/storage/JOURNAL_RECORD_SCHEMA.md` (`ST-13.1` / `#100`). Binary wire
//! encoding (`ST-03`), AEAD sealing (`ST-07`), and nonce reservation (`ST-08`)
//! remain decoupled behind upstream contracts.

use crate::error::StorageJournalError;

/// Strictly monotonic per-workspace transaction identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TxId(u64);

impl TxId {
    /// Creates a `TxId` from a raw `u64` (must be non-zero).
    pub fn new(raw: u64) -> Result<Self, StorageJournalError> {
        if raw == 0 {
            return Err(StorageJournalError::InvalidRequestOrBounds);
        }
        Ok(Self(raw))
    }

    /// Returns the underlying `u64` value.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// Returns the next monotonic `TxId`, failing on overflow.
    pub fn checked_next(self) -> Result<Self, StorageJournalError> {
        self.0
            .checked_add(1)
            .map(Self)
            .ok_or(StorageJournalError::SequenceOrGenerationConflict)
    }
}

/// Strictly monotonic, gap-free journal record sequence number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct JournalSeq(u64);

impl JournalSeq {
    /// Creates a `JournalSeq` from a raw `u64`.
    #[must_use]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Returns the underlying `u64` value.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// Returns the next sequential `JournalSeq`, failing on overflow.
    pub fn checked_next(self) -> Result<Self, StorageJournalError> {
        self.0
            .checked_add(1)
            .map(Self)
            .ok_or(StorageJournalError::SequenceOrGenerationConflict)
    }
}

/// Zero-based operation index within a single transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OpIndex(u32);

impl OpIndex {
    /// Creates an `OpIndex` from a raw `u32`.
    #[must_use]
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// Returns the underlying `u32` value.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    /// Returns the next `OpIndex`, failing on overflow.
    pub fn checked_next(self) -> Result<Self, StorageJournalError> {
        self.0
            .checked_add(1)
            .map(Self)
            .ok_or(StorageJournalError::ResourceLimitExceeded)
    }
}

/// Workspace / manifest committed generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ManifestGeneration(u64);

impl ManifestGeneration {
    /// Creates a `ManifestGeneration` from a raw `u64`.
    #[must_use]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Returns the underlying `u64` value.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// Returns `self + 1`, failing on overflow.
    pub fn checked_next(self) -> Result<Self, StorageJournalError> {
        self.0
            .checked_add(1)
            .map(Self)
            .ok_or(StorageJournalError::SequenceOrGenerationConflict)
    }
}

/// Immutable physical record generation (`ADR-0006`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RecordGeneration(u64);

impl RecordGeneration {
    /// Creates a `RecordGeneration` from a raw `u64`.
    #[must_use]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Returns the underlying `u64` value.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Opaque logical file identifier (distinct from mutable path/display name).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileId([u8; 16]);

impl FileId {
    /// Wraps a 16-byte opaque file identifier.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    /// Returns the 16-byte representation.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }
}

/// Logical revision of a file object (`ADR-0006`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileGeneration(u64);

impl FileGeneration {
    /// Creates a `FileGeneration` from a raw `u64`.
    #[must_use]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Returns the underlying `u64` value.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Opaque single-writer lease epoch (`ST-17` integration boundary).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WriterLeaseEpoch(u64);

impl WriterLeaseEpoch {
    /// Creates a `WriterLeaseEpoch` from a raw `u64`.
    #[must_use]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Returns the underlying `u64` value.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Opaque identifier binding a `TransactionEngine` to a single journal backend/session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JournalBackendId([u8; 16]);

impl JournalBackendId {
    /// Wraps a 16-byte journal backend/session identifier.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    /// Returns the 16-byte representation.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }
}

/// Explicit resource bounds for WAL batching and transaction operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalBatchLimits {
    /// Maximum `TxOp` records permitted in a single transaction.
    pub max_ops_per_tx: u32,
}

impl WalBatchLimits {
    /// Validates that configured limits are non-zero.
    pub fn validate(self) -> Result<Self, StorageJournalError> {
        if self.max_ops_per_tx == 0 {
            return Err(StorageJournalError::InvalidRequestOrBounds);
        }
        Ok(self)
    }
}

impl Default for WalBatchLimits {
    fn default() -> Self {
        Self {
            max_ops_per_tx: 4096,
        }
    }
}

/// Discriminator for the five logical journal record types (`ST-13.1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalRecordKind {
    /// Opens a transaction against `parent_manifest_generation`.
    TxBegin,
    /// Records one deterministic state mutation inside an open transaction.
    TxOp,
    /// Records the commit decision after `DataFlushBarrier`.
    TxCommit,
    /// Explicitly aborts an uncommitted transaction.
    TxAbort,
    /// Records a published, durable checkpoint generation.
    CheckpointMarker,
}

/// Operation variant recorded inside a `TxOp` entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TxOpKind {
    /// Associates a chunk coordinate with an immutable encrypted chunk record.
    ChunkRefPut {
        /// Zero-based chunk coordinate within the file.
        chunk_index: u64,
        /// Immutable physical generation of the referenced chunk record.
        record_generation: RecordGeneration,
        /// Plaintext byte length covered by the chunk.
        plaintext_len: u32,
    },
    /// Updates authenticated file metadata.
    FileMetaUpdate {
        /// New logical byte length of the file.
        logical_len: u64,
    },
    /// Renames a namespace entry without altering `FileId`.
    NamespaceRename,
    /// Deletes a namespace entry.
    NamespaceDelete,
    /// Truncates or extends a file's logical length.
    TruncateExtend {
        /// Resulting logical byte length.
        new_logical_len: u64,
    },
}

/// Secret-safe abort reason category for `TxAbort`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbortReasonCode {
    /// Caller cancelled the transaction before commit.
    CallerCancelled,
    /// A pre-commit write or validation step failed.
    PreCommitFailure,
    /// `DataFlushBarrier` failed before `TxCommit` was appended.
    DataFlushFailed,
}

/// Logical journal record passed to a `JournalSink` (`ST-14.1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalRecord {
    /// `TxBegin` record.
    TxBegin {
        /// Monotonic journal sequence number.
        journal_seq: JournalSeq,
        /// Monotonic transaction ID.
        tx_id: TxId,
        /// Active committed manifest generation before this transaction.
        parent_manifest_generation: ManifestGeneration,
        /// Target manifest generation (`parent + 1`).
        target_manifest_generation: ManifestGeneration,
        /// Active writer lease epoch.
        writer_lease_epoch: WriterLeaseEpoch,
    },
    /// `TxOp` record.
    TxOp {
        /// Monotonic journal sequence number.
        journal_seq: JournalSeq,
        /// Owning transaction ID.
        tx_id: TxId,
        /// Zero-based operation index within `tx_id`.
        op_index: OpIndex,
        /// Operation variant.
        op_kind: TxOpKind,
        /// Target logical file ID.
        target_file_id: FileId,
        /// Target logical file generation.
        target_file_generation: FileGeneration,
    },
    /// `TxCommit` record.
    TxCommit {
        /// Monotonic journal sequence number.
        journal_seq: JournalSeq,
        /// Committed transaction ID.
        tx_id: TxId,
        /// Exact count of `TxOp` records in `tx_id`.
        op_count: u32,
        /// `JournalSeq` of the last `TxOp` (or `TxBegin` if empty).
        final_op_seq: JournalSeq,
        /// Target manifest generation produced by this commit.
        committed_manifest_generation: ManifestGeneration,
    },
    /// `TxAbort` record.
    TxAbort {
        /// Monotonic journal sequence number.
        journal_seq: JournalSeq,
        /// Aborted transaction ID.
        tx_id: TxId,
        /// Secret-safe reason code.
        abort_code: AbortReasonCode,
    },
    /// `CheckpointMarker` record.
    CheckpointMarker {
        /// Monotonic journal sequence number.
        journal_seq: JournalSeq,
        /// Published checkpoint generation.
        checkpoint_generation: ManifestGeneration,
        /// Sequence boundary below which journal records are superseded.
        safe_reclaim_before_seq: JournalSeq,
    },
}

impl WalRecord {
    /// Returns the `JournalRecordKind` of this record.
    #[must_use]
    pub const fn kind(&self) -> JournalRecordKind {
        match self {
            Self::TxBegin { .. } => JournalRecordKind::TxBegin,
            Self::TxOp { .. } => JournalRecordKind::TxOp,
            Self::TxCommit { .. } => JournalRecordKind::TxCommit,
            Self::TxAbort { .. } => JournalRecordKind::TxAbort,
            Self::CheckpointMarker { .. } => JournalRecordKind::CheckpointMarker,
        }
    }

    /// Returns the `JournalSeq` of this record.
    #[must_use]
    pub const fn journal_seq(&self) -> JournalSeq {
        match self {
            Self::TxBegin { journal_seq, .. }
            | Self::TxOp { journal_seq, .. }
            | Self::TxCommit { journal_seq, .. }
            | Self::TxAbort { journal_seq, .. }
            | Self::CheckpointMarker { journal_seq, .. } => *journal_seq,
        }
    }
}
