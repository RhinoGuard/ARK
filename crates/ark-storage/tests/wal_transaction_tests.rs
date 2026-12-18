//! Unit and negative tests for `ST-14` WAL append and durable commit-barrier ordering.

use ark_storage::error::StorageJournalError;
use ark_storage::journal::{
    AbortReasonCode, FileGeneration, FileId, JournalRecordKind, JournalSeq, ManifestGeneration,
    RecordGeneration, TxId, TxOpKind, WalBatchLimits, WalRecord, WriterLeaseEpoch,
};
use ark_storage::transaction::{
    DurableIoBarrier, JournalSink, TransactionEngine, TransactionState,
};

#[derive(Default)]
struct MockSink {
    records: Vec<WalRecord>,
    fail_append_on_call: Option<usize>,
    append_calls: usize,
}

impl JournalSink for MockSink {
    fn append_record(&mut self, record: &WalRecord) -> Result<(), StorageJournalError> {
        self.append_calls += 1;
        if self.fail_append_on_call == Some(self.append_calls) {
            return Err(StorageJournalError::JournalSinkFailed);
        }
        self.records.push(*record);
        Ok(())
    }
}

#[derive(Default)]
struct MockBarrier {
    barrier_log: Vec<&'static str>,
    fail_data_flush: bool,
    fail_journal_flush: bool,
    fail_pub_flush: bool,
}

impl DurableIoBarrier for MockBarrier {
    fn flush_data_barrier(&mut self) -> Result<(), StorageJournalError> {
        self.barrier_log.push("data_flush");
        if self.fail_data_flush {
            return Err(StorageJournalError::DurabilityBarrierFailed);
        }
        Ok(())
    }

    fn flush_journal_barrier(&mut self) -> Result<(), StorageJournalError> {
        self.barrier_log.push("journal_flush");
        if self.fail_journal_flush {
            return Err(StorageJournalError::DurabilityBarrierFailed);
        }
        Ok(())
    }

    fn flush_publication_barrier(&mut self) -> Result<(), StorageJournalError> {
        self.barrier_log.push("publication_flush");
        if self.fail_pub_flush {
            return Err(StorageJournalError::DurabilityBarrierFailed);
        }
        Ok(())
    }
}

#[derive(Default)]
struct MockWalBackend {
    sink: MockSink,
    barrier: MockBarrier,
}

fn new_engine() -> Result<TransactionEngine, StorageJournalError> {
    TransactionEngine::new(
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

    engine.mark_checkpointed(&mut backend.sink, &mut backend.barrier, JournalSeq::new(4))?;
    assert_eq!(engine.state(), TransactionState::Checkpointed);
    assert_eq!(
        backend.barrier.barrier_log,
        vec!["data_flush", "journal_flush", "publication_flush"]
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
    let mut backend = MockWalBackend {
        barrier: MockBarrier {
            fail_journal_flush: true,
            ..Default::default()
        },
        ..Default::default()
    };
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
    let mut backend = MockWalBackend {
        barrier: MockBarrier {
            fail_data_flush: true,
            ..Default::default()
        },
        ..Default::default()
    };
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
    assert!(
        backend
            .sink
            .records
            .iter()
            .all(|r| r.kind() != JournalRecordKind::TxCommit)
    );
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
