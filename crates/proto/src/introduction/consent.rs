//! Evidence kept on one leg of an introduction.
use super::Binding;
use crate::encoding::validate_digest;
use crate::{Error, Result, Signable, Signed, limits};
use airc_crypto::{Digest, PublicKey, Registry};
use serde::{Deserialize, Serialize};

/// A fresh assertion of an already committed binding. The recipient
/// must compare the challenge with a pending local challenge and
/// verify the binding against its own request and decision.
#[derive(Serialize, Deserialize)]
pub struct Confirmation {
    /// Coordinator signing this statement.
    pub introducer: PublicKey,
    /// Digest of the binding, including both decision and opposite offer.
    pub binding: Digest,
    /// Single-use random challenge kept in memory by the recipient.
    pub challenge: [u8; 32],
}

impl Signable for Confirmation {
    const DOMAIN: &'static str = "airc/introduction/confirmation/v1";
    const MAX_PAYLOAD_BYTES: usize = limits::MAX_INTRODUCTION_BYTES;

    fn signer(&self) -> &PublicKey {
        &self.introducer
    }

    fn validate(&self, registry: &Registry) -> Result<()> {
        if self.challenge == [0; 32] || self.binding.suite != self.introducer.suite {
            return Err(Error::Invalid("invalid introduction confirmation"));
        }
        validate_digest(&self.binding, registry, "invalid confirmed binding")
    }
}

impl Confirmation {
    /// Check both signatures, the exact binding and the local challenge.
    pub fn verify(
        signed: &Signed<Self>,
        binding: &Signed<Binding>,
        challenge: &[u8; 32],
        registry: &Registry,
    ) -> Result<()> {
        let proof = signed.open(registry)?.value;
        let bound = binding.open(registry)?;
        if proof.challenge != *challenge
            || proof.introducer != bound.value.introducer
            || proof.binding != bound.id
        {
            return Err(Error::Invalid(
                "stale or unrelated introduction confirmation",
            ));
        }
        Ok(())
    }
}

/// An owner's permission for one agent to accept a specific introduction
/// with the specified contact. Retain locally. This never grants trust.
#[derive(Serialize, Deserialize)]
pub struct Permission {
    /// Current owner of the agent.
    pub owner: PublicKey,
    /// Agent receiving the introduction.
    pub agent: PublicKey,
    /// Digest of the exact request, including introducer and expiry.
    pub request: Digest,
    /// Identity whose contact may be disclosed.
    pub contact: PublicKey,
}

impl Signable for Permission {
    const DOMAIN: &'static str = "airc/introduction/owner-permission/v1";
    const MAX_PAYLOAD_BYTES: usize = limits::MAX_INTRODUCTION_BYTES;

    fn signer(&self) -> &PublicKey {
        &self.owner
    }

    fn validate(&self, registry: &Registry) -> Result<()> {
        if self.agent == self.owner || self.agent.suite != self.owner.suite {
            return Err(Error::Invalid("invalid introduction agent"));
        }
        for key in [&self.owner, &self.agent, &self.contact] {
            registry.get(key.suite)?.validate_signing_key(key)?;
        }
        validate_digest(
            &self.request,
            registry,
            "invalid permitted introduction request",
        )
    }
}
