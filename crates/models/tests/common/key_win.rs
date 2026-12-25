use sha2::{Digest, Sha256};
use windows::Win32::Security::Cryptography::*;

pub struct Key(BCRYPT_KEY_HANDLE);
unsafe impl Send for Key {}
unsafe impl Sync for Key {}
impl Key {
    pub fn new() -> Key {
        let mut k = BCRYPT_KEY_HANDLE::default();
        unsafe {
            BCryptGenerateKeyPair(BCRYPT_RSA_ALG_HANDLE, &mut k, 2048, 0).ok().unwrap();
            BCryptFinalizeKeyPair(k, 0).ok().unwrap();
        }
        Key(k)
    }
    /// (exponent, modulus)
    pub fn public(&self) -> (Vec<u8>, Vec<u8>) {
        let (mut blob, mut len) = (vec![0u8; 1024], 0);
        unsafe { BCryptExportKey(self.0, None, BCRYPT_RSAPUBLIC_BLOB, Some(&mut blob), &mut len, 0).ok().unwrap() };
        let at = |i: usize| u32::from_le_bytes(blob[i..i + 4].try_into().unwrap()) as usize;
        let (e, n) = (at(8), at(12));
        (blob[24..24 + e].to_vec(), blob[24 + e..24 + e + n].to_vec())
    }
    pub fn sign(&self, data: &[u8]) -> Vec<u8> {
        let hash = Sha256::digest(data);
        let padding = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM };
        let (mut out, mut len) = (vec![0u8; 512], 0);
        unsafe { BCryptSignHash(self.0, Some(&padding as *const _ as *const _), &hash, Some(&mut out), &mut len, BCRYPT_PAD_PKCS1).ok().unwrap() };
        out.truncate(len as usize);
        out
    }
}
