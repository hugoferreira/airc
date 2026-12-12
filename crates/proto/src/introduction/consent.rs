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
/// What the introducer can confirm to the participant who refused.
/// Neither outcome authorises further contact disclosure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefusalOutcome {
    /// The exchange is closed without a commitment. Reveal no reason or
    /// information about the opposite leg.
    Closed,
    /// Both approvals committed before the refusal reached the introducer.
    AlreadyCommitted,
}

/// A signed response to one recipient's refusal, including a withdrawal.
/// Only this recipient and the introducer should see the receipt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefusalReceipt {
    /// Coordinator that issued the original request.
    pub introducer: PublicKey,
    /// Digest of that signed request.
    pub request: Digest,
    /// Digest of the recipient's signed negative decision.
    pub refusal: Digest,
    /// Durable outcome at the coordinator.
    pub outcome: RefusalOutcome,
}

impl Signable for RefusalReceipt {
    const DOMAIN: &'static str = "airc/introduction/refusal-receipt/v1";
    const MAX_PAYLOAD_BYTES: usize = limits::MAX_INTRODUCTION_BYTES;

    fn signer(&self) -> &PublicKey {
        &self.introducer
    }

    fn validate(&self, registry: &Registry) -> Result<()> {
        if self.request.suite != self.introducer.suite {
            return Err(Error::Invalid("wrong introduction receipt suite"));
        }
        validate_digest(&self.request, registry, "invalid receipted request")?;
        validate_digest(&self.refusal, registry, "invalid receipted refusal")
    }
}

impl RefusalReceipt {
    /// Verify all three signatures and bind the receipt to this leg's
    /// exact refusal. A receipt remains evidence after the deadline.
    pub fn verify(
        signed: &Signed<Self>,
        leg: super::Leg<'_>,
        registry: &Registry,
    ) -> Result<RefusalOutcome> {
        let receipt = signed.open(registry)?.value;
        let request = leg.request.open(registry)?;
        let refusal = leg.decision.open(registry)?;
        if refusal.value.acceptance.is_some()
            || refusal.value.recipient != request.value.recipient
            || refusal.value.request != request.id
            || receipt.introducer != request.value.introducer
            || receipt.request != request.id
            || receipt.refusal != refusal.id
        {
            return Err(Error::Invalid("unrelated introduction refusal receipt"));
        }
        Ok(receipt.outcome)
    }
}
