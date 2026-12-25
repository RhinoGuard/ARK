//! Fail-closed transaction state machine and durable commit-barrier enforcement.
//!
//! Implements the state transitions and barrier ordering specified in
//! `docs/storage/TRANSACTION_STATE_MACHINE.md` (`ST-13.2` / `#101`) and
//! `ST-14` (`#84`, `#103`, `#104`), without assuming unapproved wire formats,
//! AEAD internals, or OS-specific flush syscalls.

use crate::error::{JournalAppendError, PublicationBarrierError, StorageJournalError};
use crate::journal::{
    AbortReasonCode, FileGeneration, FileId, JournalBackendId, JournalSeq, ManifestGeneration,
    OpIndex, TxId, TxOpKind, WalBatchLimits, WalRecord, WriterLeaseEpoch,
};

/// Lifecycle state of the active transaction in `TransactionEngine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionState {
    /// No active transaction is currently open.
    Idle,
    /// Request validated, writer lease checked, bounds verified.
    Init,
    /// Immutable encrypted data/metadata records are being written.
    WritingData,
    /// `TxBegin` and `TxOp` records have been appended to the journal.
    JournaledOps,
    /// All referenced data/metadata records crossed `DataFlushBarrier`.
    DataFlushed,
    /// `TxCommit` has been appended to the journal, but `JournalFlushBarrier` has not yet completed.
    CommitAppended,
    /// `TxCommit` append or `JournalFlushBarrier` left an indeterminate outcome; recovery is required.
    CommitOutcomeUnknown,
    /// `TxCommit` crossed `JournalFlushBarrier`; transaction is durably committed.
    CommittedDurable,
    /// Manifest/index published and `CheckpointMarker` durably flushed.
    Checkpointed,
    /// Transaction aborted before reaching `CommittedDurable`.
    Aborted,
    /// Unrecoverable invariant, backend, or ambiguous pre-commit tail failure; recovery required.
    FailedClosed,
}

/// Receipt proving a record append was accepted by a specific journal backend at `seq`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppendReceipt {
    backend_id: JournalBackendId,
    seq: JournalSeq,
}

impl AppendReceipt {
    /// Creates an `AppendReceipt` for `backend_id` at `seq`.
    #[must_use]
    pub const fn new(backend_id: JournalBackendId, seq: JournalSeq) -> Self {
        Self { backend_id, seq }
    }

    /// Returns the bound `JournalBackendId`.
    #[must_use]
    pub const fn backend_id(self) -> JournalBackendId {
        self.backend_id
    }

    /// Returns the appended `JournalSeq`.
    #[must_use]
    pub const fn seq(self) -> JournalSeq {
        self.seq
    }
}

/// Receipt proving the checkpoint manifest/index root for `generation` was durably published.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublishedRootReceipt {
    backend_id: JournalBackendId,
    generation: ManifestGeneration,
}

impl PublishedRootReceipt {
    /// Creates a `PublishedRootReceipt` for `backend_id` and `generation`.
    #[must_use]
    pub const fn new(backend_id: JournalBackendId, generation: ManifestGeneration) -> Self {
        Self {
            backend_id,
            generation,
        }
    }

    /// Returns the bound `JournalBackendId`.
    #[must_use]
    pub const fn backend_id(self) -> JournalBackendId {
        self.backend_id
    }

    /// Returns the durably published `ManifestGeneration`.
    #[must_use]
    pub const fn generation(self) -> ManifestGeneration {
        self.generation
    }
}

/// Receipt proving the `CheckpointMarker` record at `marker_seq` was durably flushed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DurableMarkerReceipt {
    backend_id: JournalBackendId,
    marker_seq: JournalSeq,
}

impl DurableMarkerReceipt {
    /// Creates a `DurableMarkerReceipt` for `backend_id` at `marker_seq`.
    #[must_use]
    pub const fn new(backend_id: JournalBackendId, marker_seq: JournalSeq) -> Self {
        Self {
            backend_id,
            marker_seq,
        }
    }

    /// Returns the bound `JournalBackendId`.
    #[must_use]
    pub const fn backend_id(self) -> JournalBackendId {
        self.backend_id
    }

    /// Returns the durably flushed `CheckpointMarker` `JournalSeq`.
    #[must_use]
    pub const fn marker_seq(self) -> JournalSeq {
        self.marker_seq
    }
}

/// Authorization token emitted only after both the checkpoint root and `CheckpointMarker` are durable.
///
/// The fields are private so downstream callers cannot forge or alter an authorization.
/// This token proves only that the publication and marker barriers completed; a reclamation
/// consumer must still apply its independent snapshot and recovery-retention rules.
///
/// ```compile_fail
/// use ark_storage::transaction::CheckpointAuthorization;
///
/// let _forged = CheckpointAuthorization {
///     generation: todo!(),
///     marker_seq: todo!(),
///     safe_reclaim_before_seq: todo!(),
/// };
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckpointAuthorization {
    generation: ManifestGeneration,
    marker_seq: JournalSeq,
    safe_reclaim_before_seq: JournalSeq,
}

impl CheckpointAuthorization {
    /// Returns the published and durable manifest generation.
    #[must_use]
    pub const fn generation(self) -> ManifestGeneration {
        self.generation
    }

    /// Returns the durably flushed checkpoint marker sequence.
    #[must_use]
    pub const fn marker_seq(self) -> JournalSeq {
        self.marker_seq
    }

    /// Returns the checkpoint's proposed safe-reclamation floor.
    /// Consumers must additionally enforce snapshot and recovery retention.
    #[must_use]
    pub const fn safe_reclaim_before_seq(self) -> JournalSeq {
        self.safe_reclaim_before_seq
    }
}

/// Narrow sink abstraction for appending logical `WalRecord` entries (`ST-14.1`).
///
/// Concrete implementations must bind authenticated framing (`ST-03`, `ST-07`, `ST-08`)
/// once those upstream contracts are accepted, and must return `ZeroBytesWritten` **only**
/// when zero bytes reached the journal stream.
pub trait JournalSink {
    /// Returns the bound journal backend/session identity.
    fn backend_id(&self) -> JournalBackendId;

    /// Appends a single `WalRecord` to the journal stream.
    fn append_record(&mut self, record: &WalRecord) -> Result<AppendReceipt, JournalAppendError>;
}

/// Narrow durability-barrier abstraction (`ST-23` / `ADR-0007`, `ST-14.2`).
pub trait DurableIoBarrier {
    /// Returns the bound journal backend/session identity.
    fn backend_id(&self) -> JournalBackendId;

    /// Flushes all data/metadata records referenced by the current transaction (`DataFlushBarrier`).
    fn flush_data_barrier(&mut self) -> Result<(), StorageJournalError>;

    /// Flushes the journal through `commit_receipt` (`JournalFlushBarrier`).
    fn flush_journal_barrier(
        &mut self,
        commit_receipt: AppendReceipt,
    ) -> Result<(), StorageJournalError>;

    /// Durably writes, validates, flushes, and atomically publishes the checkpoint root
    /// for `generation` (`PublicationFlushBarrier`, `ST-19`).
    ///
    /// Implementors must return `PublicationBarrierError::NotPublished` **only** when the
    /// replacement root is guaranteed not to have been published; any failure after publication
    /// (such as a subsequent directory/namespace sync error) must return
    /// `PublicationBarrierError::IndeterminatePublication`.
    fn flush_publication_barrier(
        &mut self,
        generation: ManifestGeneration,
    ) -> Result<PublishedRootReceipt, PublicationBarrierError>;

    /// Flushes the journal through `marker_receipt` so `CheckpointMarker` is durable.
    fn flush_checkpoint_marker_barrier(
        &mut self,
        marker_receipt: AppendReceipt,
    ) -> Result<DurableMarkerReceipt, StorageJournalError>;
}

#[derive(Debug, Clone, Copy)]
struct ActiveTxContext {
    tx_id: TxId,
    parent_manifest_generation: ManifestGeneration,
    target_manifest_generation: ManifestGeneration,
    writer_lease_epoch: WriterLeaseEpoch,
    begin_seq: JournalSeq,
    last_op_seq: JournalSeq,
    op_count: u32,
    tx_begin_appended: bool,
    commit_receipt: Option<AppendReceipt>,
}

/// Fail-closed v1 single-writer transaction engine enforcing `ST-13` and `ST-14` barriers.
#[derive(Debug)]
pub struct TransactionEngine {
    backend_id: JournalBackendId,
    state: TransactionState,
    limits: WalBatchLimits,
    active_committed_generation: ManifestGeneration,
    next_seq: JournalSeq,
    last_seen_tx_id: Option<TxId>,
    active_tx: Option<ActiveTxContext>,
}

impl TransactionEngine {
    /// Creates a new `TransactionEngine` bound to `backend_id` and anchored at
    /// `committed_generation` and `next_seq`.
    pub fn new(
        backend_id: JournalBackendId,
        committed_generation: ManifestGeneration,
        next_seq: JournalSeq,
        last_seen_tx_id: Option<TxId>,
        limits: WalBatchLimits,
    ) -> Result<Self, StorageJournalError> {
        let limits = limits.validate()?;
        Ok(Self {
            backend_id,
            state: TransactionState::Idle,
            limits,
            active_committed_generation: committed_generation,
            next_seq,
            last_seen_tx_id,
            active_tx: None,
        })
    }

    /// Returns the bound `JournalBackendId`.
    #[must_use]
    pub const fn backend_id(&self) -> JournalBackendId {
        self.backend_id
    }

    /// Returns the current `TransactionState`.
    #[must_use]
    pub const fn state(&self) -> TransactionState {
        self.state
    }

    /// Returns the highest durably committed `ManifestGeneration`.
    #[must_use]
    pub const fn active_committed_generation(&self) -> ManifestGeneration {
        self.active_committed_generation
    }

    /// Returns the next `JournalSeq` that will be assigned.
    #[must_use]
    pub const fn next_seq(&self) -> JournalSeq {
        self.next_seq
    }

    fn ensure_not_failed_closed(&self) -> Result<(), StorageJournalError> {
        if matches!(
            self.state,
            TransactionState::FailedClosed | TransactionState::CommitOutcomeUnknown
        ) {
            return Err(match self.state {
                TransactionState::CommitOutcomeUnknown => StorageJournalError::CommitOutcomeUnknown,
                _ => StorageJournalError::FailedClosed,
            });
        }
        Ok(())
    }

    fn verify_sink(&mut self, sink: &impl JournalSink) -> Result<(), StorageJournalError> {
        if sink.backend_id() != self.backend_id {
            self.state = TransactionState::FailedClosed;
            return Err(StorageJournalError::JournalBackendMismatch);
        }
        Ok(())
    }

    fn verify_barrier(
        &mut self,
        barrier: &impl DurableIoBarrier,
    ) -> Result<(), StorageJournalError> {
        if barrier.backend_id() != self.backend_id {
            self.state = TransactionState::FailedClosed;
            return Err(StorageJournalError::JournalBackendMismatch);
        }
        Ok(())
    }

    fn append_checked(
        &mut self,
        sink: &mut impl JournalSink,
        record: &WalRecord,
        expected_seq: JournalSeq,
        is_commit: bool,
        abort_on_zero_bytes: bool,
    ) -> Result<AppendReceipt, StorageJournalError> {
        self.verify_sink(sink)?;
        match sink.append_record(record) {
            Ok(receipt) => {
                if receipt.backend_id() != self.backend_id || receipt.seq() != expected_seq {
                    // The sink returned success, so bytes may already have been appended.
                    // A malformed TxCommit receipt therefore leaves the commit outcome unknown.
                    self.state = if is_commit {
                        TransactionState::CommitOutcomeUnknown
                    } else {
                        TransactionState::FailedClosed
                    };
                    return Err(if is_commit {
                        StorageJournalError::CommitOutcomeUnknown
                    } else {
                        StorageJournalError::JournalBackendMismatch
                    });
                }
                Ok(receipt)
            }
            Err(JournalAppendError::ZeroBytesWritten(err)) => {
                if abort_on_zero_bytes {
                    self.state = TransactionState::Aborted;
                    self.active_tx = None;
                }
                Err(err)
            }
            Err(JournalAppendError::IndeterminateTail(_)) => {
                if is_commit {
                    self.state = TransactionState::CommitOutcomeUnknown;
                    Err(StorageJournalError::CommitOutcomeUnknown)
                } else {
                    self.state = TransactionState::FailedClosed;
                    Err(StorageJournalError::FailedClosed)
                }
            }
        }
    }

    /// Transitions `Idle` (or terminal `Aborted`/`Checkpointed`) -> `Init` for a new transaction.
    pub fn begin_tx(
        &mut self,
        tx_id: TxId,
        parent_manifest_generation: ManifestGeneration,
        writer_lease_epoch: WriterLeaseEpoch,
    ) -> Result<(), StorageJournalError> {
        self.ensure_not_failed_closed()?;
        if !matches!(
            self.state,
            TransactionState::Idle | TransactionState::Aborted | TransactionState::Checkpointed
        ) {
            return Err(StorageJournalError::IllegalTransition);
        }

        if let Some(prev) = self.last_seen_tx_id {
            if tx_id <= prev {
                return Err(StorageJournalError::SequenceOrGenerationConflict);
            }
        }
        if parent_manifest_generation != self.active_committed_generation {
            return Err(StorageJournalError::SequenceOrGenerationConflict);
        }

        let target_manifest_generation = parent_manifest_generation.checked_next()?;
        let begin_seq = self.next_seq;
        self.last_seen_tx_id = Some(tx_id);
        self.active_tx = Some(ActiveTxContext {
            tx_id,
            parent_manifest_generation,
            target_manifest_generation,
            writer_lease_epoch,
            begin_seq,
            last_op_seq: begin_seq,
            op_count: 0,
            tx_begin_appended: false,
            commit_receipt: None,
        });
        self.state = TransactionState::Init;
        Ok(())
    }

    /// Transitions `Init` -> `WritingData` after immutable record buffers/nonces are reserved.
    pub fn enter_writing_data(&mut self) -> Result<(), StorageJournalError> {
        self.ensure_not_failed_closed()?;
        if self.state != TransactionState::Init {
            return Err(StorageJournalError::IllegalTransition);
        }
        self.state = TransactionState::WritingData;
        Ok(())
    }

    /// Appends a bounded `TxOp` (writing `TxBegin` first on the first operation) and transitions
    /// `WritingData` -> `JournaledOps`.
    pub fn append_op(
        &mut self,
        sink: &mut impl JournalSink,
        target_file_id: FileId,
        target_file_generation: FileGeneration,
        op_kind: TxOpKind,
    ) -> Result<OpIndex, StorageJournalError> {
        self.ensure_not_failed_closed()?;
        if !matches!(
            self.state,
            TransactionState::WritingData | TransactionState::JournaledOps
        ) {
            return Err(StorageJournalError::IllegalTransition);
        }

        let mut ctx = self
            .active_tx
            .ok_or(StorageJournalError::IllegalTransition)?;

        if ctx.op_count >= self.limits.max_ops_per_tx {
            return Err(StorageJournalError::ResourceLimitExceeded);
        }

        if !ctx.tx_begin_appended {
            let begin_seq = self.next_seq;
            let next_after_begin = begin_seq.checked_next()?;
            let begin_rec = WalRecord::TxBegin {
                journal_seq: begin_seq,
                tx_id: ctx.tx_id,
                parent_manifest_generation: ctx.parent_manifest_generation,
                target_manifest_generation: ctx.target_manifest_generation,
                writer_lease_epoch: ctx.writer_lease_epoch,
            };
            self.append_checked(sink, &begin_rec, begin_seq, false, true)?;
            self.next_seq = next_after_begin;
            ctx.begin_seq = begin_seq;
            ctx.last_op_seq = begin_seq;
            ctx.tx_begin_appended = true;
            self.active_tx = Some(ctx);
            self.state = TransactionState::JournaledOps;
        }

        let op_index = OpIndex::new(ctx.op_count);
        let op_seq = self.next_seq;
        let next_after_op = op_seq.checked_next()?;
        let op_rec = WalRecord::TxOp {
            journal_seq: op_seq,
            tx_id: ctx.tx_id,
            op_index,
            op_kind,
            target_file_id,
            target_file_generation,
        };
        self.append_checked(sink, &op_rec, op_seq, false, false)?;

        self.next_seq = next_after_op;
        ctx.last_op_seq = op_seq;
        ctx.op_count = op_index.checked_next()?.get();
        self.active_tx = Some(ctx);
        self.state = TransactionState::JournaledOps;
        Ok(op_index)
    }

    /// Executes `DataFlushBarrier` and transitions `JournaledOps` -> `DataFlushed`.
    ///
    /// On failure, transitions to `Aborted` (since `TxCommit` has not been appended).
    /// Any `TxBegin`/`TxOp` records already written remain unterminated in the journal
    /// without a `TxCommit`, which recovery (`ST-15`/`ST-16`) treats as uncommitted/aborted,
    /// while `next_seq` remains monotonic so those sequences are never reused.
    pub fn flush_data(
        &mut self,
        barrier: &mut impl DurableIoBarrier,
    ) -> Result<(), StorageJournalError> {
        self.ensure_not_failed_closed()?;
        if self.state != TransactionState::JournaledOps {
            return Err(StorageJournalError::IllegalTransition);
        }
        self.verify_barrier(barrier)?;

        let ctx = self
            .active_tx
            .ok_or(StorageJournalError::IllegalTransition)?;
        if ctx.op_count == 0 {
            return Err(StorageJournalError::InvalidRequestOrBounds);
        }

        if barrier.flush_data_barrier().is_err() {
            self.state = TransactionState::Aborted;
            self.active_tx = None;
            return Err(StorageJournalError::DurabilityBarrierFailed);
        }

        self.state = TransactionState::DataFlushed;
        Ok(())
    }

    /// Appends `TxCommit` (only valid from `DataFlushed`) and transitions to `CommitAppended`.
    ///
    /// Caller success is still **prohibited** until `flush_journal_commit` succeeds.
    pub fn append_commit(
        &mut self,
        sink: &mut impl JournalSink,
        expected_op_count: u32,
        expected_final_op_seq: JournalSeq,
    ) -> Result<JournalSeq, StorageJournalError> {
        self.ensure_not_failed_closed()?;
        if self.state != TransactionState::DataFlushed {
            return Err(StorageJournalError::IllegalTransition);
        }
        let mut ctx = self
            .active_tx
            .ok_or(StorageJournalError::IllegalTransition)?;
        if ctx.op_count != expected_op_count || ctx.last_op_seq != expected_final_op_seq {
            self.state = TransactionState::FailedClosed;
            return Err(StorageJournalError::SequenceOrGenerationConflict);
        }

        let commit_seq = self.next_seq;
        let next_after_commit = commit_seq.checked_next()?;
        let commit_rec = WalRecord::TxCommit {
            journal_seq: commit_seq,
            tx_id: ctx.tx_id,
            op_count: ctx.op_count,
            final_op_seq: ctx.last_op_seq,
            committed_manifest_generation: ctx.target_manifest_generation,
        };
        let receipt = self.append_checked(sink, &commit_rec, commit_seq, true, false)?;

        ctx.commit_receipt = Some(receipt);
        self.active_tx = Some(ctx);
        self.next_seq = next_after_commit;
        self.state = TransactionState::CommitAppended;
        Ok(commit_seq)
    }

    /// Executes `JournalFlushBarrier` and transitions `CommitAppended` -> `CommittedDurable`.
    ///
    /// On failure, transitions to **`CommitOutcomeUnknown`** (NEVER `Aborted`!), prohibiting
    /// caller success and requiring recovery (`ST-15`/`ST-16`) before further mutations.
    pub fn flush_journal_commit(
        &mut self,
        barrier: &mut impl DurableIoBarrier,
    ) -> Result<ManifestGeneration, StorageJournalError> {
        self.ensure_not_failed_closed()?;
        if self.state != TransactionState::CommitAppended {
            return Err(StorageJournalError::IllegalTransition);
        }
        if barrier.backend_id() != self.backend_id {
            // TxCommit has already been appended; a barrier bound to another backend
            // cannot establish whether that commit is durable.
            self.state = TransactionState::CommitOutcomeUnknown;
            return Err(StorageJournalError::CommitOutcomeUnknown);
        }

        let ctx = self
            .active_tx
            .ok_or(StorageJournalError::IllegalTransition)?;
        let commit_receipt = ctx
            .commit_receipt
            .ok_or(StorageJournalError::IllegalTransition)?;

        if barrier.flush_journal_barrier(commit_receipt).is_err() {
            self.state = TransactionState::CommitOutcomeUnknown;
            return Err(StorageJournalError::CommitOutcomeUnknown);
        }

        self.active_committed_generation = ctx.target_manifest_generation;
        self.state = TransactionState::CommittedDurable;
        Ok(self.active_committed_generation)
    }

    /// Publishes and flushes the checkpoint root, appends `CheckpointMarker`, flushes the marker,
    /// and transitions `CommittedDurable` -> `Checkpointed`.
    pub fn mark_checkpointed(
        &mut self,
        sink: &mut impl JournalSink,
        barrier: &mut impl DurableIoBarrier,
        safe_reclaim_before_seq: JournalSeq,
    ) -> Result<CheckpointAuthorization, StorageJournalError> {
        self.ensure_not_failed_closed()?;
        if self.state != TransactionState::CommittedDurable {
            return Err(StorageJournalError::IllegalTransition);
        }
        self.verify_sink(sink)?;
        self.verify_barrier(barrier)?;

        let marker_seq = self.next_seq;
        if safe_reclaim_before_seq > marker_seq {
            return Err(StorageJournalError::SequenceOrGenerationConflict);
        }
        let next_after_marker = marker_seq.checked_next()?;

        // Step 1: Durably publish the matching manifest/index root before emitting CheckpointMarker.
        let root_receipt = match barrier.flush_publication_barrier(self.active_committed_generation)
        {
            Ok(receipt) => receipt,
            Err(PublicationBarrierError::NotPublished(err)) => {
                return Err(err);
            }
            Err(PublicationBarrierError::IndeterminatePublication(_)) => {
                self.state = TransactionState::FailedClosed;
                return Err(StorageJournalError::FailedClosed);
            }
        };
        if root_receipt.backend_id() != self.backend_id
            || root_receipt.generation() != self.active_committed_generation
        {
            self.state = TransactionState::FailedClosed;
            return Err(StorageJournalError::JournalBackendMismatch);
        }

        // Step 2: Append CheckpointMarker; indeterminate append fails closed to prevent seq reuse.
        let marker = WalRecord::CheckpointMarker {
            journal_seq: marker_seq,
            checkpoint_generation: root_receipt.generation(),
            safe_reclaim_before_seq,
        };
        let marker_receipt = self.append_checked(sink, &marker, marker_seq, false, false)?;
        self.next_seq = next_after_marker;

        // Step 3: Durably flush the CheckpointMarker before authorizing checkpoint/reclamation.
        let Ok(durable_marker) = barrier.flush_checkpoint_marker_barrier(marker_receipt) else {
            self.state = TransactionState::FailedClosed;
            return Err(StorageJournalError::FailedClosed);
        };
        if durable_marker.backend_id() != self.backend_id
            || durable_marker.marker_seq() != marker_seq
        {
            self.state = TransactionState::FailedClosed;
            return Err(StorageJournalError::JournalBackendMismatch);
        }

        self.active_tx = None;
        self.state = TransactionState::Checkpointed;
        Ok(CheckpointAuthorization {
            generation: root_receipt.generation(),
            marker_seq: durable_marker.marker_seq(),
            safe_reclaim_before_seq,
        })
    }

    /// Explicitly aborts an uncommitted transaction (prohibited once `CommitAppended` or later).
    pub fn abort_tx(
        &mut self,
        sink: &mut impl JournalSink,
        abort_code: AbortReasonCode,
    ) -> Result<(), StorageJournalError> {
        self.ensure_not_failed_closed()?;
        if !matches!(
            self.state,
            TransactionState::Init
                | TransactionState::WritingData
                | TransactionState::JournaledOps
                | TransactionState::DataFlushed
        ) {
            return Err(StorageJournalError::IllegalTransition);
        }
        self.verify_sink(sink)?;

        let ctx = self
            .active_tx
            .ok_or(StorageJournalError::IllegalTransition)?;
        if ctx.tx_begin_appended {
            let abort_seq = self.next_seq;
            let next_after_abort = abort_seq.checked_next()?;
            let abort_rec = WalRecord::TxAbort {
                journal_seq: abort_seq,
                tx_id: ctx.tx_id,
                abort_code,
            };
            self.append_checked(sink, &abort_rec, abort_seq, false, false)?;
            self.next_seq = next_after_abort;
        }

        self.active_tx = None;
        self.state = TransactionState::Aborted;
        Ok(())
    }
}
