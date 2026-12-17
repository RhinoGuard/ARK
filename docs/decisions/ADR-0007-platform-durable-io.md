# ADR-0007: Platform Durable I/O Contract

- **Status:** Proposed — reviewable contract; not accepted or implemented.
- **Date:** 2026-12-15
- **Scope:** ST-23 / Issue #93; durable file I/O, namespace publication, locking, error semantics, and platform capability reporting.
- **Accountable owner:** ElmanCod110 — Storage architecture and platform I/O contract.
- **Required reviewers:** alieliteworks-debug — crash/recovery and fault-injection; ZeroTrace79 — ordering implications for nonce reservation and authenticated journal persistence.
- **Related work:** ST-02 / #72, ST-06 / #76, ST-13 / #83, #100, #101, and #102.

> This is a proposal. It records documented OS primitives and the contract ARK should require, but does not claim that any platform/filesystem combination has been tested by ARK. No durable-commit claim may be enabled until the relevant capability has implementation and test evidence.

## 1. Problem and boundary

ARK must distinguish ordinary write completion from data synchronization, metadata synchronization, namespace publication, and durable acknowledgement. A successful write or close is not a durable commit.

Windows, Linux, and macOS expose different primitives and documented guarantees. Filesystem, mount options, network layers, storage controllers, virtualized devices, and hardware caches can further change effective behavior.

This ADR owns the platform I/O contract and capability reporting. It does not own the WAL record format, transaction state machine, cryptographic nonce allocator, or final transaction ordering. Those must be reconciled with #76, #83, #100, #101, and #102.

## 2. Required semantic operations

The internal adapter must expose separate operations with explicit failure results:

1. **write_all_at / append_all:** complete the requested byte transfer or return an error. Handle short writes and interruption; never treat a partial transfer as success.
2. **sync_data:** request synchronization of file contents and metadata required to retrieve those contents and their final length.
3. **sync_all:** request synchronization of file contents and file metadata.
4. **sync_namespace(parent):** request synchronization of the directory/namespace entry affected by create, rename, replace, or delete.
5. **replace_same_volume(source, destination):** publish a prepared file without silently degrading to cross-volume copy-and-delete.
6. **lock_workspace(mode):** acquire the agreed cooperative writer/recovery lock and retain its lifetime.
7. **capabilities(filesystem):** report which durability and publication semantics are supported and evidenced for the active backend.

The API is internal to ark-storage. It must not expose raw OS handles, platform SDK types, or OS-specific flags through the public Storage API. The interface must distinguish Unsupported from IoError; unsupported durability must never be reported as success.

### 2.1 Durable acknowledgement invariant

ARK may return DurableCommit only when all required data and metadata writes, the transaction's authenticated commit decision, and the namespace publication steps required by the accepted transaction protocol have completed successfully under a tested capability profile.

If a required synchronization or publication primitive is unavailable, returns an error, or has not been validated for the active filesystem profile, the operation must not return DurableCommit. A weaker result may exist only if a higher-level API deliberately supports it and names it distinctly.

A successful synchronization call means the OS/filesystem/device stack reported completion according to that primitive's contract. It is not proof against faulty firmware, dishonest device caches, physical destruction, or every power-loss scenario.

## 3. Platform capability matrix — documented baseline, not test evidence

| Capability | Windows | Linux | macOS |
|---|---|---|---|
| Complete writes | WriteFile loop; check transferred byte count and errors | write/pwrite loop; handle short writes and EINTR | write/pwrite loop; handle short writes and EINTR |
| File data/metadata flush | FlushFileBuffers on a writable file handle | fdatasync for data plus retrieval-critical metadata; fsync for file data and metadata | fsync for host-to-drive synchronization; F_FULLFSYNC for a stronger drive-cache flush request |
| Atomic same-volume name replacement | ReplaceFileW for replacing an existing file; MoveFileExW flags require careful selection | rename/renameat on the same filesystem provides atomic namespace replacement semantics | rename/renameat on the same filesystem provides atomic namespace replacement semantics |
| Durable replacement / write-through | MoveFileExW with MOVEFILE_WRITE_THROUGH documents waiting for the move to be flushed when performed as copy/delete; it does not establish every required directory-entry crash guarantee | fsync the affected parent directory after rename/create/unlink | Directory-entry durability must be separately validated for supported APFS configurations |
| Parent-directory flush | No generally documented, supported user-mode directory-flush contract is adopted here; unresolved capability | Open parent directory and fsync its descriptor after namespace changes | Directory fsync behavior and filesystem-specific guarantees require validation; do not infer them from file fsync |
| Cooperative locking | LockFileEx byte-range locks; define exact lock range and handle lifetime | flock or fcntl locks; advisory and require all ARK writers to cooperate | flock or fcntl locks; advisory and require all ARK writers to cooperate |

### 3.1 Windows

- Use WriteFile in a loop until all bytes are transferred; a successful call may transfer fewer bytes than requested.
- FlushFileBuffers requires a handle opened with GENERIC_WRITE and requests buffered file data to be written to the file/device.
- ReplaceFileW is the candidate operation for replacing an existing root file while preserving relevant destination attributes. Test it for supported filesystems and sharing modes.
- MoveFileExW with MOVEFILE_WRITE_THROUGH documents waiting until the move is flushed when the operation is performed as copy-and-delete. Do not treat this flag as a universal substitute for atomic replacement plus durable namespace update.
- The documented ReplaceFileW write-through flag is not supported. Do not invent a flag or assume successful replacement implies a separately documented parent-directory flush.
- Directory-entry durability is OPEN. Until a supported user-mode operation and crash evidence establish it for a filesystem profile, that profile cannot advertise the strongest durable namespace-publication capability.

### 3.2 Linux

- Use write/pwrite loops and handle short writes, EINTR, ENOSPC, EDQUOT, and EIO.
- fdatasync may be used when only data and metadata required for subsequent retrieval must be synchronized; fsync is required when file metadata itself is part of the commit dependency.
- After create, rename, replacement, or unlink, fsync the affected parent directory descriptor when namespace durability is required. File fsync alone does not necessarily persist the directory entry.
- Rename atomicity applies within one mounted filesystem; cross-filesystem moves are not accepted as atomic replacement and must fail rather than silently copy/delete.
- Filesystem and mount behavior remain part of the capability profile. Network filesystems and unusual FUSE/overlay configurations are not assumed equivalent to local ext4/XFS.

### 3.3 macOS

- Use write/pwrite loops and handle short writes, EINTR, ENOSPC, and EIO.
- fsync synchronizes host-side file state but is not treated as equivalent to a drive-cache flush.
- F_FULLFSYNC is the stronger candidate for critical file barriers because it asks the drive to flush buffered data. Apple documents it as best effort; sudden power loss can still lose data.
- Use same-filesystem rename/replace only; cross-volume copy/delete is not an atomic publication operation.
- Parent-directory synchronization and exact APFS behavior must be validated on supported macOS versions and hardware. Do not infer namespace durability from F_FULLFSYNC on a regular file.

## 4. Transaction-level ordering hooks

The adapter provides primitives; #83/#101 must decide the final transaction order. This is the minimum ordering to evaluate, not a frozen WAL protocol:

1. Create new data, metadata, and journal objects in the staging namespace.
2. Write each object completely; reject short or failed writes.
3. Synchronize every data object whose contents are prerequisites for the commit decision.
4. Synchronize directory entries for newly created objects when the selected layout and platform contract require it.
5. Append the authenticated transaction commit decision only after prerequisite objects have crossed their required barriers.
6. Synchronize the commit-decision object.
7. Publish the new root/checkpoint using the accepted same-volume replacement operation.
8. Synchronize the affected parent namespace where supported and required.
9. Only then acknowledge durable commit.
10. Retain the previous recoverable generation until the new generation and commit decision pass recovery validation.

The sequence may differ if the accepted journal stores sufficient authenticated redo data to reconstruct prerequisites. Any alternative must be explicit in #83/#101 and reviewed by Ali and Saleh.

## 5. Locking and concurrency

- v1 supports one active writer/recovery owner per workspace.
- Locks are cooperative/advisory unless the platform primitive explicitly provides stronger enforcement. Every ARK writer must acquire the same lock protocol.
- A lock is held through recovery, transaction commit, and root publication.
- Lock ownership is tied to a live OS handle so process termination releases the lock where the primitive guarantees that behavior.
- Lock acquisition is bounded and returns a typed busy/timeout result.
- Readers use immutable/pinned generations; the lock design must not permit mixed-generation reads.
- Network filesystems, sync folders, and cross-process environments outside the tested matrix are unsupported unless separately validated.

The exact lock primitive and byte-range convention must be fixed before concurrent writer support is enabled.

## 6. Error and capability model

Required internal error categories:

- ShortWrite / WriteZero
- Interrupted
- NoSpace / QuotaExceeded
- PermissionDenied
- Busy / LockTimeout
- Unsupported
- CrossDevice
- SyncFailed
- ReplaceFailed
- NamespaceSyncFailed
- DeviceOrFilesystemIo
- UnknownIo

A failed sync is never converted into success because a later close succeeds. If a commit decision may have reached storage but its sync reports failure, the outcome is **indeterminate** until recovery inspects authenticated state. The caller must not blindly retry encryption or reuse a nonce; #76 owns nonce allocation and #83/#101 own recovery reconciliation.

Capability reporting must be explicit and conservative. Suggested dimensions:

- file data synchronization;
- file metadata synchronization;
- same-volume atomic replacement;
- durable namespace synchronization;
- cooperative lock support;
- tested filesystem/version profile;
- evidence status: documented, implemented, fault-tested, or unsupported.

A capability may be advertised as available only when all required evidence exists. Documentation alone is not test evidence.

## 7. Filesystem support policy

Initial validation targets:

- Windows: NTFS; ReFS only if available in CI/test infrastructure and separately exercised.
- Linux: ext4 and XFS; other local filesystems require explicit validation.
- macOS: APFS.

Initial exclusions unless separately tested:

- SMB/NFS and other network filesystems;
- cloud-synchronized folders and virtual filesystems;
- FUSE, overlay, container bind mounts, and user-space filesystems;
- removable media and filesystems with unknown write-cache behavior;
- cross-volume moves and copy/delete replacement;
- storage devices/controllers that do not honor flush requests.

The application must not silently upgrade an excluded or unknown profile to a durable capability. It may refuse writable Storage mode or expose only a clearly weaker mode if product policy explicitly permits it.

## 8. Required crash and fault-injection matrix

For each supported OS/filesystem profile, exercise at least:

- short write and interrupted write;
- ENOSPC/quota exhaustion during data, journal, and root writes;
- failure of data sync, metadata sync, and namespace sync independently;
- process termination before and after each synchronization barrier;
- forced VM reset or equivalent crash at each publication step;
- rename/replace failure, destination exists, sharing violation, and cross-volume path;
- stale temporary files and orphaned immutable segments;
- lock contention, writer termination while holding a lock, and recovery lock acquisition;
- repeated recovery after every injected failure;
- storage device/filesystem I/O error surfaced during flush;
- power-loss testing where lab equipment and repeatability permit.

For each injected point, record the expected state: old generation authoritative, new generation committed, or indeterminate and requiring recovery. No test may accept a mixed generation or report durable success when a required barrier failed.

Process-kill tests are not substitutes for power-loss tests. CI success is not hardware durability evidence.

## 9. Acceptance criteria and evidence ledger

The issue may be closed only when:

- [ ] The internal interface and typed error/capability model are reviewed.
- [ ] Windows, Linux, and macOS primitive mappings are documented with source references and caveats.
- [ ] Same-volume replacement and cross-volume rejection behavior are specified.
- [ ] Parent-directory / namespace durability behavior is explicitly resolved per supported profile.
- [ ] Lock semantics and v1 concurrency scope are specified.
- [ ] A capability matrix lists tested OS versions, filesystem types, test hardware/VM profile, and results.
- [ ] Crash/fault-injection evidence covers every required barrier and publication transition.
- [ ] Ali approves the crash/recovery matrix and failure behavior.
- [ ] Saleh approves ordering implications for nonce reservation and authenticated journal persistence.
- [ ] The contract is reconciled with #76, #83, #100, #101, and #102.

Current evidence status at proposal time:

| Platform | Documented primitive mapping | ARK implementation evidence | ARK crash/fault evidence | Namespace durability accepted |
|---|---|---|---|---|
| Windows / NTFS | Partial; see references | None | None | OPEN |
| Linux / ext4, XFS | Partial; see references | None | None | OPEN |
| macOS / APFS | Partial; see references | None | None | OPEN |

No row is marked tested or accepted by this document.

## 10. Open decisions

1. Whether v1 refuses durable mode on Windows until namespace durability is demonstrated, or adopts a narrower transaction layout that does not require an unproven directory flush.
2. Whether the selected physical layout can avoid root-directory replacement on platforms with weaker namespace durability evidence.
3. Exact Win32 replacement/locking calls and supported sharing modes.
4. Exact macOS APFS directory synchronization behavior and whether F_FULLFSYNC is required for every critical file barrier.
5. Exact Linux filesystem/mount support list and behavior on errors reported asynchronously.
6. Whether a platform may expose a weaker non-durable write mode; product semantics must name it distinctly.
7. How the durable-I/O barrier sequence maps to nonce reservation persistence in #76 and journal commit/replay in #83/#101.

No open item may be silently decided in implementation.

## 11. Implementation gate

This ADR authorizes design review and evidence gathering only. It does not authorize claiming durable commits in production or implementing a persistent-format transaction protocol.

Before enabling a durable-commit claim:
- this ADR must be accepted by Storage, Crypto, and Security owners;
- the internal adapter must implement the accepted primitives;
- each supported OS/filesystem profile must pass the required failure matrix;
- #76 nonce reservation, #83 journal, #100 schema, #101 transaction transitions, and #102 cross-owner review must agree on barrier ordering and indeterminate outcomes.

## 12. References

- [Microsoft: FlushFileBuffers](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-flushfilebuffers)
- [Microsoft: MoveFileEx](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexa)
- [Microsoft: ReplaceFile](https://learn.microsoft.com/en-us/windows/desktop/api/winbase/nf-winbase-replacefilea)
- [Linux man-pages: fsync(2), fdatasync(2)](https://man7.org/linux/man-pages/man2/fsync.2.html)
- [Apple: fsync(2)](https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man2/fsync.2.html)
- [Apple: fcntl(2), F_FULLFSYNC](https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man2/fcntl.2.html)
- [Apple: Reducing Disk Writes](https://developer.apple.com/documentation/xcode/reducing-disk-writes)
- [ADR-0006: Versioned Storage Envelope and Physical Layout](ADR-0006-versioned-storage-envelope.md)
- [ST-23 / #93](https://github.com/RhinoGuard/ARK/issues/93)
- [ST-06 / #76](https://github.com/RhinoGuard/ARK/issues/76), [ST-13 / #83](https://github.com/RhinoGuard/ARK/issues/83), [#100](https://github.com/RhinoGuard/ARK/issues/100), [#101](https://github.com/RhinoGuard/ARK/issues/101), and [#102](https://github.com/RhinoGuard/ARK/issues/102).
