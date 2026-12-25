//! Unit and negative tests for `ST-14` WAL append and durable commit-barrier ordering.

use ark_storage::error::{JournalAppendError, PublicationBarrierError, StorageJournalError};
use ark_storage::journal::{
    AbortReasonCode, FileGeneration, FileId, JournalBackendId, JournalRecordKind, JournalSeq,
    ManifestGeneration, RecordGeneration, TxId, TxOpKind, WalBatchLimits, WalRecord,
    WriterLeaseEpoch,
};
use ark_storage::transaction::{
    AppendReceipt, DurableIoBarrier, DurableMarkerReceipt, JournalSink, PublishedRootReceipt,
    TransactionEngine, TransactionState,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum AppendFailureMode {
    ZeroBytesWritten,
    RecordThenIndeterminateTail,
}

struct MockSink {
    backend_id: JournalBackendId,
    records: Vec<WalRecord>,
    fail_append_on_call: Option<(usize, AppendFailureMode)>,
    mismatch_receipt_on_call: Option<usize>,
    append_calls: usize,
}

impl MockSink {
    fn new(backend_id: JournalBackendId) -> Self {
        Self {
            backend_id,
            records: Vec::new(),
            fail_append_on_call: None,
            mismatch_receipt_on_call: None,
            append_calls: 0,
        }
    }
}

impl JournalSink for MockSink {
    fn backend_id(&self) -> JournalBackendId {
        self.backend_id
    }

    fn append_record(&mut self, record: &WalRecord) -> Result<AppendReceipt, JournalAppendError> {
        self.append_calls += 1;
        if let Some((target_call, mode)) = self.fail_append_on_call {
            if self.append_calls == target_call {
                return match mode {
                    AppendFailureMode::ZeroBytesWritten => {
                        Err(JournalAppendError::ZeroBytesWritten(
                            StorageJournalError::JournalSinkFailed,
                        ))
                    }
                    AppendFailureMode::RecordThenIndeterminateTail => {
                        // Simulates a partial or complete write hitting disk before an error.
                        self.records.push(*record);
                        Err(JournalAppendError::IndeterminateTail(
                            StorageJournalError::JournalSinkFailed,
                        ))
                    }
                };
            }
        }
        self.records.push(*record);
        if self.mismatch_receipt_on_call == Some(self.append_calls) {
            return Ok(AppendReceipt::new(
                JournalBackendId::from_bytes([0x99; 16]),
                record.journal_seq(),
            ));
        }
        Ok(AppendReceipt::new(self.backend_id, record.journal_seq()))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PublicationFailureMode {
    NotPublished,
    PublishedThenIndeterminate,
}

struct MockBarrier {
    backend_id: JournalBackendId,
    barrier_log: Vec<&'static str>,
    published_generations: Vec<ManifestGeneration>,
    fail_data_flush: bool,
    fail_journal_flush: bool,
    fail_pub_flush: Option<PublicationFailureMode>,
    fail_marker_flush: bool,
}

impl MockBarrier {
    fn new(backend_id: JournalBackendId) -> Self {
        Self {
            backend_id,
            barrier_log: Vec::new(),
            published_generations: Vec::new(),
            fail_data_flush: false,
            fail_journal_flush: false,
            fail_pub_flush: None,
            fail_marker_flush: false,
        }
    }
}

impl DurableIoBarrier for MockBarrier {
    fn backend_id(&self) -> JournalBackendId {
        self.backend_id
    }

    fn flush_data_barrier(&mut self) -> Result<(), StorageJournalError> {
        self.barrier_log.push("data_flush");
        if self.fail_data_flush {
            return Err(StorageJournalError::DurabilityBarrierFailed);
        }
        Ok(())
    }

    fn flush_journal_barrier(
        &mut self,
        commit_receipt: AppendReceipt,
    ) -> Result<(), StorageJournalError> {
        if commit_receipt.backend_id() != self.backend_id {
            return Err(StorageJournalError::JournalBackendMismatch);
        }
        self.barrier_log.push("journal_flush");
        if self.fail_journal_flush {
            return Err(StorageJournalError::DurabilityBarrierFailed);
        }
        Ok(())
    }

    fn flush_publication_barrier(
        &mut self,
        generation: ManifestGeneration,
    ) -> Result<PublishedRootReceipt, PublicationBarrierError> {
        self.barrier_log.push("publication_flush");
        match self.fail_pub_flush {
            Some(PublicationFailureMode::NotPublished) => Err(
                PublicationBarrierError::NotPublished(StorageJournalError::DurabilityBarrierFailed),
            ),
            Some(PublicationFailureMode::PublishedThenIndeterminate) => {
                // Simulates atomic root swap succeeding before a directory sync fails.
                self.published_generations.push(generation);
                Err(PublicationBarrierError::IndeterminatePublication(
                    StorageJournalError::DurabilityBarrierFailed,
                ))
            }
            None => {
                self.published_generations.push(generation);
                Ok(PublishedRootReceipt::new(self.backend_id, generation))
            }
        }
    }

    fn flush_checkpoint_marker_barrier(
        &mut self,
        marker_receipt: AppendReceipt,
    ) -> Result<DurableMarkerReceipt, StorageJournalError> {
        if marker_receipt.backend_id() != self.backend_id {
            return Err(StorageJournalError::JournalBackendMismatch);
        }
        self.barrier_log.push("checkpoint_marker_flush");
        if self.fail_marker_flush {
            return Err(StorageJournalError::DurabilityBarrierFailed);
        }
        Ok(DurableMarkerReceipt::new(
            self.backend_id,
            marker_receipt.seq(),
        ))
    }
}

struct MockWalBackend {
    sink: MockSink,
    barrier: MockBarrier,
}

impl MockWalBackend {
    fn new(id_byte: u8) -> Self {
        let backend_id = JournalBackendId::from_bytes([id_byte; 16]);
        Self {
            sink: MockSink::new(backend_id),
            barrier: MockBarrier::new(backend_id),
        }
    }
}

impl Default for MockWalBackend {
    fn default() -> Self {
        Self::new(0x01)
    }
}

fn new_engine() -> Result<TransactionEngine, StorageJournalError> {
    TransactionEngine::new(
        JournalBackendId::from_bytes([0x01; 16]),
        ManifestGeneration::new(1),
        JournalSeq::new(1),
        None,
        WalBatchLimits::default(),
    )
}

#[test]
fn happy_path_enforces_exact_wal_and_barrier_order() -> Result<(), StorageJournalError> {
    let mut engine = new_engine()?;
    let mut backend = MockWalBackend::default();
    let tx_id = TxId::new(1)?;
    let file_id = FileId::from_bytes([0xAA; 16]);

    engine.begin_tx(tx_id, ManifestGeneration::new(1), WriterLeaseEpoch::new(1))?;
    assert_eq!(engine.state(), TransactionState::Init);

    engine.enter_writing_data()?;
    assert_eq!(engine.state(), TransactionState::WritingData);

    let op0 = engine.append_op(
        &mut backend.sink,
        file_id,
        FileGeneration::new(1),
        TxOpKind::ChunkRefPut {
            chunk_index: 0,
            record_generation: RecordGeneration::new(1),
            plaintext_len: 4096,
        },
    )?;
    assert_eq!(op0.get(), 0);
    assert_eq!(engine.state(), TransactionState::JournaledOps);

    engine.flush_data(&mut backend.barrier)?;
    assert_eq!(engine.state(), TransactionState::DataFlushed);

    let commit_seq = engine.append_commit(&mut backend.sink, 1, JournalSeq::new(2))?;
    assert_eq!(commit_seq, JournalSeq::new(3));
    assert_eq!(engine.state(), TransactionState::CommitAppended);

    let committed_gen = engine.flush_journal_commit(&mut backend.barrier)?;
    assert_eq!(committed_gen, ManifestGeneration::new(2));
    assert_eq!(engine.state(), TransactionState::CommittedDurable);

    let auth =
        engine.mark_checkpointed(&mut backend.sink, &mut backend.barrier, JournalSeq::new(4))?;
    assert_eq!(auth.generation(), ManifestGeneration::new(2));
    assert_eq!(auth.marker_seq(), JournalSeq::new(4));
    assert_eq!(auth.safe_reclaim_before_seq(), JournalSeq::new(4));
    assert_eq!(engine.state(), TransactionState::Checkpointed);
    assert_eq!(
        backend.barrier.barrier_log,
        vec![
            "data_flush",
            "journal_flush",
            "publication_flush",
            "checkpoint_marker_flush",
        ]
    );
    assert_eq!(
        backend
            .sink
            .records
            .iter()
            .map(WalRecord::kind)
            .collect::<Vec<_>>(),
        vec![
            JournalRecordKind::TxBegin,
            JournalRecordKind::TxOp,
            JournalRecordKind::TxCommit,
            JournalRecordKind::CheckpointMarker,
        ]
    );
    Ok(())
}

#[test]
fn commit_before_data_flush_is_rejected() -> Result<(), StorageJournalError> {
    let mut engine = new_engine()?;
    let mut backend = MockWalBackend::default();
    engine.begin_tx(
        TxId::new(1)?,
        ManifestGeneration::new(1),
        WriterLeaseEpoch::new(1),
    )?;
    engine.enter_writing_data()?;
    engine.append_op(
        &mut backend.sink,
        FileId::from_bytes([1; 16]),
        FileGeneration::new(1),
        TxOpKind::NamespaceRename,
    )?;

    let res = engine.append_commit(&mut backend.sink, 1, JournalSeq::new(2));
    assert_eq!(res, Err(StorageJournalError::IllegalTransition));
    Ok(())
}

#[test]
fn journal_flush_failure_after_commit_append_enters_commit_outcome_unknown()
-> Result<(), StorageJournalError> {
    let mut engine = new_engine()?;
    let mut backend = MockWalBackend::default();
    backend.barrier.fail_journal_flush = true;

    engine.begin_tx(
        TxId::new(1)?,
        ManifestGeneration::new(1),
        WriterLeaseEpoch::new(1),
    )?;
    engine.enter_writing_data()?;
    engine.append_op(
        &mut backend.sink,
        FileId::from_bytes([2; 16]),
        FileGeneration::new(1),
        TxOpKind::NamespaceDelete,
    )?;
    engine.flush_data(&mut backend.barrier)?;
    engine.append_commit(&mut backend.sink, 1, JournalSeq::new(2))?;

    let res = engine.flush_journal_commit(&mut backend.barrier);
    assert_eq!(res, Err(StorageJournalError::CommitOutcomeUnknown));
    assert_eq!(engine.state(), TransactionState::CommitOutcomeUnknown);
    assert_eq!(
        engine.active_committed_generation(),
        ManifestGeneration::new(1)
    );

    let abort_res = engine.abort_tx(&mut backend.sink, AbortReasonCode::PreCommitFailure);
    assert_eq!(abort_res, Err(StorageJournalError::CommitOutcomeUnknown));
    Ok(())
}

#[test]
fn data_flush_failure_aborts_cleanly_without_commit_record() -> Result<(), StorageJournalError> {
    let mut engine = new_engine()?;
    let mut backend = MockWalBackend::default();
    backend.barrier.fail_data_flush = true;

    engine.begin_tx(
        TxId::new(1)?,
        ManifestGeneration::new(1),
        WriterLeaseEpoch::new(1),
    )?;
    engine.enter_writing_data()?;
    engine.append_op(
        &mut backend.sink,
        FileId::from_bytes([3; 16]),
        FileGeneration::new(1),
        TxOpKind::FileMetaUpdate { logical_len: 128 },
    )?;

    let res = engine.flush_data(&mut backend.barrier);
    assert_eq!(res, Err(StorageJournalError::DurabilityBarrierFailed));
    assert_eq!(engine.state(), TransactionState::Aborted);
    assert_eq!(
        engine.active_committed_generation(),
        ManifestGeneration::new(1)
    );
    // Unterminated TxBegin + TxOp remain in journal without TxCommit; next_seq stays monotonic.
    assert_eq!(backend.sink.records.len(), 2);
    assert_eq!(engine.next_seq(), JournalSeq::new(3));
    assert!(
        backend
            .sink
            .records
            .iter()
            .all(|r| r.kind() != JournalRecordKind::TxCommit)
    );

    // Subsequent transaction starts from seq 3 with fresh TxId and never reuses seq 1..2.
    backend.barrier.fail_data_flush = false;
    engine.begin_tx(
        TxId::new(2)?,
        ManifestGeneration::new(1),
        WriterLeaseEpoch::new(1),
    )?;
    engine.enter_writing_data()?;
    engine.append_op(
        &mut backend.sink,
        FileId::from_bytes([3; 16]),
        FileGeneration::new(2),
        TxOpKind::FileMetaUpdate { logical_len: 256 },
    )?;
    assert_eq!(engine.next_seq(), JournalSeq::new(5));
    Ok(())
}

#[test]
fn op_count_mismatch_fails_closed() -> Result<(), StorageJournalError> {
    let mut engine = new_engine()?;
    let mut backend = MockWalBackend::default();
    engine.begin_tx(
        TxId::new(1)?,
        ManifestGeneration::new(1),
        WriterLeaseEpoch::new(1),
    )?;
    engine.enter_writing_data()?;
    engine.append_op(
        &mut backend.sink,
        FileId::from_bytes([4; 16]),
        FileGeneration::new(1),
        TxOpKind::TruncateExtend {
            new_logical_len: 64,
        },
    )?;
    engine.flush_data(&mut backend.barrier)?;

    let res = engine.append_commit(&mut backend.sink, 99, JournalSeq::new(2));
    assert_eq!(res, Err(StorageJournalError::SequenceOrGenerationConflict));
    assert_eq!(engine.state(), TransactionState::FailedClosed);
    Ok(())
}

#[test]
fn tx_id_reuse_and_batch_limit_are_rejected() -> Result<(), StorageJournalError> {
    let mut engine = TransactionEngine::new(
        JournalBackendId::from_bytes([0x01; 16]),
        ManifestGeneration::new(1),
        JournalSeq::new(1),
        Some(TxId::new(5)?),
        WalBatchLimits { max_ops_per_tx: 1 },
    )?;
    let mut backend = MockWalBackend::default();

    let reuse_res = engine.begin_tx(
        TxId::new(5)?,
        ManifestGeneration::new(1),
        WriterLeaseEpoch::new(1),
    );
    assert_eq!(
        reuse_res,
        Err(StorageJournalError::SequenceOrGenerationConflict)
    );

    engine.begin_tx(
        TxId::new(6)?,
        ManifestGeneration::new(1),
        WriterLeaseEpoch::new(1),
    )?;
    engine.enter_writing_data()?;
    engine.append_op(
        &mut backend.sink,
        FileId::from_bytes([5; 16]),
        FileGeneration::new(1),
        TxOpKind::NamespaceRename,
    )?;

    let limit_res = engine.append_op(
        &mut backend.sink,
        FileId::from_bytes([5; 16]),
        FileGeneration::new(1),
        TxOpKind::NamespaceDelete,
    );
    assert_eq!(limit_res, Err(StorageJournalError::ResourceLimitExceeded));
    Ok(())
}

#[test]
fn indeterminate_commit_append_enters_commit_outcome_unknown_without_abort_or_retry()
-> Result<(), StorageJournalError> {
    let mut engine = new_engine()?;
    let mut backend = MockWalBackend::default();
    // Call 1 = TxBegin, Call 2 = TxOp, Call 3 = TxCommit (records then returns IndeterminateTail)
    backend.sink.fail_append_on_call = Some((3, AppendFailureMode::RecordThenIndeterminateTail));

    engine.begin_tx(
        TxId::new(1)?,
        ManifestGeneration::new(1),
        WriterLeaseEpoch::new(1),
    )?;
    engine.enter_writing_data()?;
    engine.append_op(
        &mut backend.sink,
        FileId::from_bytes([6; 16]),
        FileGeneration::new(1),
        TxOpKind::NamespaceRename,
    )?;
    engine.flush_data(&mut backend.barrier)?;

    let commit_res = engine.append_commit(&mut backend.sink, 1, JournalSeq::new(2));
    assert_eq!(commit_res, Err(StorageJournalError::CommitOutcomeUnknown));
    assert_eq!(engine.state(), TransactionState::CommitOutcomeUnknown);

    // Caller must not be able to abort or retry with the same JournalSeq.
    assert_eq!(
        engine.abort_tx(&mut backend.sink, AbortReasonCode::CallerCancelled),
        Err(StorageJournalError::CommitOutcomeUnknown)
    );
    assert_eq!(
        engine.append_commit(&mut backend.sink, 1, JournalSeq::new(2)),
        Err(StorageJournalError::CommitOutcomeUnknown)
    );
    assert_eq!(backend.sink.records.len(), 3);
    Ok(())
}

#[test]
fn mismatched_successful_commit_receipt_enters_commit_outcome_unknown()
-> Result<(), StorageJournalError> {
    let mut engine = new_engine()?;
    let mut backend = MockWalBackend::default();
    // Calls 1 and 2 append TxBegin and TxOp; call 3 appends TxCommit but returns
    // a receipt bound to a different backend, so the durable outcome is unknown.
    backend.sink.mismatch_receipt_on_call = Some(3);

    engine.begin_tx(
        TxId::new(1)?,
        ManifestGeneration::new(1),
        WriterLeaseEpoch::new(1),
    )?;
    engine.enter_writing_data()?;
    engine.append_op(
        &mut backend.sink,
        FileId::from_bytes([0x44; 16]),
        FileGeneration::new(1),
        TxOpKind::NamespaceRename,
    )?;
    engine.flush_data(&mut backend.barrier)?;

    assert_eq!(
        engine.append_commit(&mut backend.sink, 1, JournalSeq::new(2)),
        Err(StorageJournalError::CommitOutcomeUnknown)
    );
    assert_eq!(engine.state(), TransactionState::CommitOutcomeUnknown);
    assert_eq!(backend.sink.records.len(), 3);
    assert_eq!(
        engine.abort_tx(&mut backend.sink, AbortReasonCode::CallerCancelled),
        Err(StorageJournalError::CommitOutcomeUnknown)
    );
    assert_eq!(
        engine.append_commit(&mut backend.sink, 1, JournalSeq::new(2)),
        Err(StorageJournalError::CommitOutcomeUnknown)
    );
    assert_eq!(backend.sink.records.len(), 3);
    Ok(())
}

#[test]
fn indeterminate_begin_op_and_abort_appends_fail_closed() -> Result<(), StorageJournalError> {
    // 1. Indeterminate TxBegin append must NOT classify as Aborted or allow seq reuse.
    let mut engine_begin = new_engine()?;
    let mut backend_begin = MockWalBackend::default();
    backend_begin.sink.fail_append_on_call =
        Some((1, AppendFailureMode::RecordThenIndeterminateTail));
    engine_begin.begin_tx(
        TxId::new(1)?,
        ManifestGeneration::new(1),
        WriterLeaseEpoch::new(1),
    )?;
    engine_begin.enter_writing_data()?;
    let res_begin = engine_begin.append_op(
        &mut backend_begin.sink,
        FileId::from_bytes([7; 16]),
        FileGeneration::new(1),
        TxOpKind::NamespaceRename,
    );
    assert_eq!(res_begin, Err(StorageJournalError::FailedClosed));
    assert_eq!(engine_begin.state(), TransactionState::FailedClosed);
    assert_eq!(
        engine_begin.begin_tx(
            TxId::new(2)?,
            ManifestGeneration::new(1),
            WriterLeaseEpoch::new(1),
        ),
        Err(StorageJournalError::FailedClosed)
    );

    // 2. Indeterminate TxOp append must fail closed.
    let mut engine_op = new_engine()?;
    let mut backend_op = MockWalBackend::default();
    backend_op.sink.fail_append_on_call = Some((2, AppendFailureMode::RecordThenIndeterminateTail));
    engine_op.begin_tx(
        TxId::new(1)?,
        ManifestGeneration::new(1),
        WriterLeaseEpoch::new(1),
    )?;
    engine_op.enter_writing_data()?;
    let res_op = engine_op.append_op(
        &mut backend_op.sink,
        FileId::from_bytes([8; 16]),
        FileGeneration::new(1),
        TxOpKind::NamespaceRename,
    );
    assert_eq!(res_op, Err(StorageJournalError::FailedClosed));
    assert_eq!(engine_op.state(), TransactionState::FailedClosed);

    // 3. Indeterminate TxAbort append must fail closed.
    let mut engine_abort = new_engine()?;
    let mut backend_abort = MockWalBackend::default();
    backend_abort.sink.fail_append_on_call =
        Some((3, AppendFailureMode::RecordThenIndeterminateTail));
    engine_abort.begin_tx(
        TxId::new(1)?,
        ManifestGeneration::new(1),
        WriterLeaseEpoch::new(1),
    )?;
    engine_abort.enter_writing_data()?;
    engine_abort.append_op(
        &mut backend_abort.sink,
        FileId::from_bytes([9; 16]),
        FileGeneration::new(1),
        TxOpKind::NamespaceDelete,
    )?;
    let res_abort =
        engine_abort.abort_tx(&mut backend_abort.sink, AbortReasonCode::CallerCancelled);
    assert_eq!(res_abort, Err(StorageJournalError::FailedClosed));
    assert_eq!(engine_abort.state(), TransactionState::FailedClosed);
    Ok(())
}

#[test]
fn zero_bytes_written_append_error_is_safely_retryable() -> Result<(), StorageJournalError> {
    let mut engine = new_engine()?;
    let mut backend = MockWalBackend::default();
    // Call 2 is TxOp; fail with guaranteed zero bytes written.
    backend.sink.fail_append_on_call = Some((2, AppendFailureMode::ZeroBytesWritten));

    engine.begin_tx(
        TxId::new(1)?,
        ManifestGeneration::new(1),
        WriterLeaseEpoch::new(1),
    )?;
    engine.enter_writing_data()?;

    let first_try = engine.append_op(
        &mut backend.sink,
        FileId::from_bytes([10; 16]),
        FileGeneration::new(1),
        TxOpKind::NamespaceRename,
    );
    assert_eq!(first_try, Err(StorageJournalError::JournalSinkFailed));
    assert_eq!(engine.state(), TransactionState::JournaledOps);
    assert_eq!(engine.next_seq(), JournalSeq::new(2));

    // Retry succeeds cleanly at seq 2 without duplicate TxBegin or seq gap.
    let retry_op = engine.append_op(
        &mut backend.sink,
        FileId::from_bytes([10; 16]),
        FileGeneration::new(1),
        TxOpKind::NamespaceRename,
    )?;
    assert_eq!(retry_op.get(), 0);
    assert_eq!(engine.next_seq(), JournalSeq::new(3));
    assert_eq!(backend.sink.records.len(), 2);
    Ok(())
}

#[test]
fn unrelated_backend_barrier_cannot_advance_committed_generation() -> Result<(), StorageJournalError>
{
    let mut engine = new_engine()?;
    let mut primary = MockWalBackend::new(0x01);
    let mut unrelated = MockWalBackend::new(0x99);

    engine.begin_tx(
        TxId::new(1)?,
        ManifestGeneration::new(1),
        WriterLeaseEpoch::new(1),
    )?;
    engine.enter_writing_data()?;
    engine.append_op(
        &mut primary.sink,
        FileId::from_bytes([11; 16]),
        FileGeneration::new(1),
        TxOpKind::NamespaceRename,
    )?;
    engine.flush_data(&mut primary.barrier)?;
    engine.append_commit(&mut primary.sink, 1, JournalSeq::new(2))?;

    let wrong_flush = engine.flush_journal_commit(&mut unrelated.barrier);
    assert_eq!(wrong_flush, Err(StorageJournalError::CommitOutcomeUnknown));
    assert_eq!(engine.state(), TransactionState::CommitOutcomeUnknown);
    assert_eq!(
        engine.abort_tx(&mut primary.sink, AbortReasonCode::CallerCancelled),
        Err(StorageJournalError::CommitOutcomeUnknown)
    );
    assert_eq!(
        engine.active_committed_generation(),
        ManifestGeneration::new(1)
    );
    Ok(())
}

#[test]
fn checkpoint_failure_between_steps_prevents_duplicate_marker_and_unsafe_reclaim()
-> Result<(), StorageJournalError> {
    // Step 1a failure (guaranteed NotPublished before marker append): safe to retry once.
    let mut engine1 = new_engine()?;
    let mut backend1 = MockWalBackend::default();
    backend1.barrier.fail_pub_flush = Some(PublicationFailureMode::NotPublished);

    engine1.begin_tx(
        TxId::new(1)?,
        ManifestGeneration::new(1),
        WriterLeaseEpoch::new(1),
    )?;
    engine1.enter_writing_data()?;
    engine1.append_op(
        &mut backend1.sink,
        FileId::from_bytes([12; 16]),
        FileGeneration::new(1),
        TxOpKind::NamespaceRename,
    )?;
    engine1.flush_data(&mut backend1.barrier)?;
    engine1.append_commit(&mut backend1.sink, 1, JournalSeq::new(2))?;
    engine1.flush_journal_commit(&mut backend1.barrier)?;

    let pub_err = engine1.mark_checkpointed(
        &mut backend1.sink,
        &mut backend1.barrier,
        JournalSeq::new(4),
    );
    assert_eq!(pub_err, Err(StorageJournalError::DurabilityBarrierFailed));
    assert_eq!(engine1.state(), TransactionState::CommittedDurable);
    assert_eq!(engine1.next_seq(), JournalSeq::new(4));
    assert!(backend1.barrier.published_generations.is_empty());
    assert_eq!(backend1.sink.records.len(), 3); // No CheckpointMarker emitted yet

    backend1.barrier.fail_pub_flush = None;
    let auth = engine1.mark_checkpointed(
        &mut backend1.sink,
        &mut backend1.barrier,
        JournalSeq::new(4),
    )?;
    assert_eq!(auth.marker_seq(), JournalSeq::new(4));
    assert_eq!(engine1.state(), TransactionState::Checkpointed);
    assert_eq!(backend1.sink.records.len(), 4);

    // Step 1b failure (IndeterminatePublication after root published): must fail closed & block retry.
    let mut engine_indet = new_engine()?;
    let mut backend_indet = MockWalBackend::default();
    backend_indet.barrier.fail_pub_flush = Some(PublicationFailureMode::PublishedThenIndeterminate);

    engine_indet.begin_tx(
        TxId::new(1)?,
        ManifestGeneration::new(1),
        WriterLeaseEpoch::new(1),
    )?;
    engine_indet.enter_writing_data()?;
    engine_indet.append_op(
        &mut backend_indet.sink,
        FileId::from_bytes([14; 16]),
        FileGeneration::new(1),
        TxOpKind::NamespaceRename,
    )?;
    engine_indet.flush_data(&mut backend_indet.barrier)?;
    engine_indet.append_commit(&mut backend_indet.sink, 1, JournalSeq::new(2))?;
    engine_indet.flush_journal_commit(&mut backend_indet.barrier)?;

    let indet_err = engine_indet.mark_checkpointed(
        &mut backend_indet.sink,
        &mut backend_indet.barrier,
        JournalSeq::new(4),
    );
    assert_eq!(indet_err, Err(StorageJournalError::FailedClosed));
    assert_eq!(engine_indet.state(), TransactionState::FailedClosed);
    assert_eq!(
        backend_indet.barrier.published_generations,
        vec![ManifestGeneration::new(2)]
    );
    assert_eq!(backend_indet.sink.records.len(), 3);

    backend_indet.barrier.fail_pub_flush = None;
    let retry_indet = engine_indet.mark_checkpointed(
        &mut backend_indet.sink,
        &mut backend_indet.barrier,
        JournalSeq::new(4),
    );
    assert_eq!(retry_indet, Err(StorageJournalError::FailedClosed));
    assert_eq!(backend_indet.sink.records.len(), 3);

    // Step 3 failure (marker flush fails after CheckpointMarker append): must fail closed & block retry.
    let mut engine2 = new_engine()?;
    let mut backend2 = MockWalBackend::default();
    backend2.barrier.fail_marker_flush = true;

    engine2.begin_tx(
        TxId::new(1)?,
        ManifestGeneration::new(1),
        WriterLeaseEpoch::new(1),
    )?;
    engine2.enter_writing_data()?;
    engine2.append_op(
        &mut backend2.sink,
        FileId::from_bytes([13; 16]),
        FileGeneration::new(1),
        TxOpKind::NamespaceRename,
    )?;
    engine2.flush_data(&mut backend2.barrier)?;
    engine2.append_commit(&mut backend2.sink, 1, JournalSeq::new(2))?;
    engine2.flush_journal_commit(&mut backend2.barrier)?;

    let marker_flush_err = engine2.mark_checkpointed(
        &mut backend2.sink,
        &mut backend2.barrier,
        JournalSeq::new(4),
    );
    assert_eq!(marker_flush_err, Err(StorageJournalError::FailedClosed));
    assert_eq!(engine2.state(), TransactionState::FailedClosed);
    assert_eq!(engine2.next_seq(), JournalSeq::new(5));
    assert_eq!(backend2.sink.records.len(), 4);

    // Retry must be rejected so no duplicate CheckpointMarker can be emitted.
    backend2.barrier.fail_marker_flush = false;
    let retry_err = engine2.mark_checkpointed(
        &mut backend2.sink,
        &mut backend2.barrier,
        JournalSeq::new(4),
    );
    assert_eq!(retry_err, Err(StorageJournalError::FailedClosed));
    assert_eq!(backend2.sink.records.len(), 4);
    Ok(())
}
