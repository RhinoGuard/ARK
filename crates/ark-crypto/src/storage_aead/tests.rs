use super::*;

fn context() -> Result<StorageAeadContext, AeadError> {
    StorageAeadContext::derive(
        HkdfIkm::from_key_array(&[42; 32]),
        [1; 16],
        7,
        Purpose::DataChunk,
    )
}
fn fields() -> RecordAadFields {
    RecordAadFields {
        format: 1,
        schema: 1,
        suite: 1,
        workspace: [1; 16],
        record: [2; 16],
        generation: 3,
        key_epoch: 7,
        flags: 0,
        binding: RecordBinding::DataChunk {
            file: [4; 16],
            index: 0,
        },
    }
}
#[test]
fn published_aead_vector() -> Result<(), AeadError> {
    // https://www.ietf.org/archive/id/draft-irtf-cfrg-xchacha-03.txt Appendix A.3.1.
    let mut ctx = context()?;
    ctx.key = Zeroizing::new(std::array::from_fn(|i| 0x80 + i as u8));
    let nonce = std::array::from_fn(|i| 0x40 + i as u8);
    let aad = [
        0x50, 0x51, 0x52, 0x53, 0xc0, 0xc1, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7,
    ];
    let message=b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
    let result = ctx.encrypt(nonce, &aad, message)?;
    let expected = [
        0xbd, 0x6d, 0x17, 0x9d, 0x3e, 0x83, 0xd4, 0x3b, 0x95, 0x76, 0x57, 0x94, 0x93, 0xc0, 0xe9,
        0x39, 0x57, 0x2a, 0x17, 0x00, 0x25, 0x2b, 0xfa, 0xcc, 0xbe, 0xd2, 0x90, 0x2c, 0x21, 0x39,
        0x6c, 0xbb, 0x73, 0x1c, 0x7f, 0x1b, 0x0b, 0x4a, 0xa6, 0x44, 0x0b, 0xf3, 0xa8, 0x2f, 0x4e,
        0xda, 0x7e, 0x39, 0xae, 0x64, 0xc6, 0x70, 0x8c, 0x54, 0xc2, 0x16, 0xcb, 0x96, 0xb7, 0x2e,
        0x12, 0x13, 0xb4, 0x52, 0x2f, 0x8c, 0x9b, 0xa4, 0x0d, 0xb5, 0xd9, 0x45, 0xb1, 0x1b, 0x69,
        0xb9, 0x82, 0xc1, 0xbb, 0x9e, 0x3f, 0x3f, 0xac, 0x2b, 0xc3, 0x69, 0x48, 0x8f, 0x76, 0xb2,
        0x38, 0x35, 0x65, 0xd3, 0xff, 0xf9, 0x21, 0xf9, 0x66, 0x4c, 0x97, 0x63, 0x7d, 0xa9, 0x76,
        0x88, 0x12, 0xf6, 0x15, 0xc6, 0x8b, 0x13, 0xb5, 0x2e,
    ];
    let tag = [
        0xc0, 0x87, 0x59, 0x24, 0xc1, 0xc7, 0x98, 0x79, 0x47, 0xde, 0xaf, 0xd8, 0x78, 0x0a, 0xcf,
        0x49,
    ];
    assert_eq!(result.ciphertext, expected);
    assert_eq!(result.tag, tag);
    assert_eq!(
        ctx.decrypt(&nonce, &aad, &expected, &tag)?.as_slice(),
        message
    );
    Ok(())
}
#[test]
fn record_boundaries_and_tampering() -> Result<(), AeadError> {
    let ctx = context()?;
    let fence = std::sync::RwLock::new(());
    let token = |byte| -> Result<ReservedNonce<'_>, AeadError> {
        Ok(ReservedNonce {
            context: &ctx,
            nonce: [byte; 24],
            _fence: fence.read().map_err(|_| AeadError::EncryptionFailed)?,
        })
    };
    let mut raw = fields();
    let mut aad = reference(raw).bind(&raw)?;
    for (number, len) in [0, 1, MAX_RECORD_BYTES].into_iter().enumerate() {
        let plain = vec![42; len];
        let r = ctx.seal(token(number as u8)?, &aad, &plain)?;
        assert_eq!(*ctx.open(&r.nonce, &aad, &r.ciphertext, &r.tag)?, plain);
    }
    let too_large = vec![0; MAX_RECORD_BYTES + 1];
    assert!(matches!(
        ctx.seal(token(3)?, &aad, &too_large),
        Err(AeadError::PayloadTooLarge)
    ));
    assert_eq!(
        ctx.open(&[0; 24], &aad, &too_large, &[0; 16]),
        Err(AeadError::PayloadTooLarge)
    );
    let mut r = ctx.seal(token(4)?, &aad, b"private")?;
    let other = context()?;
    assert!(matches!(
        other.seal(token(5)?, &aad, b""),
        Err(AeadError::AuthenticationFailed)
    ));
    for field in 0..4 {
        match field {
            0 => r.nonce[0] ^= 1,
            1 => r.tag[0] ^= 1,
            2 => r.ciphertext[0] ^= 1,
            _ => {
                raw.record[0] ^= 1;
                aad = reference(raw).bind(&raw)?;
            }
        };
        assert_eq!(
            ctx.open(&r.nonce, &aad, &r.ciphertext, &r.tag),
            Err(AeadError::AuthenticationFailed)
        );
        match field {
            0 => r.nonce[0] ^= 1,
            1 => r.tag[0] ^= 1,
            2 => r.ciphertext[0] ^= 1,
            _ => {
                raw.record[0] ^= 1;
                aad = reference(raw).bind(&raw)?;
            }
        };
    }
    raw.key_epoch += 1;
    aad = reference(raw).bind(&raw)?;
    assert_eq!(
        ctx.open(&r.nonce, &aad, &r.ciphertext, &r.tag),
        Err(AeadError::AuthenticationFailed)
    );
    assert_eq!(format!("{ctx:?}"), "StorageAeadContext([REDACTED])");
    Ok(())
}
#[test]
fn journal_key_matches_independent_extract_expand() -> Result<(), crate::kdf::HkdfError> {
    // Independent .NET HMACSHA256 fixture: extract with a 32-byte zero salt,
    // then expand using ASCII("ARK/v1/journal-key") followed by one byte 0x01.
    let actual = derive_purpose_subkey(
        HkdfIkm::from_key_array(&[0x42; 32]),
        None,
        HkdfKeyPurpose::JournalKey,
    )?;
    assert_eq!(
        &*actual,
        &[
            0x18, 0x98, 0xA2, 0xAD, 0xE9, 0x7E, 0xC2, 0x2C, 0xB2, 0xCA, 0x6E, 0xBE, 0xB9, 0x21,
            0x5B, 0x2C, 0x6B, 0x92, 0x35, 0x8E, 0xAE, 0xCC, 0x38, 0x6B, 0xBA, 0x55, 0xA7, 0xF8,
            0xFF, 0x8E, 0x9F, 0x29
        ]
    );
    Ok(())
}

// Fixture registry values only. The production resolver has no public issuer.
fn reference(expected: RecordAadFields) -> StorageAadReference {
    StorageAadReference {
        expected,
        profile: AadProfile {
            format: 1,
            schema: 1,
            suite: 1,
            known_critical_flags: 0,
        },
    }
}

#[test]
fn rejects_unsupported_registry_values_even_if_the_descriptor_matches() {
    let base = fields();
    for invalid in [
        RecordAadFields { format: 2, ..base },
        RecordAadFields { schema: 2, ..base },
        RecordAadFields { suite: 2, ..base },
        RecordAadFields {
            flags: 1 << 31,
            ..base
        },
    ] {
        assert!(matches!(
            reference(invalid).bind(&invalid),
            Err(AeadError::AuthenticationFailed)
        ));
    }
}

#[test]
fn rejects_stale_generations_before_seal_or_open() -> Result<(), AeadError> {
    let ctx = context()?;
    let base = fields();
    let pinned = reference(base);
    let valid = pinned.bind(&base)?;
    let fence = std::sync::RwLock::new(());
    let token = |n| -> Result<ReservedNonce<'_>, AeadError> {
        Ok(ReservedNonce {
            context: &ctx,
            nonce: [n; 24],
            _fence: fence.read().map_err(|_| AeadError::EncryptionFailed)?,
        })
    };
    let sealed = ctx.seal(token(0)?, &valid, b"record")?;
    assert_eq!(
        ctx.open(&sealed.nonce, &valid, &sealed.ciphertext, &sealed.tag)?
            .as_slice(),
        b"record"
    );
    for invalid in [
        RecordAadFields { format: 0, ..base },
        RecordAadFields { schema: 2, ..base },
        RecordAadFields { suite: 2, ..base },
        RecordAadFields { flags: 1, ..base },
        RecordAadFields {
            generation: base.generation + 1,
            ..base
        },
        RecordAadFields {
            key_epoch: base.key_epoch + 1,
            ..base
        },
    ] {
        let mut reached_cipher_api = false;
        let seal = pinned.bind(&invalid).and_then(|aad| {
            reached_cipher_api = true;
            ctx.seal(token(1)?, &aad, b"record")
        });
        let open = pinned.bind(&invalid).and_then(|aad| {
            reached_cipher_api = true;
            ctx.open(&sealed.nonce, &aad, &sealed.ciphertext, &sealed.tag)
        });
        assert!(!reached_cipher_api);
        assert!(matches!(seal, Err(AeadError::AuthenticationFailed)));
        assert!(matches!(open, Err(AeadError::AuthenticationFailed)));
    }
    Ok(())
}

#[test]
fn purpose_specific_generations_follow_the_pinned_reference() {
    let manifest = |generation| RecordBinding::ManifestMetadata { generation };
    let journal = |workspace_generation, manifest_generation| RecordBinding::JournalRecord {
        transaction: [9; 16],
        sequence: 4,
        workspace_generation,
        manifest_generation,
    };
    for (expected, stale) in [
        (manifest(5), manifest(6)),
        (journal(4, 8), journal(5, 8)),
        (journal(4, 8), journal(4, 7)),
    ] {
        let pinned = RecordAadFields {
            binding: expected,
            ..fields()
        };
        let resolver = reference(pinned);
        assert!(resolver.bind(&pinned).is_ok());
        assert!(matches!(
            resolver.bind(&RecordAadFields {
                binding: stale,
                ..pinned
            }),
            Err(AeadError::AuthenticationFailed)
        ));
    }
}
