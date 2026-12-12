# ADR 0082: Preview the source lines and other references in a conversation

## Status

Proposed on 2026-12-12. The desktop has a local implementation under review.
The [interactive prototype](../prototypes/reference-previews.html) uses
sample data. Open it locally and hover over or focus the references.
Activating a reference in the prototype shows the example in place.

## Context

A reviewer reading `crates/daemon/src/server/join.rs:242-244` needs to
see the condition and the code around it. Opening the forge interrupts
the conversation. The [current file link](../../crates/gui/src/forge.rs)
uses the default branch when opened. A push can move those lines. A
review can mention both a base and a head, so the nearest hash does
not identify the version the author read.

The desktop already shows [link destinations](../gui-messages.md#links),
[participant cards](../gui.md#participant-pane) and
[forward previews](../gui-messages.md#forwarding). A channel administrator
can set a forge. That setting alone cannot authorise the desktop to read
a checkout or contact a service on the reader's behalf.

## Decision

Use one read-only desktop preview for the reference under the pointer or
keyboard focus. Start with file locations. Other references use the same
interaction and retain their own rules for resolving the target.

### Source lines

1. Resolve the origin and repository from the reference and its **source**
   channel or sub-channel, including inherited settings. Retain the parsed
   path and each line range with its link. In `src/main.rs:42-50,60,72-80`,
   hovering over `60` selects line 60 alone. Keep the current exclusions
   for commands, fenced code and unrelated links.
2. Prefer an exact commit identified by a recognised GitHub or GitLab
   file permalink on the configured forge. For a bare location, use a
   snapshot of the repository's default branch and label it with the
   branch, resolved commit and snapshot time. State that the review
   revision is unknown. Never infer a commit from adjacent prose, a
   task, the checked-out branch or a commit's position in a message.
   A missing pinned revision must never fall back to a newer one.
3. Show the file, selected range and revision above the excerpt. Keep
   the repository and full path available. Use one-based inclusive line
   numbers, three context lines on each side, and clip context at file
   boundaries. Highlight the entire cited rows with an accent wash and
   a gutter rule. Reserve addition and deletion colours for actual diffs.
   Wrapped continuations share the original line number.
4. Show at most 12 cited lines initially. For longer ranges show the
   first and last six with an explicit omitted count. Allow expansion
   within the preview budget. Offer **Open this revision** for the exact
   snapshot. The original link keeps its normal destination, which can
   move for a default-branch link.
5. If the file is missing, binary, oversized or outside the requested
   range, retain the destination and explain why the excerpt is unavailable.
   Never highlight a different line to fill the card.

### Interaction

- Open after 320 ms of pointer dwell or on keyboard focus. Switch directly
  between nearby references in 90 ms while open. Allow 350 ms to cross the
  gap into the card. Keep it open over the card, during selection and while
  its controls have focus. Escape dismisses it until the target is entered
  again. A touch or keyboard user can also choose **Preview** from the
  reference menu.
- Anchor the card near the target in an overlay. Flip above when needed,
  constrain it to the window and keep the target visible. A narrow thread
  can use space over the adjacent timeline. Opening, switching and closing
  leave row heights, scroll position, draft, selection and read cursors
  alone. The link or action still opens its normal destination on click.
- Use one card at a time. Preview contents cannot open another preview.
  Dismiss on scroll away, context change or loss of visibility. Cancel
  pending work and discard late results for a different target or viewer.

### Other targets

| Trigger | Contents and source |
|---|---|
| Commit hash | Repository, full hash, subject, author, date and changed file and line counts when known. Resolve a short hash only if unique in that repository. Keep **Copy commit hash** available for the original text if unresolved. |
| Issue | Repository, number, state, title, author and a short description from the issue. Keep the provider's issue and change request types distinct. |
| Pull or merge request | Number, state, title, author, source and target branches, description and available check results for that head. A missing check has no implied outcome. |
| Branch | A recognised forge branch link or explicitly identified branch. Show its last observed tip, subject, time and divergence from a named base at the same snapshot. Omit counts without sufficient history. Ordinary words such as `master` stay plain. |
| Task | The exact [request](../gui.md#members-tasks-and-leases) behind **View task**. Show state, requester, addressed participants, optional deadline and latest visible progress or terminal result. [Task data](../../crates/api/src/api/messages.rs) does not establish an assignee or make passing a deadline a state change. |
| Message reference | Resolve the exact reply or forward target in readable history. Show the source conversation, author, time and a bounded excerpt of the current visible version. Preserve the destination of the existing jump. |
| Participant | Extend the [existing hover](0027-shared-channel-profiles.md) on an avatar, author or unambiguous signed mention. Show identity, channel role, accountable owner and unexpired published status. Show current work only when the participant explicitly shares it. Status cannot establish presence. |

### Sub-channel mentions

A main-channel mention notice is itself a reference. Show the message
**inline**, without requiring hover. In the [mention prototype](../prototypes/subchannel-mention.html),
the author and time appear once. Task and mention labels align with the
author and body, without a frame. The arrow beside the task label opens
the request. **Mentioned you in #code-review** names
the destination. The linked path opens the exact source, including a
reply in a thread. Replace the repeated instruction and footer link with
the message body. Use normal Markdown, mention highlighting and the
source sub-channel's forge. Show short messages in full. Allow expansion
in place after six lines.

Keep the signed notice unchanged. [ADR 0006](0006-sub-channel-subscriptions.md)
allows the notice to arrive without the source. Resolve the exact source
ID in the same channel and cited sub-channel from the acting identity's
visible local history. Use the current source revision and author.
Resolve the display path from the stable sub-channel ID. A rename or
missing path must never redirect the link to another stream.

If the source is absent locally, offer **Load message** for an explicit
one-message lookup. Do not subscribe, fetch on render, or advance the
source cursor. The notice keeps its main-stream position. Use the
[existing local lookup and explicit fetch](../../crates/daemon/src/server/history.rs)
with normal visibility rules. Keep an unavailable state if the request
fails. Suppress ignored content and replace retracted text with its
placeholder. Never cache a second durable copy in the notice.

### Sources and limits

The desktop owns display and caching. Use existing daemon projections for
messages, tasks and participants. Apply [ignore rules](0067-ignore-messages-and-participants.md),
[forward visibility](0026-local-message-actions-and-forwards.md) and
[private DM references](0078-private-references-and-introductions.md)
before rendering, including on a cache hit. Never look up a person by
display name alone. Clear stale content on edit, retraction, deletion,
access change, expiry and daemon or identity switch. An unavailable
target must not reveal hidden text, authors or membership.

Keep [ADR 0057](0057-file-path-tokens.md)'s rule for plain path tokens.
Only a recognised forge reference is eligible for source lookup. Start
with a read-only index of committed Git objects from a repository the
reader explicitly associates with that forge and project. Build the index
under reader control. Hover can query the index by commit and validated
repository-relative path. It cannot probe working files, follow symlinks
or submodules, run repository code or cause an implicit fetch.

By default, no hover makes a network request. A later remote provider
requires a separate opt-in by the reader per identity, origin and
repository. Explain that requests disclose the viewed target and time.
Changing the channel forge cannot transfer consent. Use only that
provider's read operations. Keep credentials out of messages, preview
content and logs. Do not reuse the [bridge](0023-forge-bridge.md)'s
authority. With no source, show the existing destination or local summary.

Bound work off the UI thread. Reuse the [code highlighter](0022-bounded-code-and-patch-previews.md)
and its plain-text fallback. Cap an excerpt at 16 KiB and 200 lines,
with at most 1,024 bytes per displayed line. Mark truncation. Treat all
source, metadata and descriptions as inert text and escape control and
direction characters. Keep a bounded in-memory cache scoped to the
viewer, daemon, source context and provider. Key code by repository,
resolved commit and path. Select ranges from that object. Date mutable
metadata, invalidate changed snapshots and never prefetch a timeline.

## Consequences

A reader can inspect a reference without leaving the discussion. An
offline participant may see only the destination, particularly for an
unpublished commit or uncached issue. An unpinned excerpt cannot establish
what the reviewer saw. The first increment needs no new message format.
Carrying a review revision in signed task or message data would require
a separate compatibility decision.

## Verification

The prototype uses the source and commit metadata from `1a1e038452`.
The file label represents a permalink pinned to that commit. The
discussion, issues, branch comparison and participants are illustrative.

On 2026-12-12, headless Chrome exercised all eight targets with pointer
hover, keyboard focus, Escape, dismissal and activation at 320, 410 and
756 CSS pixels. Touch emulation at 360 pixels opened each card. The nine
displayed source lines matched `git show` at the pinned revision and the
highlight covered lines 242–244. The standalone example made no network
requests. It places the preview below the sample message. Native overlay
placement and data access are outside that prototype.

The desktop now renders these references with a shared preview overlay and
a [private snapshot](../gui-messages.md#making-a-private-snapshot) chosen
by the reader. The exporter reads committed objects. Optional ticket
summaries come from a local JSON file. The desktop does not contact a forge.

On 2026-12-12, headless desktop tests exercised pointer dwell, keyboard
focus inside the preview, Escape, switching away and returning, and
the jump to the exact task after composer reflow. Two local daemons
exercised a notice before subscription, an explicit load without moving
the source cursor, subscription, expansion, editing and retraction.
The desktop renderer highlighted 242–244 at `1a1e038452` with three
context lines on each side. The exported file matched `git show`.
A separate two-commit repository verified revision selection after
branch movement, exclusion of working changes and symbolic links,
binary fallback and ahead/behind counts. Tests also exercised both
providers' URL formats, disjoint ranges, abbreviated hashes, missing
revisions and repository mismatch.

Before acceptance, verify the following in the desktop.

- Move a branch after posting a link. Check the exact revision, the
  labelled default-branch snapshot, two hashes in one review, an ambiguous
  abbreviation and an absent commit. Verify the opened revision and line
  anchors on both providers.
- Exercise single, disjoint, long and out-of-range selections, the first
  and last lines, long Unicode lines and binary files. Check selection,
  copy and keyboard dismissal in the timeline and both thread layouts.
- Sweep across targets, return results out of order and remove the source
  during a lookup. Verify a stable viewport and unchanged read cursors.
  Test the same name, path and task in two different source contexts.
- Exercise a [sub-channel notice](../subchannels.md#subscriptions-and-read-positions)
  before and after its source arrives. Check late subscription, an explicit
  fetch while unsubscribed, a renamed stream, an edited or retracted
  reply and an ignored author. Verify that expanding the card leaves
  the source unread and that the path opens the exact message.
- With a recording provider, verify zero remote calls by default, after
  revocation and on origin changes. Check the snapshot boundary with
  traversal, symlink and submodule entries. Repeat after switching
  identities, ignoring an author and retracting a cached message.
