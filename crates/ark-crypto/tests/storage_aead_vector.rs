#![doc = "Independent dependency-level conformance checks for ST-07."]
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, aead::AeadInPlace};
use zeroize::ZeroizeOnDrop;

// draft-irtf-cfrg-xchacha-03, Appendix A.3.1. All inputs are public.
const KEY: [u8; 32] = [
    128, 129, 130, 131, 132, 133, 134, 135, 136, 137, 138, 139, 140, 141, 142, 143, 144, 145, 146,
    147, 148, 149, 150, 151, 152, 153, 154, 155, 156, 157, 158, 159,
];
const NONCE: [u8; 24] = [
    64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87,
];
const AAD: [u8; 12] = [
    0x50, 0x51, 0x52, 0x53, 0xc0, 0xc1, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7,
];
const MESSAGE: &[u8] = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
const CIPHERTEXT: [u8; 114] = [
    0xbd, 0x6d, 0x17, 0x9d, 0x3e, 0x83, 0xd4, 0x3b, 0x95, 0x76, 0x57, 0x94, 0x93, 0xc0, 0xe9, 0x39,
    0x57, 0x2a, 0x17, 0x00, 0x25, 0x2b, 0xfa, 0xcc, 0xbe, 0xd2, 0x90, 0x2c, 0x21, 0x39, 0x6c, 0xbb,
    0x73, 0x1c, 0x7f, 0x1b, 0x0b, 0x4a, 0xa6, 0x44, 0x0b, 0xf3, 0xa8, 0x2f, 0x4e, 0xda, 0x7e, 0x39,
    0xae, 0x64, 0xc6, 0x70, 0x8c, 0x54, 0xc2, 0x16, 0xcb, 0x96, 0xb7, 0x2e, 0x12, 0x13, 0xb4, 0x52,
    0x2f, 0x8c, 0x9b, 0xa4, 0x0d, 0xb5, 0xd9, 0x45, 0xb1, 0x1b, 0x69, 0xb9, 0x82, 0xc1, 0xbb, 0x9e,
    0x3f, 0x3f, 0xac, 0x2b, 0xc3, 0x69, 0x48, 0x8f, 0x76, 0xb2, 0x38, 0x35, 0x65, 0xd3, 0xff, 0xf9,
    0x21, 0xf9, 0x66, 0x4c, 0x97, 0x63, 0x7d, 0xa9, 0x76, 0x88, 0x12, 0xf6, 0x15, 0xc6, 0x8b, 0x13,
    0xb5, 0x2e,
];
const TAG: [u8; 16] = [
    0xc0, 0x87, 0x59, 0x24, 0xc1, 0xc7, 0x98, 0x79, 0x47, 0xde, 0xaf, 0xd8, 0x78, 0x0a, 0xcf, 0x49,
];

#[test]
fn matches_published_ciphertext_and_detached_tag() -> Result<(), chacha20poly1305::Error> {
    let cipher = XChaCha20Poly1305::new((&KEY).into());
    let mut buffer = MESSAGE.to_vec();
    let tag = cipher.encrypt_in_place_detached((&NONCE).into(), &AAD, &mut buffer)?;
    assert_eq!(buffer, CIPHERTEXT);
    assert_eq!(tag.as_slice(), TAG);
    let mut received = CIPHERTEXT;
    cipher.decrypt_in_place_detached((&NONCE).into(), &AAD, &mut received, (&TAG).into())?;
    assert_eq!(received.as_slice(), MESSAGE);
    Ok(())
}

#[test]
fn rejects_single_bit_changes_to_each_input() {
    let cipher = XChaCha20Poly1305::new((&KEY).into());
    for input in 0..4 {
        let (mut ciphertext, mut nonce, mut aad, mut tag) = (CIPHERTEXT, NONCE, AAD, TAG);
        match input {
            0 => ciphertext[0] ^= 1,
            1 => nonce[0] ^= 1,
            2 => aad[0] ^= 1,
            _ => tag[0] ^= 1,
        }
        let before = ciphertext;
        assert!(
            cipher
                .decrypt_in_place_detached((&nonce).into(), &aad, &mut ciphertext, (&tag).into())
                .is_err()
        );
        assert_eq!(ciphertext, before);
    }
}

#[test]
fn pinned_cipher_implements_zeroize_on_drop() {
    fn check<T: ZeroizeOnDrop>() {}
    check::<XChaCha20Poly1305>();
}

#[test]
fn file_key_matches_independent_rfc5869_derivation() -> Result<(), ark_crypto::kdf::HkdfError> {
    use ark_crypto::kdf::{HkdfIkm, HkdfKeyPurpose, derive_purpose_subkey};
    // Independent .NET HMACSHA256: PRK = HMAC(32 zeros, 32 * 0x42);
    // T1 = HMAC(PRK, ASCII("ARK/v1/file-key") || 0x01).
    let root = [0x42; 32];
    let actual = derive_purpose_subkey(
        HkdfIkm::from_key_array(&root),
        None,
        HkdfKeyPurpose::FileKey,
    )?;
    assert_eq!(
        &*actual,
        &[
            0xC6, 0xA4, 0xE1, 0x00, 0x04, 0xC4, 0xC7, 0x17, 0xF3, 0xE3, 0x57, 0x85, 0x6B, 0xC8,
            0x55, 0xD8, 0xAD, 0x24, 0x66, 0xA9, 0x0E, 0xC2, 0x0A, 0xB8, 0x29, 0x2B, 0xDF, 0x1E,
            0x94, 0x17, 0x6E, 0x52
        ]
    );
    assert!(HkdfIkm::from_slice(&[0; 15]).is_err());
    assert!(
        derive_purpose_subkey(
            HkdfIkm::from_key_array(&root),
            Some(&[0; 65]),
            HkdfKeyPurpose::FileKey
        )
        .is_err()
    );
    Ok(())
}

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
#[test]
fn native_batch_salt_provider_accepts_eight_byte_request() {
    let mut salt = [0u8; 8];
    assert!(getrandom::fill(&mut salt).is_ok());
}
