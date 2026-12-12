# Runtime step catalog

Steps are grouped by the operation or observation they express. The
keywords show where a step can be used. Matchers are listed as registered,
with a link to the Rust binding for each runner.

## Set send limits and queue datagrams

| Keyword | Step or matcher | Binding |
|---|---|---|
| Given | `the driver has a send limit of {int}` | [Runtime](../behaviour/outbox.rs) |
| When | `^the driver queues (datagram [0-9]+\|datagrams [0-9]+(?:, [0-9]+)* and [0-9]+)$` | [Runtime](../behaviour/outbox.rs) |
| Then | `^the driver has admitted (datagram [0-9]+\|datagrams [0-9]+(?:, [0-9]+)* and [0-9]+ in order)$` | [Runtime](../behaviour/outbox.rs) |
| Then | `^(datagrams are\|no datagrams are) waiting$` | [Runtime](../behaviour/outbox.rs) |

## Finish sends and clear waiting datagrams

| Keyword | Step or matcher | Binding |
|---|---|---|
| When | `^the transport finishes sending (datagram [0-9]+\|datagrams [0-9]+(?:, [0-9]+)* and [0-9]+)$` | [Runtime](../behaviour/outbox.rs) |
| When | `the driver checks the queue for sends it can start` | [Runtime](../behaviour/outbox.rs) |
| When | `the driver clears the waiting datagrams` | [Runtime](../behaviour/outbox.rs) |
| Then | `the send of datagram {int} is still in progress` | [Runtime](../behaviour/outbox.rs) |

## Observe send deadlines and cancellation

| Keyword | Step or matcher | Binding |
|---|---|---|
| When | `the clock reaches just before the deadline for datagram {int}` | [Runtime](../behaviour/outbox.rs) |
| When | `the clock reaches the send deadline` | [Runtime](../behaviour/outbox.rs) |
| Then | `the send of datagram {int} is cancelled` | [Runtime](../behaviour/outbox.rs) |

## Journal files and rehearsal

| Keyword | Step or matcher | Binding |
|---|---|---|
| Given | `^the journal is (missing\|current\|version (?:18\|34))$` | [Runtime](../behaviour/journal.rs) |
| When | `I rehearse the journal upgrade` | [Runtime](../behaviour/journal.rs) |
| Then | `^rehearsal finds (no journal\|the current version\|version (?:18\|34))$` | [Runtime](../behaviour/journal.rs) |
| Then | `^rehearsal predicts (no backup\|journal.db.v(?:18\|34))$` | [Runtime](../behaviour/journal.rs) |
| Then | `the journal is unchanged with no upgrade copy or scratch directory` | [Runtime](../behaviour/journal.rs) |
| Given | `^a rehearsal directory with (a held lock\|an unlocked file\|no lock file)$` | [Runtime](../behaviour/journal.rs) |
| When | `I clean up stale rehearsals` | [Runtime](../behaviour/journal.rs) |
| Then | `^the rehearsal directory is (kept\|removed)$` | [Runtime](../behaviour/journal.rs) |
| When | `I open the journal` | [Runtime](../behaviour/journal.rs) |
| Then | `the journal opens at the current version` | [Runtime](../behaviour/journal.rs) |
| Then | `the backup keeps journal version {int}` | [Runtime](../behaviour/journal.rs) |
| Given | `^a journal containing (an invalid record\|a corrupt suffix\|a flat file\|a legacy sibling)$` | [Runtime](../behaviour/journal.rs) |
| Then | `^opening reports a (malformed journal\|store error)$` | [Runtime](../behaviour/journal.rs) |
| When | `^the driver records (an envelope\|a fork\|a renewal\|all three kinds together\|nothing)$` | [Runtime](../behaviour/journal.rs) |
| Then | `the journal tail has {int} records` | [Runtime](../behaviour/journal.rs) |
| Then | `the journal tail matches the driver records in order` | [Runtime](../behaviour/journal.rs) |

## Recorded history

| Keyword | Step or matcher | Binding |
|---|---|---|
| Given | `journal {int} with checkpoint {int} and a later message` | [Runtime](../behaviour/journal/history.rs) |
| Then | `the original checkpoint and one later message survive` | [Runtime](../behaviour/journal/history.rs) |
| Then | `the envelopes have versions 17, 21 and 21` | [Runtime](../behaviour/journal/history.rs) |
| Then | `the old vote repeats and a competing vote is refused` | [Runtime](../behaviour/journal/history.rs) |
| When | `I checkpoint the restored node` | [Runtime](../behaviour/journal/history.rs) |
| Then | `the journal holds a current checkpoint` | [Runtime](../behaviour/journal/history.rs) |
| When | `I pin an owner and learn its recovery after a checkpoint` | [Runtime](../behaviour/journal/history.rs) |
| Then | `the recovered owner and replica survive restart` | [Runtime](../behaviour/journal/history.rs) |
| Given | `a driver recording a new group` | [Runtime](../behaviour/journal/history.rs) |
| When | `the driver records {int} messages beyond the minimum interval per round for {int} rounds with a restart after each` | [Runtime](../behaviour/journal/history.rs) |
| Then | `the database stays below three times the held bytes and the WAL within one MiB` | [Runtime](../behaviour/journal/history.rs) |
| When | `the driver sets the retention cutoff to {int}` | [Runtime](../behaviour/journal/history.rs) |
| Then | `the restored retention cutoff is {int}` | [Runtime](../behaviour/journal/history.rs) |
| When | `^the driver records up to one before the (minimum\|proportional) checkpoint interval$` | [Runtime](../behaviour/journal/history.rs) |
| Then | `all messages since the checkpoint remain in the tail` | [Runtime](../behaviour/journal/history.rs) |
| When | `the driver records one more chat` | [Runtime](../behaviour/journal/history.rs) |
| When | `a reader blocks compaction of a new checkpoint` | [Runtime](../behaviour/journal/history.rs) |
| Then | `background compaction eventually truncates the WAL after the reader leaves` | [Runtime](../behaviour/journal/history.rs) |

## Checkpoint privacy

| Keyword | Step or matcher | Binding |
|---|---|---|
| Given | `a checkpoint containing a sealed chat` | [Runtime](../behaviour/journal/removal.rs) |
| Then | `the journal contains the chat ciphertext` | [Runtime](../behaviour/journal/removal.rs) |
| When | `the author retracts the chat through the driver` | [Runtime](../behaviour/journal/removal.rs) |
| When | `I finish compaction` | [Runtime](../behaviour/journal/removal.rs) |
| When | `I close the journal` | [Runtime](../behaviour/journal/removal.rs) |
| Then | `no 16-byte sequence of the ciphertext remains in the database or WAL` | [Runtime](../behaviour/journal/removal.rs) |
| Then | `only the message header survives restart` | [Runtime](../behaviour/journal/removal.rs) |
| Given | `journal 28 with a clear moderation notice` | [Runtime](../behaviour/journal/removal.rs) |
| Then | `^the clear reason is (present\|absent) in the live journal$` | [Runtime](../behaviour/journal/removal.rs) |
| When | `I replace the clear notices twice` | [Runtime](../behaviour/journal/removal.rs) |
| Then | `the sealed checkpoint restores the original notice` | [Runtime](../behaviour/journal/removal.rs) |
| Then | `the old backup alone contains the clear reason after copying` | [Runtime](../behaviour/journal/removal.rs) |

## Coordinate an introduction

| Keyword | Step or matcher | Binding |
|---|---|---|
| Given | `Alice starts an introduction for Charlie then Bob expiring at 100 ms` | [Runtime](../behaviour/journal/introduction.rs) |
| Given | `^(Charlie\|Bob) (accepts\|declines\|accepts without trust) at (\d+) ms$` | [Runtime](../behaviour/journal/introduction.rs) |
| When | `^(Charlie\|Bob) (accepts\|declines\|accepts without trust) at (\d+) ms$` | [Runtime](../behaviour/journal/introduction.rs) |
| When | `Alice checkpoints, compacts and restarts at {int} ms` | [Runtime](../behaviour/journal/introduction.rs) |
| Then | `^only (Charlie\|Bob) has a pending request$` | [Runtime](../behaviour/journal/introduction.rs) |
| Then | `both recipients verify the committed bindings` | [Runtime](../behaviour/journal/introduction.rs) |
| Then | `^the exchange remains (declined\|withdrawn\|expired\|committed with delivery closed)$` | [Runtime](../behaviour/journal/introduction.rs) |
| Then | `the coordinator requires explicit trust` | [Runtime](../behaviour/journal/introduction.rs) |
| Given | `the journal refuses the next introduction update` | [Runtime](../behaviour/journal/introduction.rs) |
| Then | `the failed write yields no bindings` | [Runtime](../behaviour/journal/introduction.rs) |
| Then | `the journal and WAL contain neither recipient key nor the first request nonce` | [Runtime](../behaviour/journal/introduction.rs) |
| When | `Alice repeats the start with the original inputs` | [Runtime](../behaviour/journal/introduction.rs) |
| When | `the journal places Alice on a signing hold` | [Runtime](../behaviour/journal/introduction.rs) |
| Then | `the hold prevents a commitment` | [Runtime](../behaviour/journal/introduction.rs) |
| When | `Alice resumes the introduction at {int} ms` | [Runtime](../behaviour/journal/introduction.rs) |
| When | `Charlie's withdrawal wins while Bob's approval is being saved` | [Runtime](../behaviour/journal/introduction.rs) |
| Then | `a changed recipient or deadline cannot reuse the exchange key` | [Runtime](../behaviour/journal/introduction.rs) |
| Then | `another exchange cannot resume a copied row` | [Runtime](../behaviour/journal/introduction.rs) |
