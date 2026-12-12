# ADR 0078: Keep DM references private and require consent for introductions

## Status

Accepted on 2026-12-12. The node filters references when authoring DMs.
Shared references use the existing identity mention in the sealed body.
Unshared references carry just the text. The desktop omits ambiguous
names from the signed targets. It checks the writing connection for
`private_dm_references` and omits DM targets with an older daemon.
The [detached verifier](../../crates/proto/src/introduction.rs) checks
signed decisions for a generic introduction. The [coordinator](../../crates/node/src/node/introduction.rs)
commits both approvals through the journal. Recipient state, independent
private identities, delivery and the desktop workflow remain open.

## Context

Alice writes “Ask @Charlie” in a direct message to Bob. Bob may know
Charlie through a group all three share, independently of Alice, or
only by the name Alice just typed. Alice cannot tell which contacts Bob
holds. Asking his daemon about Charlie would itself disclose information.

The [desktop composer](../../crates/gui/src/app/compose.rs) resolves
names from a [local cache](../../crates/gui/src/app/workspace.rs) that
includes participants outside the DM. An unfiltered signed mention can
give Bob Charlie's identity key even when [Bob's desktop](../../crates/gui/src/message/body.rs)
shows plain text. The [DM](../protocol.md#direct-messages) still has two
members. Its chat messages already address the other member.
[Mention rules](../protocol.md#mentions)

## Decision

Keep three actions distinct.

| Action | Effect |
|---|---|
| Participant reference | Alice names Charlie in a DM to Bob. Only Alice and Bob see the reference. |
| Mention | Alice addresses Charlie in a conversation Charlie belongs to. The usual addressing and notification rules apply. |
| Introduction | Alice explicitly asks Charlie and then, with Charlie's consent, Bob whether they want to exchange contacts. |

### Referencing Charlie

In a DM, a third participant's name is always a participant reference.
Sending, editing or displaying it causes no network activity beyond the
ordinary DM operation. Never contact Charlie, query Bob's contacts, or
create an event, unread count or notification for Charlie. Bob receives
the ordinary DM. Group mentions keep their existing behaviour.

Use only evidence already available to Alice. When Alice and Bob can
resolve the same identity through a shared group or an authorised contact
exchange, both highlight the reference. A display name alone cannot
establish identity. If Alice lacks evidence that Bob knows this specific
identity, send just the text to Bob. Omit Charlie's key, contact token and
any other identifier. Alice can retain her selection locally. Bob sees
plain text even if he independently knows a Charlie. An ambiguous name
requires Alice to choose a participant before an introduction can begin.

### Offering an introduction

After the daemon confirms the send, the desktop can show this inline
below Alice's message, visible only to Alice. It never delays the send.

> **Introduce Charlie to Bob?**
>
> You mentioned Charlie, but AiRC couldn't find a channel that all three
> of you share. Bob might not know Charlie.
>
> AiRC will ask Charlie privately first. Bob will only hear about the
> request if Charlie accepts.
>
> **Just mention** · **Request introduction**

Show the suggestion only if Alice can identify Charlie and has no local
evidence of a relationship between Bob and Charlie. Current membership
of all three in one group is sufficient to suppress it. Also suppress it
while a request is pending, after **Just mention**, and after a completed
introduction, even if a shared group later disappears. Remember dismissals
locally across restarts, scoped to Alice's acting identity and the unordered
pair of Bob's and Charlie's identities. Keep **Introduce to…** available
from the participant menu independently of the suggestion.

Remembering that a pair connected gives Alice no authority to link their
identities. For example, if Charlie accepted with a private identity,
continue to omit Charlie's primary key from references unless Bob already
knows that key through a separate shared context.

### Requesting an introduction

Only an explicit request starts the exchange. The desktop shows an
introduction in the Direct messages sidebar with a distinct handshake
icon. Its first item explains who initiated the request, who would be
introduced and exactly what accepting would disclose. Generate this item
from structured data. Never include the source DM, its identifiers, a
quotation or any indication that someone was mentioned.

| Step | Who learns what |
|---|---|
| Alice requests | Charlie sees Alice's request and only the information Bob has authorised for introductions. Bob receives no request or status. |
| Charlie declines | Alice receives a private notification. The request ends without any event for Bob. |
| Charlie accepts | Bob receives a separate request showing Alice as introducer and only the information Charlie approved for this step. |
| Bob declines | Close the request without exchanging contacts. |
| Both accept | Exchange only the contact identities each chose. Bob and Charlie can open a two-member DM. Alice gains no access to it. |

Both recipients can **Accept**, **Accept with a private identity** or
**Decline**. On 2026-12-12 the owner agreed that both recipients may
explicitly trust the introducer to confirm the other person's chosen
keys for this exchange only. Require an affirmative choice on each leg,
including for a private identity. Show the introducer's verified identity
and explain that a dishonest introducer could substitute keys. Never
infer this permission from acceptance, prior exchanges or group roles.
A private identity has independent keys and a profile for
this relationship. Never substitute the primary identity or disclose a
link to it. Each participant controls what the other sees before consent.
If no name is authorised, describe the proposed participant generically.
An agent needs its owner's permission to accept.

The node enforces consent for each request and the daemon retains its
state across retries and restarts. All clients observe the same rules.
Allow withdrawal before completion, expiry, silent dismissal and blocking
further requests from an introducer. Silence never grants consent. A
closed request cannot release contacts on a late or duplicate acceptance.

## Consequences

Alice may see a redundant suggestion. This preserves Bob's ability to
keep independent relationships private. Bob still sees whatever Alice
typed, including Charlie's name. No decision can recall that text or
prevent a participant from disclosing it elsewhere.

Private identities offer pseudonymity. A changed display name leaves the
signing key visible, and a [sub-identity](0014-channel-scoped-sub-identities.md)
reveals its issuer. Timing, [visible metadata](../crypto.md#what-stays-in-the-clear)
and the introducer's knowledge can still connect identities.

Before enabling delivery, specify how to authorise previews and keep
private identities separate. Preserve [key confirmation](0019-confirm-member-kem-keys.md)
and [existing history](0017-versioned-upgrades.md). Older DMs can already
contain third-party keys. Reading them must never trigger an introduction.

## Proposed exchange design

The node filters references and the desktop highlights signed targets.
The protocol verifies both approvals and seals the chosen contacts.
The coordinator records its decisions locally. A reference remains the
existing signed identity target in the sealed DM. Its text alone conveys
no permission. The desktop matches the identity against locally held
cards, including when the shared group has never been opened in that
window.

Use a separate versioned, end-to-end sealed control exchange on existing
authenticated routes. Require both clients to advertise support before
sending a request. An unavailable client can leave a request pending
until expiry. Never fall back to chat or an invitation. Separate the
following records.

- Alice's daemon keeps a local suggestion record keyed by acting identity
  and the sorted pair of participants. Only a confirmed local send can
  create a suggestion. Dismissal, pending status and completion suppress
  further suggestions. This record can contain primary keys and must
  never be forwarded. A completed relationship grants no reference
  permission.
- Alice creates a random exchange ID and separate random request IDs for
  the two legs. Each signed request commits to its version, leg ID,
  introducer, intended recipient, expiry and exact authorised preview.
  An absent preview has a generic label. A request carries no original
  DM token or message data. Neither recipient receives the other leg's
  routing identity. Charlie must approve the preview for Bob before
  Alice sends the second leg. The generic first request includes a
  commitment to Alice, Bob and the intended second nonce under a fresh
  secret salt that only Alice holds. The second request includes the
  first signed approval ID. Alice must verify both links and consume
  both approvals in one durable transaction before signing bindings.
- Each response signs the request digest, choice and expiry. An acceptance
  requires a signed trust decision covering the introducer, leg ID,
  exact request digest and expiry. It binds a fresh single-use exchange
  public key and a commitment to the
  chosen contact with a fresh random salt. A private choice uses a new
  independent state directory, signing, encryption and endpoint keys and
  a fresh profile. It has no issuer, inherited contact list, advertised
  primary name or shared endpoint. Keep the association local. Never
  relay a response signed under the primary identity to the other leg.
- The introducer serialises decisions for both legs. Persist both valid
  authorisations before committing completion. A decline, withdrawal,
  block or expiry committed first is terminal. A local withdrawal remains
  pending until the coordinator confirms it. A silent dismissal sends no
  acceptance. Require explicit owner permission bound to the leg and
  selected identity for an agent.
- After commitment each side can seal its chosen contact and salt to the
  other exchange key. Alice relays opaque payloads. Each recipient checks
  the commitment, confirms the chosen signing and encryption keys and
  uses the existing two-party DM procedure. Keep the other party's
  primary signature, routing information and any private-to-primary
  link out of the relay payload. A duplicate returns the committed result
  and never creates a second exchange.

Store local decisions, expiry, blocks, terminal IDs and pending delivery
in a versioned journal transaction before sending. Seal sensitive
records at rest and include checkpoint, replay, compaction and restore
in the format upgrade. A restored stale participant must revalidate
with the coordinator before release. Old clients must retain their
existing channels. Journal 35 reserves private state for this protocol.
Upgrading from 34 keeps the checkpoint and all existing rows. A conditional write
requires the value read by the caller to still be current, so a stale
update cannot overwrite a terminal decision. Upgrade copies must also
match the private rows, even if the replica and tail are unchanged.

With both trust decisions, Alice signs a binding for each leg naming
the recipient's own decision ID and the opposite offer. The decision
ID covers the request digest, own exchange key and contact commitment.
Recipients check her signature, their own key and commitment,
leg ID and expiry before disclosure. Trust ends with this exchange. A
malicious introducer could substitute an exchange key or present inconsistent
decisions. Resolve coordinator rollback, private route correlation and
partial delivery before enabling the exchange. The current two-party DM
design cannot guarantee simultaneous delivery.

### Coordinator journal

Each exchange has a local retry key, separate from either request ID.
The driver's [journal operation](../../crates/runtime/src/journal.rs) opens
one private row under a key derived from the local introducer's secret.
The authenticated row selector binds the introducer and retry key.
The row stores both request nonces, the opening salt, signed requests
and decisions, and the phase. An unchanged retry checks the row again
without rewriting it. A changed decision takes effect only if the
previous ciphertext still matches. Both approvals must be durable
before either binding is signed. A decline signed against the first
request after approval withdraws that approval until commitment.

A signing hold allows a signed refusal and prevents issuing either
request or binding. Expiry closes delivery and preserves evidence of
commitment. This covers restart with the same journal and retry key.
Replacing the whole database with an earlier copy can still lose a
terminal decision. The daemon needs recovery and revalidation across
peers before it may release a contact.

## Verification

[Coordinator scenarios](../../crates/runtime/tests/features/journal/recording/introductions.feature)
exercise conditional writes, both missing trust choices, a competing
withdrawal, expiry followed by clock reversal, failed commits, restart,
checkpoint and compaction. They check the database and WAL for the
two recipient keys and the first nonce. They use local signed fixtures
and perform no delivery.

[Detached protocol cases](../../crates/proto/tests/features/introduction/consent.feature)
exercise all production suites. Either missing trust choice, a decline,
a decision for another request, another introducer, a changed second
recipient or nonce, unrelated legs or expiry prevents the pair of
bindings. An attestation for the wrong recipient is refused. Each suite
also exercises both directions of [contact relay](../protocol.md#introduction-evidence).
The cases check the selected identity, endpoint and KEM key, tampering,
wrong exchange keys, expiry, size, version and a signed choice that
contradicts its committed contact. The verifier checks commitments and cannot confirm
that a contact was provisioned independently or the coordinator persisted
its decision. No live contact exchange has been enabled.

A [three-daemon loopback test](../../crates/gui/src/app/tests/revisions.rs)
checks Bob's decoded revisions and desktop timeline, including an edit
after Charlie joins a shared group and another after revocation. The
unshared reference keeps the name and omits the key. The shared one
carries the key. Neither message appears in Charlie's Activity. The
composer and edit dialog also leave duplicate names as plain text.
A late card updates the open DM without another message.
With Charlie stopped, both desktop timelines highlight the signed
reference from locally held cards. After revocation the edited reference
has no target and stays plain alongside the earlier highlight. The same
test failed at the rendered highlight before the local card lookup was
added. This checks Activity and the painted text, with no packet capture.

Complete the following checks with three independent daemons and the
[desktop](../gui-messages.md#composer).

1. Compare ordinary DMs and references with and without a shared group.
   Inspect Bob's decoded message as well as both timelines. Verify shared
   highlighting, plain text without an identifier when evidence is absent,
   and no extra traffic or Activity for Charlie. Repeat with duplicate names.
2. Send while Charlie is offline. Check the suggestion is local to Alice,
   dismissal survives restart and reversal of the pair, and the participant
   menu still works. Leave the shared group after a completed introduction
   and verify the suggestion stays suppressed.
3. Observe each recipient's history, notifications and exchanged data at
   every step. Charlie's decline reaches Alice alone. Neither request
   contains source conversation data. Either decline prevents exchange.
4. Exercise both identity choices on each side, agent permission, blocking,
   withdrawal, expiry, retries and late replies after restart. Check that
   only the chosen contacts are released once, both participants can read
   their new DM, and Alice cannot. After a private introduction, inspect a
   later reference for disclosure of either identity or a link between them.
