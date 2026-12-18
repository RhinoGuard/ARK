//! Fail-closed transaction state machine and durable commit-barrier enforcement.
//!
//! Implements the state transitions and barrier ordering specified in
//! `docs/storage/TRANSACTION_STATE_MACHINE.md` (`ST-13.2` / `#101`) and
//! `ST-14` (`#84`, `#103`, `#104`), without assuming unapproved wire formats,
//! AEAD internals, or OS-specific flush syscalls.

use crate::error::StorageJournalError;
use crate::journal::{
    AbortReasonCode, FileGeneration, FileId, JournalSeq, ManifestGeneration, OpIndex, TxId,
    TxOpKind, WalBatchLimits, WalRecord, WriterLeaseEpoch,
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
    /// `JournalFlushBarrier` failed or interrupted after `TxCommit` append; recovery is required.
    CommitOutcomeUnknown,
    /// `TxCommit` crossed `JournalFlushBarrier`; transaction is durably committed.
    CommittedDurable,
    /// Manifest/index published and `CheckpointMarker` durably flushed.
    Checkpointed,
    /// Transaction aborted before reaching `CommittedDurable`.
    Aborted,
    /// Unrecoverable invariant or integrity violation; engine refuses further transitions.
    FailedClosed,
}

/// Narrow sink abstraction for appending logical `WalRecord` entries (`ST-14.1`).
///
/// Concrete implementations must bind authenticated framing (`ST-03`, `ST-07`, `ST-08`)
/// once those upstream contracts are accepted.
pub trait JournalSink {
    /// Appends a single `WalRecord` to the journal stream.
    fn append_record(&mut self, record: &WalRecord) -> Result<(), StorageJournalError>;
}

/// Narrow durability-barrier abstraction (`ST-23` / `ADR-0007`, `ST-14.2`).
pub trait DurableIoBarrier {
    /// Flushes all data/metadata records referenced by the current transaction (`DataFlushBarrier`).
    fn flush_data_barrier(&mut self) -> Result<(), StorageJournalError>;

    /// Flushes the journal through `TxCommit` (`JournalFlushBarrier`).
    fn flush_journal_barrier(&mut self) -> Result<(), StorageJournalError>;

    /// Flushes checkpoint publication state (`PublicationFlushBarrier`).
    fn flush_publication_barrier(&mut self) -> Result<(), StorageJournalError>;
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
}

/// Fail-closed v1 single-writer transaction engine enforcing `ST-13` and `ST-14` barriers.
#[derive(Debug)]
pub struct TransactionEngine {
    state: TransactionState,
    limits: WalBatchLimits,
    active_committed_generation: ManifestGeneration,
    next_seq: JournalSeq,
    last_seen_tx_id: Option<TxId>,
    active_tx: Option<ActiveTxContext>,
}

impl TransactionEngine {
    /// Creates a new `TransactionEngine` anchored at `committed_generation` and `next_seq`.
    pub fn new(
        committed_generation: ManifestGeneration,
        next_seq: JournalSeq,
        last_seen_tx_id: Option<TxId>,
        limits: WalBatchLimits,
    ) -> Result<Self, StorageJournalError> {
        let limits = limits.validate()?;
        Ok(Self {
            state: TransactionState::Idle,
            limits,
            active_committed_generation: committed_generation,
            next_seq,
            last_seen_tx_id,
            active_tx: None,
        })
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
            sink.append_record(&begin_rec).map_err(|_| {
                self.state = TransactionState::Aborted;
                self.active_tx = None;
                StorageJournalError::JournalSinkFailed
            })?;
            self.next_seq = next_after_begin;
            ctx.begin_seq = begin_seq;
            ctx.last_op_seq = begin_seq;
            ctx.tx_begin_appended = true;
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
        sink.append_record(&op_rec).map_err(|_| {
            self.active_tx = Some(ctx);
            StorageJournalError::JournalSinkFailed
        })?;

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
    pub fn flush_data(
        &mut self,
        barrier: &mut impl DurableIoBarrier,
    ) -> Result<(), StorageJournalError> {
        self.ensure_not_failed_closed()?;
        if self.state != TransactionState::JournaledOps {
            return Err(StorageJournalError::IllegalTransition);
        }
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
        let ctx = self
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
        sink.append_record(&commit_rec)
            .map_err(|_| StorageJournalError::JournalSinkFailed)?;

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
        let ctx = self
            .active_tx
            .ok_or(StorageJournalError::IllegalTransition)?;

        if barrier.flush_journal_barrier().is_err() {
            self.state = TransactionState::CommitOutcomeUnknown;
            return Err(StorageJournalError::CommitOutcomeUnknown);
        }

        self.active_committed_generation = ctx.target_manifest_generation;
        self.state = TransactionState::CommittedDurable;
        Ok(self.active_committed_generation)
    }

    /// Appends `CheckpointMarker` and flushes publication barrier, transitioning
    /// `CommittedDurable` -> `Checkpointed`.
    pub fn mark_checkpointed(
        &mut self,
        sink: &mut impl JournalSink,
        barrier: &mut impl DurableIoBarrier,
        safe_reclaim_before_seq: JournalSeq,
    ) -> Result<(), StorageJournalError> {
        self.ensure_not_failed_closed()?;
        if self.state != TransactionState::CommittedDurable {
            return Err(StorageJournalError::IllegalTransition);
        }

        let marker_seq = self.next_seq;
        if safe_reclaim_before_seq > marker_seq {
            return Err(StorageJournalError::SequenceOrGenerationConflict);
        }
        let next_after_marker = marker_seq.checked_next()?;
        let marker = WalRecord::CheckpointMarker {
            journal_seq: marker_seq,
            checkpoint_generation: self.active_committed_generation,
            safe_reclaim_before_seq,
        };
        sink.append_record(&marker)
            .map_err(|_| StorageJournalError::JournalSinkFailed)?;
        barrier
            .flush_publication_barrier()
            .map_err(|_| StorageJournalError::DurabilityBarrierFailed)?;

        self.next_seq = next_after_marker;
        self.active_tx = None;
        self.state = TransactionState::Checkpointed;
        Ok(())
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
            sink.append_record(&abort_rec)
                .map_err(|_| StorageJournalError::JournalSinkFailed)?;
            self.next_seq = next_after_abort;
        }

        self.active_tx = None;
        self.state = TransactionState::Aborted;
        Ok(())
    }
}
