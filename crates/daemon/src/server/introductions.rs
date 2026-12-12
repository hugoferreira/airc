//! Local consent only. Signed decisions and private identity material never
//! leave the daemon through the request controls.
use airc_node::introduction::{
    ContactChoice, IntroductionRecord, RecipientRequest, Response, ResponseStatus,
};
use serde_json::{Value, json};

use super::{Core, Request, Shared, api, journal_failed, node_error, now, result, text};

impl Shared {
    fn introduction_result<T>(
        &self,
        core: &mut Core,
        saved: Result<airc_node::Result<T>, airc_state::Error>,
    ) -> Result<T, api::Error> {
        saved
            .map_err(|_| {
                self.fail_journal(core);
                journal_failed()
            })?
            .map_err(node_error)
    }

    fn respond(
        &self,
        core: &mut Core,
        handle: &RecipientRequest,
        action: Response<'_>,
    ) -> Result<ResponseStatus, api::Error> {
        let saved = core
            .journal
            .respond_to_introduction(&mut core.node, handle, action, now());
        self.introduction_result(core, saved)
    }

    fn pending_introductions(
        &self,
        core: &mut Core,
        after: Option<String>,
    ) -> Result<Value, api::Error> {
        let after = after
            .map(|cursor| {
                let invalid = || api::Error::argument("introduction cursor");
                if cursor.len() > 512 {
                    return Err(invalid());
                }
                let bytes = text::unhex(&cursor).ok_or_else(invalid)?;
                core.node
                    .open_introduction_cursor(&self.main, &bytes)
                    .map_err(|_| invalid())
            })
            .transpose()?;
        let reader = core
            .node
            .introduction_reader(&self.main)
            .map_err(node_error)?;
        let page = core.journal.introduction_page(&reader, after.as_ref());
        let page = self.introduction_result(core, page)?;
        let mut requests = Vec::new();
        for record in page.records {
            let IntroductionRecord::Recipient(handle) = record else {
                continue;
            };
            let approved = match self.respond(core, &handle, Response::Receive)? {
                ResponseStatus::Waiting => false,
                ResponseStatus::Accepted {
                    released: false, ..
                } => true,
                _ => continue,
            };
            requests.push(api::IntroductionRequest {
                approved,
                request: text::hex(&handle.journal_key()),
                introducer: text::identity(&handle.request().introducer),
                expires_ms: handle.request().expires_ms,
            });
        }
        let next = page
            .next
            .map(|key| {
                core.node
                    .introduction_cursor(&self.main, &key)
                    .map(|bytes| text::hex(&bytes))
                    .map_err(node_error)
            })
            .transpose()?;
        result(api::IntroductionPage { requests, next })
    }

    pub(super) fn handle_introduction(&self, operation: Request) -> Result<Value, api::Error> {
        let mut core = self.core();
        if core.journal_failed {
            return Err(journal_failed());
        }
        let reference = match operation {
            Request::IntroductionRequests { after } => {
                return self.pending_introductions(&mut core, after);
            }
            Request::IntroductionAccept { ref request, .. }
            | Request::IntroductionDecline { ref request }
            | Request::IntroductionDismiss { ref request }
            | Request::IntroductionBlock { ref request } => request,
            _ => unreachable!(),
        };
        let selector: [u8; 48] = (reference.len() == 96)
            .then(|| text::unhex(reference))
            .flatten()
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or_else(|| api::Error::argument("introduction request"))?;
        let missing = || api::Error::new("not_found", "no such introduction request");
        let row = core
            .journal
            .private(&selector)
            .map_err(|_| api::Error::internal("cannot read introduction request"))?
            .ok_or_else(missing)?;
        let handle = core
            .node
            .recover_introduction_request(&self.main, &selector, &row)
            .map_err(|_| missing())?;
        let done = match operation {
            Request::IntroductionAccept {
                trust_introducer, ..
            } => {
                let trusted = text::parse_identity(&trust_introducer)
                    .ok_or_else(|| api::Error::argument("introducer identity"))?;
                matches!(
                    self.respond(
                        &mut core,
                        &handle,
                        Response::Accept {
                            trusted_introducer: &trusted,
                            contact: ContactChoice::Primary,
                            permission: None
                        }
                    )?,
                    ResponseStatus::Decision(_)
                )
            }
            Request::IntroductionDecline { .. } => matches!(
                self.respond(&mut core, &handle, Response::Decline)?,
                ResponseStatus::Decision(_)
                    | ResponseStatus::Withdrawing(_)
                    | ResponseStatus::RefusalPending
                    | ResponseStatus::Acknowledged(_)
            ),
            Request::IntroductionDismiss { .. } => matches!(
                self.respond(&mut core, &handle, Response::Dismiss)?,
                ResponseStatus::Closed
            ),
            Request::IntroductionBlock { .. } => {
                let Core { node, journal, .. } = &mut *core;
                let saved = journal.block_introducer(node, &handle);
                self.introduction_result(&mut core, saved)?;
                true
            }
            _ => unreachable!(),
        };
        if !done {
            return Err(api::Error::invalid(
                "introduction request is no longer available",
            ));
        }
        Ok(json!({}))
    }
}
