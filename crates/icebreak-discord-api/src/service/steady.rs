//! Downloads that carry on through failures that pass: a connection that
//! dropped, a server that failed, and an attached file's address whose
//! signature ran out.

use icebreak_discord_proto::gifs;
use icebreak_model::retry::{Passing, Tries};

use super::*;

/// The failure of a download that may pass; none for one that won't, as when
/// the file isn't there or is refused here.
fn passing(error: &anyhow::Error) -> Option<Passing> {
    if !api::may_work_later(error) {
        return None;
    }
    match error.downcast_ref::<api::Refused>() {
        Some(refused) => Passing::of_status(refused.0.as_u16()),
        None => Some(Passing::Unreachable),
    }
}

/// One download as it's tried: its address, and what became of it so far.
pub(super) struct Steady {
    pub(super) url: String,
    tries: Tries,
    signed: bool,
}

impl Steady {
    pub(super) fn new(url: &str, tries: Tries) -> Self {
        Self {
            url: url.to_owned(),
            tries,
            signed: false,
        }
    }

    /// Part of the file came before the last failure.
    pub(super) fn progressed(&mut self) {
        self.tries.progressed();
    }

    /// Returns once the download is to be tried again at [`Self::url`], or
    /// gives `error` back when no try would help.
    pub(super) async fn after(&mut self, discord: &Discord, error: anyhow::Error) -> Result<()> {
        let mut error = error;
        let refused = error
            .downcast_ref::<api::Refused>()
            .is_some_and(|refused| refused.gone() || refused.forbidden());
        if refused && !self.signed && gifs::attached(&self.url) {
            match discord
                .refresh_attachments(std::slice::from_ref(&self.url))
                .await
            {
                Ok(fresh) => {
                    self.signed = true;
                    let fresh = fresh
                        .first()
                        .and_then(|(_, fresh)| gifs::signed_as(&self.url, fresh));
                    if let Some(fresh) = fresh.filter(|fresh| *fresh != self.url) {
                        self.url = fresh;
                        return Ok(());
                    }
                }
                Err(unsigned) if passing(&unsigned).is_some() => error = unsigned,
                Err(unsigned) => {
                    tracing::debug!(error = %unsigned, "could not sign a file's address again");
                }
            }
        }
        let Some(wait) = passing(&error).and_then(|failure| self.tries.after(failure)) else {
            return Err(error);
        };
        // The address stays out of the log: it names the attachment.
        tracing::debug!(
            error = format!("{error:#}"),
            ?wait,
            "will download a file again"
        );
        tokio::time::sleep(wait).await;
        Ok(())
    }
}

impl Discord {
    /// What `attempt` gives for `url`, tried as `tries` says.
    pub(super) async fn steadily<T, F>(
        &self,
        url: &str,
        tries: Tries,
        mut attempt: impl FnMut(String) -> F,
    ) -> Result<T>
    where
        F: Future<Output = Result<T>>,
    {
        let mut steady = Steady::new(url, tries);
        loop {
            match attempt(steady.url.clone()).await {
                Ok(done) => return Ok(done),
                Err(error) => steady.after(self, error).await?,
            }
        }
    }

    /// Streams a file to a sibling of `path`, so a failed or cancelled save
    /// leaves the chosen destination untouched, including when replacing an
    /// older copy. A download cut short goes on from where it stopped.
    pub async fn save_attachment(&self, url: &str, path: &Path, limit: u64) -> Result<()> {
        let folder = path.parent().unwrap_or(Path::new("."));
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        let mut steady = Steady::new(url, Tries::while_wanted());
        loop {
            let had = file.as_file().metadata()?.len();
            match self.go_on(&steady.url, file.as_file_mut(), limit).await {
                Ok(()) => break,
                Err(error) => {
                    if file.as_file().metadata()?.len() > had {
                        steady.progressed();
                    }
                    steady.after(self, error).await?;
                }
            }
        }
        file.persist(path).map_err(|error| error.error)?;
        Ok(())
    }

    /// Downloads the rest of `url` into `file`, which holds its start.
    async fn go_on(&self, url: &str, file: &mut std::fs::File, limit: u64) -> Result<()> {
        use futures_util::StreamExt;
        use std::io::{Seek, SeekFrom, Write};
        let had = file.metadata()?.len();
        if had > 0 {
            match self.api.download_part(url, had, None, limit).await {
                Ok(mut part) if part.start == had || part.start == 0 => {
                    // A server that takes no ranges sends it all again.
                    file.set_len(part.start)?;
                    file.seek(SeekFrom::Start(part.start))?;
                    while let Some(chunk) = part.chunks.next().await {
                        file.write_all(&chunk?).context("could not keep the file")?;
                    }
                    return file.flush().context("could not keep the file");
                }
                Err(error) if passing(&error).is_some() => return Err(error),
                // It can't go on from here, so it starts over.
                Ok(_) | Err(_) => {
                    file.set_len(0)?;
                    file.rewind()?;
                }
            }
        }
        self.api.download_into(url, file, limit).await.map(drop)
    }
}
