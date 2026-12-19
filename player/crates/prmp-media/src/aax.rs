//! Audible AAX decryption.
//!
//! An AAX file is an MP4 file whose AAC samples are encrypted with
//! AES-128-CBC. The per-file key is stored in the `adrm` box, itself
//! encrypted with a key derived from the account's 4 *activation bytes*;
//! this is the scheme FFmpeg implements (`-activation_bytes`). Only the
//! listener's own activation bytes are used; nothing here obtains them.

use crate::{Error, Result};
use aes::Aes128;
use cbc::cipher::{BlockDecryptMut, KeyIvInit, generic_array::GenericArray};
use sha1::{Digest, Sha1};

/// The fixed key of the scheme (as in FFmpeg's `audible_fixed_key`).
const FIXED_KEY: [u8; 16] =
    [0x77, 0x21, 0x4d, 0x4b, 0x19, 0x6a, 0x87, 0xcd, 0x52, 0x00, 0x45, 0xfd, 0x20, 0xa5, 0x1d, 0x67];
/// Encrypted part of the `adrm` payload: bytes 8..64.
const BLOB: std::ops::Range<usize> = 8..64;
/// SHA-1 checksum of the derived key: bytes 68..88.
const CHECKSUM: std::ops::Range<usize> = 68..88;

type Dec = cbc::Decryptor<Aes128>;

/// The key and IV for a file's samples.
#[derive(Clone)]
pub(crate) struct FileKey {
    key: [u8; 16],
    iv: [u8; 16],
}

fn sha1(parts: &[&[u8]]) -> [u8; 20] {
    let mut h = Sha1::new();
    for p in parts {
        h.update(p);
    }
    h.finalize().into()
}

/// Key and IV that encrypt the `adrm` blob, and the checksum that
/// identifies them.
fn intermediate(activation: [u8; 4]) -> ([u8; 16], [u8; 16], [u8; 20]) {
    let ik = sha1(&[&FIXED_KEY, &activation]);
    let iiv = sha1(&[&FIXED_KEY, &ik, &activation]);
    let key: [u8; 16] = ik[..16].try_into().unwrap();
    let iv: [u8; 16] = iiv[..16].try_into().unwrap();
    (key, iv, sha1(&[&key, &iv]))
}

fn cbc_decrypt(key: &[u8; 16], iv: &[u8; 16], data: &mut [u8]) {
    let mut d = Dec::new(key.into(), iv.into());
    for block in data.as_chunks_mut::<16>().0 {
        d.decrypt_block_mut(GenericArray::from_mut_slice(block));
    }
}

/// Derive the sample key from the `adrm` payload and the activation bytes.
pub(crate) fn file_key(adrm: &[u8], activation: [u8; 4]) -> Result<FileKey> {
    let (Some(blob), Some(sum)) = (adrm.get(BLOB), adrm.get(CHECKSUM)) else {
        return Err(Error::Format("truncated adrm box".into()));
    };
    let (key, iv, expected) = intermediate(activation);
    if sum != expected {
        return Err(Error::Key("the Audible activation bytes do not belong to this file".into()));
    }
    let mut out = [0u8; 48];
    out.copy_from_slice(&blob[..48]);
    cbc_decrypt(&key, &iv, &mut out);
    // The blob starts with the activation bytes, little-endian.
    if (0..4).any(|i| out[3 - i] != activation[i]) {
        return Err(Error::Key("cannot decrypt the Audible key (corrupt file?)".into()));
    }
    let file_key: [u8; 16] = out[8..24].try_into().unwrap();
    let file_iv = sha1(&[&out[26..42], &file_key, &FIXED_KEY]);
    Ok(FileKey { key: file_key, iv: file_iv[..16].try_into().unwrap() })
}

/// Decrypt one sample in place: whole 16-byte blocks; a shorter tail is
/// stored in the clear.
pub(crate) fn decrypt(k: &FileKey, data: &mut [u8]) {
    let n = data.len() / 16 * 16;
    cbc_decrypt(&k.key, &k.iv, &mut data[..n]);
}

/// Test helpers: build `adrm` boxes and encrypt samples.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use cbc::cipher::BlockEncryptMut;

    fn cbc_encrypt(key: &[u8; 16], iv: &[u8; 16], data: &mut [u8]) {
        let mut e = cbc::Encryptor::<Aes128>::new(key.into(), iv.into());
        for block in data.as_chunks_mut::<16>().0 {
            e.encrypt_block_mut(GenericArray::from_mut_slice(block));
        }
    }

    /// An `adrm` payload for `activation`, holding `file_key` and `seed`
    /// (from which the sample IV is derived). Returns it with the key.
    pub(crate) fn adrm(activation: [u8; 4], file_key: [u8; 16], seed: [u8; 16]) -> (Vec<u8>, FileKey) {
        let (key, iv, sum) = intermediate(activation);
        let mut plain = [0u8; 48];
        for i in 0..4 {
            plain[3 - i] = activation[i];
        }
        plain[8..24].copy_from_slice(&file_key);
        plain[26..42].copy_from_slice(&seed);
        cbc_encrypt(&key, &iv, &mut plain);
        let mut payload = vec![0u8; 8];
        payload.extend_from_slice(&plain);
        payload.extend_from_slice(&[0u8; 8]);
        payload.extend_from_slice(&[0u8; 4]);
        payload.extend_from_slice(&sum);
        payload.extend_from_slice(&[0u8; 8]);
        let file_iv = sha1(&[&seed, &file_key, &FIXED_KEY]);
        (payload, FileKey { key: file_key, iv: file_iv[..16].try_into().unwrap() })
    }

    pub(crate) fn encrypt(k: &FileKey, data: &mut [u8]) {
        let n = data.len() / 16 * 16;
        cbc_encrypt(&k.key, &k.iv, &mut data[..n]);
    }

    #[test]
    fn round_trip_and_wrong_key() {
        let act = [0x1c, 0xeb, 0x00, 0xda];
        let (payload, k) = adrm(act, [7; 16], [9; 16]);
        let derived = file_key(&payload, act).unwrap();
        assert_eq!((derived.key, derived.iv), (k.key, k.iv));
        let mut sample: Vec<u8> = (0..37u8).collect();
        encrypt(&k, &mut sample);
        assert_ne!(&sample[..32], &(0..32u8).collect::<Vec<_>>()[..]);
        assert_eq!(&sample[32..], &[32, 33, 34, 35, 36], "the tail stays in the clear");
        decrypt(&derived, &mut sample);
        assert_eq!(sample, (0..37u8).collect::<Vec<_>>());
        assert!(matches!(file_key(&payload, [1, 2, 3, 4]), Err(Error::Key(_))));
    }
}
