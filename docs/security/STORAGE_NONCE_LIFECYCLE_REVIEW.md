# ST-08 nonce and key-epoch review

Review scope: failure oracles for #78, following the merged ST-06 contract (#124), the manifest contract (#127), and the platform durability proposal (#125). #78 depends on #77. Elman owns Storage integration and Ali independently challenges the lifecycle before implementation.

## Observable invariant

Track every emitted (effective key, nonce) pair, including seals whose record did not reach disk. Across all supported histories this set has no duplicates. Compare keys by actual test fixture material: changing an epoch identifier alone must never satisfy the rotation test. Counters may be lost. They must never be reissued under the same key.

## Fault-injection cases for the production allocator

| Interrupt or interleave | Required observation |
|---|---|
| OS entropy acquisition fails or H+B overflows | No usable reservation, ciphertext or wrapped counter. |
| Crash before committing the new exclusive ceiling H+B | No token for the proposed batch could have escaped. |
| Crash after durable commit, before first seal | Recovery abandons the entire reserved interval and starts at or above H+B. |
| Flush returns an uncertain result | All outstanding writes fenced. Recover the authenticated durable ceiling or stay read-only. |
| Crash after seal, before journal append/ack | The nonce remains spent. A retry seals with a newly reserved nonce. Replay of a valid stored record uses open only. |
| Two writers race, including a stale writer retaining a token | A single exclusive writer can reserve; revocation and sealing are serialized across processes. Check both orders around lease loss. |
| Restore the same snapshot twice; interrupt rotation before and after each persistence barrier | Each restored branch stays read-only until independent fresh write keys and allocator state are durably published together. |
| Hold a snapshot while rotating the active key | Read unchanged chunks with the epoch from the pinned manifest. Missing historical key or substituted epoch fails closed. |
| Supported clone or fork | Fresh workspace ID and independent master key before new writes. Raw external snapshot forks remain outside the supported guarantee. |

## Decisions needed before a production issuer

- Storage and Crypto must identify the authenticated reservation metadata, its bootstrap key and the durability boundary that commits a ceiling without sealing a record from that same batch.
- Storage must specify writer fencing across processes and the recovery decision for torn or ambiguous epoch/ceiling publication on each supported platform.
- Crypto and Reliability must validate the exact getrandom dependency and supported OS entropy path, then run these fault points against the real persistence backend.
- Journal owners must resolve the meaning of the generation fields for each record kind before canonical persisted encoding. ADR-0006 leaves physical layout and wire bounds open.

ST-07 dependency evidence uses the public XChaCha20-Poly1305 A.3.1 vector from [draft-irtf-cfrg-xchacha-03](https://www.ietf.org/archive/id/draft-irtf-cfrg-xchacha-03.txt). In chacha20poly1305 0.10.1 the cipher's Drop implementation wipes its stored key. The trait check covers that type; registers, other temporary copies, swap and caller buffers are outside this evidence.
