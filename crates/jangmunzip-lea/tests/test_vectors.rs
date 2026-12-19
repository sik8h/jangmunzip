//! Official LEA test vectors from KS X 3246 (same vectors as
//! ISO/IEC 29192-2 and the LEA specification document).

use jangmunzip_lea::Lea;

fn hex<const N: usize>(s: &str) -> [u8; N] {
    let bytes = s.as_bytes();
    assert_eq!(bytes.len(), N * 2);
    let mut out = [0u8; N];
    for i in 0..N {
        let hi = (bytes[2 * i] as char).to_digit(16).unwrap() as u8;
        let lo = (bytes[2 * i + 1] as char).to_digit(16).unwrap() as u8;
        out[i] = (hi << 4) | lo;
    }
    out
}

#[test]
fn lea128_official_vector() {
    let cipher = Lea::new_128(&hex("0f1e2d3c4b5a69788796a5b4c3d2e1f0"));
    let plaintext = hex::<16>("101112131415161718191a1b1c1d1e1f");
    let ciphertext = hex::<16>("9fc84e3528c6c6185532c7a704648bfd");
    assert_eq!(cipher.rounds(), 24);
    assert_eq!(cipher.encrypt_block(&plaintext), ciphertext);
    assert_eq!(cipher.decrypt_block(&ciphertext), plaintext);
}

#[test]
fn lea192_official_vector() {
    let cipher = Lea::new_192(&hex("0f1e2d3c4b5a69788796a5b4c3d2e1f0f0e1d2c3b4a59687"));
    let plaintext = hex::<16>("202122232425262728292a2b2c2d2e2f");
    let ciphertext = hex::<16>("6fb95e325aad1b878cdcf5357674c6f2");
    assert_eq!(cipher.rounds(), 28);
    assert_eq!(cipher.encrypt_block(&plaintext), ciphertext);
    assert_eq!(cipher.decrypt_block(&ciphertext), plaintext);
}

#[test]
fn lea256_official_vector() {
    let cipher = Lea::new_256(&hex(
        "0f1e2d3c4b5a69788796a5b4c3d2e1f0f0e1d2c3b4a5968778695a4b3c2d1e0f",
    ));
    let plaintext = hex::<16>("303132333435363738393a3b3c3d3e3f");
    let ciphertext = hex::<16>("d651aff647b189c13a8900ca27f9e197");
    assert_eq!(cipher.rounds(), 32);
    assert_eq!(cipher.encrypt_block(&plaintext), ciphertext);
    assert_eq!(cipher.decrypt_block(&ciphertext), plaintext);
}

#[test]
fn roundtrip_all_key_sizes() {
    let block = hex::<16>("00112233445566778899aabbccddeeff");
    let ciphers = [
        Lea::new_128(&[0x42; 16]),
        Lea::new_192(&[0x42; 24]),
        Lea::new_256(&[0x42; 32]),
    ];
    for cipher in &ciphers {
        let encrypted = cipher.encrypt_block(&block);
        assert_ne!(encrypted, block);
        assert_eq!(cipher.decrypt_block(&encrypted), block);
    }
}

#[test]
fn ctr_roundtrip_partial_block() {
    let cipher = Lea::new_256(&[0x07; 32]);
    let original: Vec<u8> = (0u8..100).collect();
    let mut data = original.clone();
    cipher.apply_ctr_le(&[0u8; 16], &mut data);
    assert_ne!(data, original);
    cipher.apply_ctr_le(&[0u8; 16], &mut data);
    assert_eq!(data, original);
}
