//! Bounded detached XChaCha20-Poly1305 operations for authenticated Storage records.
//! ST-08 owns durable reservation issuance and writer fencing. ST-09 owns framing
//! and validation of version/flag registries before constructing expected AAD.
//! Caller-owned plaintext, registers, OS paging and allocator copies are outside
//! the zeroization guarantee. Successful opens return an owned, wiping buffer.

use crate::kdf::{HkdfIkm, HkdfKeyPurpose, derive_purpose_subkey};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, aead::AeadInPlace};
use std::fmt;
use zeroize::{ZeroizeOnDrop, Zeroizing};

/// Operational allocation ceiling, independent of the on-disk chunk size.
pub const MAX_RECORD_BYTES: usize = 4 * 1024 * 1024;

/// Purpose-bound key selection.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Immutable file payload.
    DataChunk,
    /// Authenticated namespace root.
    ManifestMetadata,
    /// Transaction journal.
    JournalRecord,
}

/// Purpose-specific, fixed-width fields in ST-06 order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RecordBinding {
    /// File identity and logical chunk coordinate.
    DataChunk {
        /// File identifier.
        file: [u8; 16],
        /// Zero-based index.
        index: u64,
    },
    /// Committed manifest identity.
    ManifestMetadata {
        /// Expected manifest generation.
        generation: u64,
    },
    /// Transaction and journal coordinates.
    JournalRecord {
        /// Transaction identifier.
        transaction: [u8; 16],
        /// Workspace generation.
        workspace_generation: u64,
        /// Manifest generation.
        manifest_generation: u64,
        /// WAL sequence.
        sequence: u64,
    },
}

/// Parsed or staged metadata. These fields alone cannot authorize an AEAD operation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct RecordAadFields {
    /// Storage format version.
    pub format: u16,
    /// Metadata schema version.
    pub schema: u16,
    /// Registered cipher suite.
    pub suite: u16,
    /// Expected workspace.
    pub workspace: [u8; 16],
    /// Immutable physical record identity.
    pub record: [u8; 16],
    /// Immutable physical generation.
    pub generation: u64,
    /// Authenticated key generation.
    pub key_epoch: u64,
    /// Interpretation-critical flags.
    pub flags: u32,
    /// Exactly one purpose-specific suffix.
    pub binding: RecordBinding,
}

/// Immutable reference resolved by the trusted ST-09 Storage boundary: a pinned
/// authenticated manifest/root/journal reference for reads, or a validated
/// transaction descriptor for writes. The selected local registry entry and the
/// expected fields must come from independent authorities. The record header
/// must never supply either authority. Until ST-09 provides that integration,
/// only module tests issue references; there is no public constructor.
pub struct StorageAadReference {
    expected: RecordAadFields,
    profile: AadProfile,
}

// One reviewed combination of storage format, schema and cipher suite.
// No persisted registry numbers or flag assignments are selected in ST-07.
struct AadProfile {
    format: u16,
    schema: u16,
    suite: u16,
    known_critical_flags: u32,
}

impl StorageAadReference {
    /// Bind candidate metadata to the selected registry entry and the exact
    /// immutable reference. Generation equality includes the variant-specific
    /// manifest/workspace generations. Selection of a legal parent/target
    /// transition is the trusted resolver's responsibility.
    pub fn bind(&self, candidate: &RecordAadFields) -> Result<CanonicalStorageAad, AeadError> {
        if candidate.format != self.profile.format
            || candidate.schema != self.profile.schema
            || candidate.suite != self.profile.suite
            || candidate.flags & !self.profile.known_critical_flags != 0
            || candidate != &self.expected
        {
            return Err(AeadError::AuthenticationFailed);
        }
        Ok(CanonicalStorageAad(self.expected))
    }
}

/// Checked snapshot of record AAD. Both AEAD entry points require this type.
///
/// ```compile_fail,E0423
/// use ark_crypto::storage_aead::{CanonicalStorageAad, RecordAadFields};
/// fn unchecked(fields: RecordAadFields) -> CanonicalStorageAad {
///     CanonicalStorageAad(fields)
/// }
/// ```
/// A raw record cannot be passed to either operation:
/// ```compile_fail,E0308
/// use ark_crypto::storage_aead::{RecordAadFields, ReservedNonce, StorageAeadContext};
/// fn unchecked(ctx: &StorageAeadContext, token: ReservedNonce<'_>, raw: &RecordAadFields) {
///     let _ = ctx.seal(token, raw, b"record");
/// }
/// ```
/// ```compile_fail,E0308
/// use ark_crypto::storage_aead::{RecordAadFields, StorageAeadContext};
/// fn unchecked(ctx: &StorageAeadContext, raw: &RecordAadFields) {
///     let _ = ctx.open(&[0; 24], raw, &[], &[0; 16]);
/// }
/// ```
pub struct CanonicalStorageAad(RecordAadFields);

impl RecordAadFields {
    fn purpose(&self) -> Purpose {
        match self.binding {
            RecordBinding::DataChunk { .. } => Purpose::DataChunk,
            RecordBinding::ManifestMetadata { .. } => Purpose::ManifestMetadata,
            RecordBinding::JournalRecord { .. } => Purpose::JournalRecord,
        }
    }

    fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(101);
        for value in [1, self.format, self.schema, self.suite] {
            bytes.extend(value.to_be_bytes());
        }
        bytes.extend(self.workspace);
        bytes.push(match self.purpose() {
            Purpose::DataChunk => 1,
            Purpose::ManifestMetadata => 2,
            Purpose::JournalRecord => 3,
        });
        bytes.extend(self.record);
        bytes.extend(self.generation.to_be_bytes());
        bytes.extend(self.key_epoch.to_be_bytes());
        bytes.extend(self.flags.to_be_bytes());
        match self.binding {
            RecordBinding::DataChunk { file, index } => {
                bytes.extend(file);
                bytes.extend(index.to_be_bytes());
            }
            RecordBinding::ManifestMetadata { generation } => {
                bytes.extend(generation.to_be_bytes())
            }
            RecordBinding::JournalRecord {
                transaction,
                workspace_generation,
                manifest_generation,
                sequence,
            } => {
                bytes.extend(transaction);
                for n in [workspace_generation, manifest_generation, sequence] {
                    bytes.extend(n.to_be_bytes());
                }
            }
        }
        bytes
    }
}

/// Redacted failures with no record or secret data.
#[derive(Debug, PartialEq, Eq)]
pub enum AeadError {
    /// Invalid tag, record context or reservation.
    AuthenticationFailed,
    /// Operational size limit exceeded.
    PayloadTooLarge,
    /// Cipher or key initialization failed.
    EncryptionFailed,
}
impl fmt::Display for AeadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for AeadError {}

/// A consumed write capability. Only the trusted allocator may mint this after
/// durable reservation. The borrowed fence keeps writer revocation serialized
/// with sealing. There is deliberately no public issuer until ST-08.
/// Safe Rust callers can pass an issued capability to seal exactly once:
/// ```
/// use ark_crypto::storage_aead::{AeadError, CanonicalStorageAad, ReservedNonce, StorageAeadContext};
/// fn write(ctx: &StorageAeadContext, token: ReservedNonce<'_>, aad: &CanonicalStorageAad) -> Result<(), AeadError> {
///     ctx.seal(token, aad, b"record")?;
///     Ok(())
/// }
/// ```
/// ```compile_fail,E0382
/// use ark_crypto::storage_aead::{CanonicalStorageAad, ReservedNonce, StorageAeadContext};
/// fn reuse(ctx: &StorageAeadContext, token: ReservedNonce<'_>, aad: &CanonicalStorageAad) {
///     let _first = ctx.seal(token, aad, b"first");
///     let _again = ctx.seal(token, aad, b"second");
/// }
/// ```
/// ```compile_fail,E0451
/// use ark_crypto::storage_aead::{ReservedNonce, StorageAeadContext};
/// use std::sync::RwLockReadGuard;
/// fn forge<'a>(context: &'a StorageAeadContext, guard: RwLockReadGuard<'a, ()>) -> ReservedNonce<'a> {
///     ReservedNonce { context, nonce: [0;24], _fence: guard }
/// }
/// ```
/// ```compile_fail,E0277
/// use ark_crypto::storage_aead::ReservedNonce;
/// fn duplicate<T: Clone>() {}
/// duplicate::<ReservedNonce<'static>>();
/// ```
pub struct ReservedNonce<'a> {
    context: &'a StorageAeadContext,
    nonce: [u8; 24],
    _fence: std::sync::RwLockReadGuard<'a, ()>,
}

/// Non-secret outputs of a successful seal.
pub struct SealedRecord {
    /// Nonce for the persisted record.
    pub nonce: [u8; 24],
    /// Authenticated ciphertext.
    pub ciphertext: Vec<u8>,
    /// Detached Poly1305 tag.
    pub tag: [u8; 16],
}

/// Opaque, purpose-bound context for a single unlocked workspace key epoch.
pub struct StorageAeadContext {
    key: Zeroizing<[u8; 32]>,
    workspace: [u8; 16],
    key_epoch: u64,
    purpose: Purpose,
}
impl ZeroizeOnDrop for StorageAeadContext {}
impl fmt::Debug for StorageAeadContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StorageAeadContext([REDACTED])")
    }
}

impl StorageAeadContext {
    /// Called by the unlocked key owner with independent root material for the
    /// named workspace and epoch. Rotation requires a fresh root.
    pub fn derive(
        root: HkdfIkm<'_>,
        workspace: [u8; 16],
        key_epoch: u64,
        purpose: Purpose,
    ) -> Result<Self, AeadError> {
        let label = match purpose {
            Purpose::DataChunk => HkdfKeyPurpose::FileKey,
            Purpose::ManifestMetadata => HkdfKeyPurpose::MetadataKey,
            Purpose::JournalRecord => HkdfKeyPurpose::JournalKey,
        };
        let key =
            derive_purpose_subkey(root, None, label).map_err(|_| AeadError::EncryptionFailed)?;
        Ok(Self {
            key,
            workspace,
            key_epoch,
            purpose,
        })
    }
    fn check(&self, aad: &CanonicalStorageAad, len: usize) -> Result<(), AeadError> {
        if len > MAX_RECORD_BYTES {
            return Err(AeadError::PayloadTooLarge);
        }
        if self.workspace != aad.0.workspace
            || self.key_epoch != aad.0.key_epoch
            || self.purpose != aad.0.purpose()
        {
            return Err(AeadError::AuthenticationFailed);
        }
        Ok(())
    }
    /// Consumes the reservation even on failure. Caller retains responsibility for input plaintext.
    pub fn seal(
        &self,
        reservation: ReservedNonce<'_>,
        aad: &CanonicalStorageAad,
        plaintext: &[u8],
    ) -> Result<SealedRecord, AeadError> {
        self.check(aad, plaintext.len())?;
        if !std::ptr::eq(self, reservation.context) {
            return Err(AeadError::AuthenticationFailed);
        }
        self.encrypt(reservation.nonce, &aad.0.encode(), plaintext)
    }
    fn encrypt(
        &self,
        nonce: [u8; 24],
        aad: &[u8],
        plaintext: &[u8],
    ) -> Result<SealedRecord, AeadError> {
        let mut buffer = Zeroizing::new(plaintext.to_vec());
        let tag = XChaCha20Poly1305::new((&*self.key).into())
            .encrypt_in_place_detached((&nonce).into(), aad, &mut buffer)
            .map_err(|_| AeadError::EncryptionFailed)?;
        Ok(SealedRecord {
            nonce,
            ciphertext: std::mem::take(&mut *buffer),
            tag: tag.into(),
        })
    }
    /// Returns plaintext only after successful tag and expected-context verification.
    pub fn open(
        &self,
        nonce: &[u8; 24],
        aad: &CanonicalStorageAad,
        ciphertext: &[u8],
        tag: &[u8; 16],
    ) -> Result<Zeroizing<Vec<u8>>, AeadError> {
        self.check(aad, ciphertext.len())?;
        self.decrypt(nonce, &aad.0.encode(), ciphertext, tag)
    }
    fn decrypt(
        &self,
        nonce: &[u8; 24],
        aad: &[u8],
        ciphertext: &[u8],
        tag: &[u8; 16],
    ) -> Result<Zeroizing<Vec<u8>>, AeadError> {
        let mut buffer = Zeroizing::new(ciphertext.to_vec());
        XChaCha20Poly1305::new((&*self.key).into())
            .decrypt_in_place_detached(nonce.into(), aad, &mut buffer, tag.into())
            .map_err(|_| AeadError::AuthenticationFailed)?;
        Ok(buffer)
    }
}
#[cfg(test)]
mod tests;
