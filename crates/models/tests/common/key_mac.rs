use security_framework::key::{Algorithm, GenerateKeyOptions, KeyType, SecKey};

/// It lives in memory only: without a place to keep it, the Mac puts it in no Keychain.
pub struct Key(SecKey);
impl Key {
    pub fn new() -> Key { Key(SecKey::new(GenerateKeyOptions::default().set_key_type(KeyType::rsa()).set_size_in_bits(2048)).unwrap()) }
    /// (exponent, modulus)
    pub fn public(&self) -> (Vec<u8>, Vec<u8>) {
        let der = self.0.public_key().unwrap().external_representation().unwrap().to_vec();
        // SEQUENCE { INTEGER modulus, INTEGER exponent }
        fn part(d: &[u8]) -> (&[u8], &[u8]) {
            let (skip, long) = if d[1] < 128 { (2, d[1] as usize) } else { let k = (d[1] & 127) as usize; (2 + k, d[2..2 + k].iter().fold(0, |a, b| a * 256 + *b as usize)) };
            (&d[skip..skip + long], &d[skip + long..])
        }
        let (n, rest) = part(part(&der).0);
        (part(rest).0.to_vec(), n.to_vec())
    }
    pub fn sign(&self, data: &[u8]) -> Vec<u8> { self.0.create_signature(Algorithm::RSASignatureMessagePKCS1v15SHA256, data).unwrap() }
}
