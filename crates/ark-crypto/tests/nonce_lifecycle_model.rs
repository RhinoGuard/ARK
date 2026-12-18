//! Executable #78 fault model. The disk image models an atomic authenticated
//! ceiling and active key. Its two outcomes bracket a #93 barrier failure.
//! All keys, epochs and salts here are public fixtures.
#![allow(clippy::unwrap_used)] // Test fixture failures must fail the test.
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy)]
struct Image {
    key: u8,
    epoch: u64,
    ceiling: u64,
}
struct Writer {
    disk: Image,
    next: u64,
    lease: Arc<()>,
    writable: bool,
}
struct Ticket {
    lease: Arc<()>,
    counter: u64,
}
#[derive(Debug, PartialEq, Eq)]
enum Failure {
    ReadOnly,
    Overflow,
    Interrupted,
    Stale,
}
#[derive(Clone, Copy)]
enum Barrier {
    Durable,
    CutBefore,
    CutAfter,
}

impl Writer {
    fn recover(disk: Image, suspected_restore: bool) -> Self {
        Self {
            disk,
            next: disk.ceiling,
            lease: Arc::new(()),
            writable: !suspected_restore,
        }
    }
    // The test fixture key stands for actual independent key material.
    fn rotate(&mut self, fresh_key: u8, barrier: Barrier) -> Result<(), Failure> {
        if self.writable || self.disk.key == fresh_key {
            return Err(Failure::ReadOnly);
        }
        let epoch = self.disk.epoch.checked_add(1).ok_or(Failure::Overflow)?;
        if !matches!(barrier, Barrier::CutBefore) {
            self.disk = Image {
                key: fresh_key,
                epoch,
                ceiling: 0,
            };
        }
        if !matches!(barrier, Barrier::Durable) {
            return Err(Failure::Interrupted);
        }
        *self = Self::recover(self.disk, false);
        Ok(())
    }
    fn reserve(&mut self, barrier: Barrier) -> Result<Ticket, Failure> {
        if !self.writable {
            return Err(Failure::ReadOnly);
        }
        if self.next == self.disk.ceiling {
            let end = self.next.checked_add(4).ok_or(Failure::Overflow)?;
            if !matches!(barrier, Barrier::CutBefore) {
                self.disk.ceiling = end;
            }
            if !matches!(barrier, Barrier::Durable) {
                self.writable = false;
                return Err(Failure::Interrupted);
            }
        }
        let ticket = Ticket {
            lease: Arc::clone(&self.lease),
            counter: self.next,
        };
        self.next += 1;
        Ok(ticket)
    }
    // Called with exclusive writer access throughout consumption.
    fn consume(&self, ticket: Ticket) -> Result<(u8, u64, u64), Failure> {
        if !self.writable || !Arc::ptr_eq(&self.lease, &ticket.lease) {
            return Err(Failure::Stale);
        }
        Ok((self.disk.key, self.disk.epoch, ticket.counter))
    }
}
const START: Image = Image {
    key: 1,
    epoch: 1,
    ceiling: 0,
};

#[test]
fn crash_at_each_side_of_reservation_barrier() {
    for (cut, recovered_start) in [(Barrier::CutBefore, 0), (Barrier::CutAfter, 4)] {
        let mut writer = Writer::recover(START, false);
        assert!(matches!(writer.reserve(cut), Err(Failure::Interrupted)));
        assert!(matches!(
            writer.reserve(Barrier::Durable),
            Err(Failure::ReadOnly)
        ));
        let mut restarted = Writer::recover(writer.disk, false);
        assert_eq!(
            restarted.reserve(Barrier::Durable).unwrap().counter,
            recovered_start
        );
    }
}
#[test]
fn interrupted_record_and_lost_lease() {
    let mut writer = Writer::recover(START, false);
    let sealed = writer.reserve(Barrier::Durable).unwrap();
    let before = writer.consume(sealed).unwrap();
    let abandoned = writer.reserve(Barrier::Durable).unwrap();
    // Ciphertext was generated; its journal append never completed.
    writer = Writer::recover(writer.disk, false);
    assert_eq!(writer.consume(abandoned), Err(Failure::Stale));
    let retry = writer.reserve(Barrier::Durable).unwrap();
    assert_eq!(retry.counter, 4);
    assert_ne!(before, writer.consume(retry).unwrap());
}
#[test]
fn concurrent_requests_do_not_repeat_pairs() {
    let writer = Arc::new(Mutex::new(Writer::recover(START, false)));
    let workers: Vec<_> = (0..8)
        .map(|_| {
            let writer = Arc::clone(&writer);
            std::thread::spawn(move || {
                (0..32)
                    .map(|_| {
                        let mut writer = writer.lock().unwrap();
                        let ticket = writer.reserve(Barrier::Durable).unwrap();
                        writer.consume(ticket).unwrap()
                    })
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    let pairs: BTreeSet<_> = workers
        .into_iter()
        .flat_map(|w| w.join().unwrap())
        .collect();
    assert_eq!(pairs.len(), 256);
}
#[test]
fn restore_requires_complete_fresh_key_transition() {
    let mut source = Writer::recover(START, false);
    let t = source.reserve(Barrier::Durable).unwrap();
    let prior = source.consume(t).unwrap();
    let mut restored = Writer::recover(START, true);
    assert!(matches!(
        restored.reserve(Barrier::Durable),
        Err(Failure::ReadOnly)
    ));
    assert_eq!(
        restored.rotate(START.key, Barrier::Durable),
        Err(Failure::ReadOnly)
    );
    for barrier in [Barrier::CutBefore, Barrier::CutAfter] {
        let mut branch = Writer::recover(START, true);
        assert_eq!(branch.rotate(2, barrier), Err(Failure::Interrupted));
        assert!(matches!(
            branch.reserve(Barrier::Durable),
            Err(Failure::ReadOnly)
        ));
        assert!(matches!(
            Writer::recover(branch.disk, true).reserve(Barrier::Durable),
            Err(Failure::ReadOnly)
        ));
    }
    restored.rotate(2, Barrier::Durable).unwrap();
    let mut verified = restored;
    let t = verified.reserve(Barrier::Durable).unwrap();
    assert_ne!(prior.0, verified.consume(t).unwrap().0);
}
#[test]
fn overflowing_reservation_leaves_ceiling_intact() {
    let mut writer = Writer::recover(
        Image {
            ceiling: u64::MAX - 2,
            ..START
        },
        false,
    );
    assert!(matches!(
        writer.reserve(Barrier::Durable),
        Err(Failure::Overflow)
    ));
    assert_eq!(writer.disk.ceiling, u64::MAX - 2);
}
