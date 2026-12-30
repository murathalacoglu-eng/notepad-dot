//! Local .table codec. The portable, no-password mode deliberately stores its
//! key with the file. It prevents casual text viewing, not access by a reader.
use super::model::Result;
use chacha20poly1305::{
    KeyInit as _, XChaCha20Poly1305,
    aead::{Aead as _, OsRng, Payload, rand_core::RngCore as _},
};
use zeroize::Zeroizing;

pub(super) struct Key {
    pub header: Vec<u8>,
    secret: Zeroizing<[u8; 32]>,
}
const INVALID: &str = "Parola yanlış veya tablo hasarlı.";
impl Key {
    pub fn new(password: Option<&str>) -> Result<Self> {
        let mut header = vec![0; if password.is_some() { 17 } else { 33 }];
        header[0] = u8::from(password.is_some());
        OsRng
            .try_fill_bytes(&mut header[1..])
            .map_err(|_| "Anahtar oluşturulamadı.")?;
        Self::read(header, password)?.ok_or_else(|| INVALID.into())
    }
    pub fn read(header: Vec<u8>, password: Option<&str>) -> Result<Option<Self>> {
        let mut secret = Zeroizing::new([0; 32]);
        match header.as_slice() {
            [0, bytes @ ..] if bytes.len() == 32 => secret.copy_from_slice(bytes),
            [1, salt @ ..] if salt.len() == 16 => {
                let Some(pass) = password else {
                    return Ok(None);
                };
                argon2::Argon2::default()
                    .hash_password_into(pass.as_bytes(), salt, secret.as_mut())
                    .map_err(|_| INVALID)?;
            }
            _ => return Err(INVALID.into()),
        }
        Ok(Some(Self { header, secret }))
    }
    pub fn protected(&self) -> bool {
        self.header[0] == 1
    }
    pub fn encode(&self, id: i64, value: &impl serde::Serialize) -> Result<Vec<u8>> {
        let bytes = Zeroizing::new(serde_json::to_vec(value).map_err(super::err)?);
        let mut out = vec![0; 24];
        OsRng
            .try_fill_bytes(&mut out)
            .map_err(|_| "Tablo kaydedilemedi.")?;
        let payload = Payload {
            msg: &bytes,
            aad: &id.to_le_bytes(),
        };
        let encrypted = XChaCha20Poly1305::new((&*self.secret).into())
            .encrypt(out.as_slice().into(), payload)
            .map_err(|_| INVALID)?;
        out.extend(encrypted);
        Ok(out)
    }
    pub fn decode<T: serde::de::DeserializeOwned>(&self, id: i64, bytes: &[u8]) -> Result<T> {
        let (nonce, body) = bytes.split_at_checked(24).ok_or(INVALID)?;
        let payload = Payload {
            msg: body,
            aad: &id.to_le_bytes(),
        };
        let plain = Zeroizing::new(
            XChaCha20Poly1305::new((&*self.secret).into())
                .decrypt(nonce.into(), payload)
                .map_err(|_| INVALID)?,
        );
        serde_json::from_slice(&plain).map_err(|_| INVALID.into())
    }
}
