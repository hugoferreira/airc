//! Journal 35 encodes a sealed row as (version, nonce, ciphertext).
use airc_crypto::{Entropy, Suite, SymmetricKey};
use airc_proto::{Error::Invalid, decode_strict};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(super) struct Sealed {
    version: u8,
    #[serde(with = "airc_crypto::bytes")]
    nonce: Vec<u8>,
    #[serde(with = "airc_crypto::bytes")]
    ciphertext: Vec<u8>,
}

impl Sealed {
    pub(super) fn row(&self) -> crate::Result<Vec<u8>> {
        let bytes = airc_proto::encode(self)?;
        if bytes.len() > super::MAX_INTRODUCTION_ROW_BYTES as usize {
            return Err(Invalid("oversized local introduction").into());
        }
        Ok(bytes)
    }

    pub(super) fn decode(bytes: &[u8]) -> crate::Result<Self> {
        Ok(decode_strict(bytes)?)
    }

    pub(super) fn new(
        suite: &dyn Suite,
        key: &SymmetricKey,
        aad: &[u8],
        plain: &[u8],
        entropy: &mut dyn Entropy,
    ) -> crate::Result<Self> {
        let mut nonce = vec![0; suite.aead_nonce_len()];
        entropy.fill(&mut nonce)?;
        let ciphertext = suite.seal(key, &nonce, aad, plain)?;
        Ok(Self {
            version: 1,
            nonce,
            ciphertext,
        })
    }

    pub(super) fn open(
        &self,
        suite: &dyn Suite,
        key: &SymmetricKey,
        aad: &[u8],
    ) -> crate::Result<Vec<u8>> {
        if self.version != 1 || self.nonce.len() != suite.aead_nonce_len() {
            return Err(Invalid("invalid introduction journal record").into());
        }
        Ok(suite.open(key, &self.nonce, aad, &self.ciphertext)?)
    }
}
