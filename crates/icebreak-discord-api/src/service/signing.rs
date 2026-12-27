//! Attached files' addresses signed again, those wanted at the same time in
//! one request: Discord takes fifty at once, and few requests.

use std::sync::Mutex;

use anyhow::{Result, anyhow};
use tokio::sync::oneshot;

use super::Discord;
use crate::api::{self, Refused, Stalled};

/// Addresses signed again in one request, the most Discord takes.
pub const SIGNED_AT_ONCE: usize = 50;

/// Why addresses weren't signed, for each that asked.
type Unsigned = std::sync::Arc<anyhow::Error>;
type Answer = Result<Option<String>, Unsigned>;

/// Addresses waiting to be signed, and whose turn it is to ask.
#[derive(Default)]
pub(super) struct Signing {
    waiting: Mutex<Vec<(String, oneshot::Sender<Answer>)>>,
    turn: tokio::sync::Mutex<()>,
}

impl Signing {
    fn waiting(&self) -> std::sync::MutexGuard<'_, Vec<(String, oneshot::Sender<Answer>)>> {
        self.waiting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Signs `url` with those that wait while another request is on its way:
    /// the first goes at once, and the rest together after it.
    async fn sign<F>(&self, url: &str, ask: impl Fn(Vec<String>) -> F) -> Answer
    where
        F: Future<Output = Result<Vec<(String, String)>>>,
    {
        let (mut answer, mut answered) = oneshot::channel();
        self.waiting().push((url.to_owned(), answer));
        let _turn = self.turn.lock().await;
        loop {
            match answered.try_recv() {
                Ok(answer) => return answer,
                // Whoever asked for it with theirs stopped halfway.
                Err(oneshot::error::TryRecvError::Closed) => {
                    (answer, answered) = oneshot::channel();
                    self.waiting().push((url.to_owned(), answer));
                }
                Err(oneshot::error::TryRecvError::Empty) => {}
            }
            let asked: Vec<_> = {
                let mut waiting = self.waiting();
                // Nobody waits for one whose tile left.
                waiting.retain(|(_, answer)| !answer.is_closed());
                let most = waiting.len().min(SIGNED_AT_ONCE);
                waiting.drain(..most).collect()
            };
            let mut urls: Vec<String> = asked.iter().map(|(url, _)| url.clone()).collect();
            urls.sort_unstable();
            urls.dedup();
            let signed = ask(urls).await.map_err(Unsigned::new);
            for (url, answer) in asked {
                let fresh = signed.as_ref().map_err(Clone::clone).map(|signed| {
                    let found = signed.iter().find(|(original, _)| *original == url);
                    found.map(|(_, fresh)| fresh.clone())
                });
                let _ = answer.send(fresh);
            }
        }
    }
}

impl Discord {
    /// Signs the addresses of attached files again, up to fifty at once,
    /// each with the address asked for.
    pub async fn refresh_attachments(&self, urls: &[String]) -> Result<Vec<(String, String)>> {
        self.api.refresh_attachments(urls).await
    }

    /// Signs one attached file's address again, in one request with the
    /// others wanted now; none when Discord doesn't sign it.
    pub async fn sign_attachment(&self, url: &str) -> Result<Option<String>> {
        self.signing
            .sign(url, async |urls: Vec<String>| {
                self.api.refresh_attachments(&urls).await
            })
            .await
            .map_err(|error| again(&error))
    }
}

/// `error` for one of those it came to, still saying whether it may pass.
fn again(error: &anyhow::Error) -> anyhow::Error {
    match error.downcast_ref::<Refused>() {
        Some(refused) => Refused(refused.0).into(),
        None if api::may_work_later(error) => Stalled.into(),
        None => anyhow!("{error:#}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn addresses_wanted_together_are_signed_in_few_requests() {
        let signing = Signing::default();
        let requests = Mutex::new(Vec::new());
        let ask = async |urls: Vec<String>| {
            requests.lock().unwrap().push(urls.len());
            tokio::task::yield_now().await;
            let signed = urls.into_iter().filter(|url| url != "gone");
            Ok(signed
                .map(|url| (url.clone(), format!("{url}?ex=1")))
                .collect())
        };
        let mut urls: Vec<String> = (0..70).map(|number| format!("file-{number}")).collect();
        urls.push("gone".into());
        let answers =
            futures_util::future::join_all(urls.iter().map(|url| signing.sign(url, ask))).await;
        for (url, answer) in urls.iter().zip(answers) {
            let expected = (url != "gone").then(|| format!("{url}?ex=1"));
            assert_eq!(answer.unwrap(), expected);
        }
        let requests = requests.into_inner().unwrap();
        assert!(requests.len() <= 3, "{requests:?}");
        assert!(requests.iter().all(|asked| *asked <= SIGNED_AT_ONCE));
    }

    #[tokio::test]
    async fn a_failure_reaches_each_that_asked_and_says_whether_it_may_pass() {
        let signing = Signing::default();
        let ask = async |_: Vec<String>| {
            tokio::task::yield_now().await;
            Err(Refused(reqwest::StatusCode::BAD_GATEWAY).into())
        };
        let (one, two) = tokio::join!(signing.sign("one", ask), signing.sign("two", ask));
        for error in [one.unwrap_err(), two.unwrap_err()] {
            assert!(api::may_work_later(&again(&error)));
        }
    }
}
