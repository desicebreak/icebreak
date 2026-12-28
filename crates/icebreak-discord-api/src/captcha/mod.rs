//! Discord's captchas, which it asks for before a risky request such as
//! trading a QR login's ticket: hCaptcha, with a site key and request data
//! that change each time. Icebreak has no web view, so it serves a page with
//! the challenge on this machine's loopback address and opens it in the
//! browser, or on a phone over its own window. The page tells hCaptcha it's on discord.com, as hCaptcha's
//! mobile SDKs name their host, and posts the solution back. The request is
//! then sent again with it in `X-Captcha-Key`; see
//! https://docs.discord.food/topics/captcha-handling.
//!
//! While Settings → Advanced → Network names a proxy, the page's own server
//! relays hCaptcha's requests too, through that proxy: the page loads
//! hCaptcha's script from it and points the widget's hosts (`endpoint`,
//! `assethost`, `imghost`, `reportapi`) at it, so the browser only ever
//! talks to this machine. Without a proxy, the browser reaches hCaptcha
//! itself.
//!
//! The listener lives only while the page waits, so nothing stays running
//! once the captcha is solved or linking stops.

use std::{fmt, sync::OnceLock, time::Duration};

use anyhow::{Context, Result, bail};

use futures_util::{StreamExt, stream::FuturesUnordered};

use serde_json::Value;

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

/// How long the page waits for someone to solve it.
const WAIT: Duration = Duration::from_secs(10 * 60);

/// Browsers can preconnect without sending a request yet.
const REQUEST_WAIT: Duration = Duration::from_secs(10);

/// hCaptcha's widget asks for a dozen files at once while it loads through
/// the relay.
const MAX_CONNECTIONS: usize = 16;

/// The most a request to the page may send: the solution is a few KiB, and
/// a relayed answer to a challenge carries the pointer's moves.
const MOST: usize = 1024 * 1024;

/// How long one relayed request may take through the proxy.
const RELAY_WAIT: Duration = Duration::from_secs(30);

/// Where hCaptcha's own frames load from, which its API hears requests from.
const ASSETS: &str = "https://newassets.hcaptcha.com";

/// The hosts the relay reaches, by the name in its path. Images come from
/// `imgs`, as `imghost` drops the host from their addresses.
const RELAYED: [(&str, &str); 5] = [
    ("js", "https://js.hcaptcha.com"),
    ("assets", ASSETS),
    ("api", "https://api.hcaptcha.com"),
    ("imgs", "https://imgs.hcaptcha.com"),
    ("accounts", "https://accounts.hcaptcha.com"),
];

/// A captcha Discord asked for, from its answer's body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Captcha {
    pub sitekey: String,
    /// Data the challenge must carry, when Discord sends it.
    pub rqdata: Option<String>,
    /// What the retried request must carry back, when Discord sends them.
    pub rqtoken: Option<String>,
    pub session_id: Option<String>,
}

impl fmt::Display for Captcha {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Discord asked for a captcha")
    }
}

impl std::error::Error for Captcha {}

impl Captcha {
    /// The hCaptcha a refusal's body asks for. Other services, which
    /// Discord doesn't use now, aren't solved.
    pub fn from_body(body: &Value) -> Option<Self> {
        if !body["captcha_key"].is_array() || body["captcha_service"] != "hcaptcha" {
            return None;
        }
        let text = |key: &str| body[key].as_str().map(str::to_owned);
        Some(Self {
            sitekey: text("captcha_sitekey")?,
            rqdata: text("captcha_rqdata"),
            rqtoken: text("captcha_rqtoken"),
            session_id: text("captcha_session_id"),
        })
    }

    /// The headers a retried request carries with `solution`.
    pub fn headers<'a>(&'a self, solution: &'a str) -> Vec<(&'static str, &'a str)> {
        let mut headers = vec![("X-Captcha-Key", solution)];
        if let Some(rqtoken) = &self.rqtoken {
            headers.push(("X-Captcha-Rqtoken", rqtoken));
        }
        if let Some(session) = &self.session_id {
            headers.push(("X-Captcha-Session-Id", session));
        }
        headers
    }
}

/// How many captchas a request shows before giving up: Discord asks again
/// when it doesn't take a solution.
pub const TRIES: usize = 3;

/// Sends a request until Discord takes it, showing each captcha it asks for
/// first. `send` sends the request, with the last captcha's solution after
/// the first try, and `shown` hears the address of each captcha's page,
/// which waits until it's solved.
pub async fn solving<T, Sent: Future<Output = Result<T>>>(
    mut send: impl FnMut(Option<(Captcha, String)>) -> Sent,
    mut shown: impl FnMut(&str),
) -> Result<T> {
    let mut solved: Option<(Captcha, String)> = None;
    for tries in 0..=TRIES {
        let error = match send(solved.take()).await {
            Ok(answer) => return Ok(answer),
            Err(error) => error,
        };
        let Some(captcha) = error.downcast_ref::<Captcha>().cloned() else {
            return Err(error);
        };
        if tries == TRIES {
            bail!("Discord didn't take the captcha. Try again.");
        }
        let page = Page::serve(&captcha).await?;
        shown(&page.url);
        solved = Some((captcha, page.solution().await?));
    }
    unreachable!("the last captcha returns")
}

/// What hears that a page is served no longer, by its address.
static CLOSED: OnceLock<fn(&str)> = OnceLock::new();

/// Has `closed` hear each page's address once it's solved, given up or timed
/// out: a phone shows the page itself, and closes it then.
pub fn on_close(closed: fn(&str)) {
    let _ = CLOSED.set(closed);
}

/// Whether `url` is where a [`Page`] is served.
pub fn is_page(url: &str) -> bool {
    url.strip_prefix("http://127.0.0.1:")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(port, path)| {
            port.parse::<u16>().is_ok()
                && path.strip_prefix("captcha/").is_some_and(|id| {
                    id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
                })
        })
}

/// The page with a captcha, served until it's solved.
pub struct Page {
    /// Where to open it.
    pub url: String,
    path: String,
    html: String,
    listener: TcpListener,
    /// The client hCaptcha's requests are relayed with, through the proxy,
    /// when one is set.
    relay: Option<reqwest::Client>,
}

impl Drop for Page {
    fn drop(&mut self) {
        if let Some(closed) = CLOSED.get() {
            closed(&self.url);
        }
    }
}

impl Page {
    /// Serves `captcha` on the loopback address, at a path no other page
    /// can guess.
    pub async fn serve(captcha: &Captcha) -> Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .context("could not show the captcha")?;
        let port = listener.local_addr()?.port();
        let path = format!("/captcha/{:032x}", rand::random::<u128>());
        let url = format!("http://127.0.0.1:{port}{path}");
        let relay = match icebreak_discord_proto::net::proxy() {
            Some(_) => Some(relay_client()?),
            None => None,
        };
        let relayed = relay.as_ref().map(|_| format!("{url}/hc"));
        Ok(Self {
            html: page(captcha, relayed.as_deref()),
            url,
            path,
            listener,
            relay,
        })
    }

    /// Waits for the solution: the page is sent to whoever asks for it,
    /// and the solution comes back as a POST to the same path.
    pub async fn solution(&self) -> Result<String> {
        tokio::time::timeout(WAIT, async {
            let mut requests = FuturesUnordered::new();
            loop {
                tokio::select! {
                    connection = self.listener.accept(), if requests.len() < MAX_CONNECTIONS => {
                        let (stream, _) = connection?;
                        requests.push(self.answer(stream));
                    }
                    Some(answer) = requests.next() => match answer {
                        Ok(Some(solution)) => return Ok(solution),
                        Ok(None) => {}
                        Err(error) => tracing::debug!(%error, "a captcha page request failed"),
                    },
                }
            }
        })
        .await
        .context("Nobody solved the captcha in time. Try again.")?
    }

    /// Answers one request, giving the solution if it brought one.
    async fn answer(&self, mut stream: TcpStream) -> Result<Option<String>> {
        // A browser can open a connection and send nothing on it.
        let (head, body) = tokio::time::timeout(REQUEST_WAIT, read(&mut stream))
            .await
            .context("no request came")??;
        let mut words = head.split(' ');
        let (method, path) = (words.next(), words.next());
        if let (Some(client), Some(relayed)) = (
            &self.relay,
            path.and_then(|path| path.strip_prefix(self.path.as_str()))
                .and_then(|rest| rest.strip_prefix("/hc/")),
        ) {
            relay(client, &RELAYED, &mut stream, method, relayed, &head, body).await?;
            return Ok(None);
        }
        if path != Some(self.path.as_str()) {
            respond(&mut stream, "404 Not Found", "text/plain", b"").await?;
            return Ok(None);
        }
        let body = String::from_utf8_lossy(&body);
        match method {
            Some("GET") => {
                respond(
                    &mut stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    self.html.as_bytes(),
                )
                .await?;
                Ok(None)
            }
            Some("POST") if !body.trim().is_empty() => {
                respond(&mut stream, "204 No Content", "text/plain", b"").await?;
                Ok(Some(body.trim().to_owned()))
            }
            _ => {
                respond(&mut stream, "400 Bad Request", "text/plain", b"").await?;
                Ok(None)
            }
        }
    }
}

/// The client the relay sends hCaptcha's requests with: through the proxy,
/// without Discord's cookies.
fn relay_client() -> Result<reqwest::Client> {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    icebreak_discord_proto::net::with_proxy(reqwest::Client::builder())
        .connect_timeout(Duration::from_secs(15))
        .timeout(RELAY_WAIT)
        .build()
        .context("could not reach hCaptcha through the proxy")
}

/// Sends one of the page's requests on to hCaptcha, `relayed` naming one of
/// `hosts` and the path on it, and answers with what came back. The browser's
/// headers that say what it wants go along; its origin is given as
/// hCaptcha's frames', where the request would have come from.
async fn relay(
    client: &reqwest::Client,
    hosts: &[(&str, &str)],
    stream: &mut TcpStream,
    method: Option<&str>,
    relayed: &str,
    head: &str,
    body: Vec<u8>,
) -> Result<()> {
    let (name, path) = relayed.split_once('/').unwrap_or((relayed, ""));
    let Some((_, host)) = hosts.iter().find(|(known, _)| *known == name) else {
        return respond(stream, "404 Not Found", "text/plain", b"").await;
    };
    let method = match method {
        Some("GET") => reqwest::Method::GET,
        Some("POST") => reqwest::Method::POST,
        _ => return respond(stream, "405 Method Not Allowed", "text/plain", b"").await,
    };
    let mut request = client.request(method, format!("{host}/{path}"));
    for line in head.lines().skip(1) {
        let Some((header, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match header.trim().to_ascii_lowercase().as_str() {
            header @ ("accept" | "accept-language" | "content-type" | "user-agent") => {
                request = request.header(header, value);
            }
            "origin" => request = request.header("origin", ASSETS),
            "referer" => request = request.header("referer", format!("{ASSETS}/")),
            _ => {}
        }
    }
    if !body.is_empty() {
        request = request.body(body);
    }
    let answer = async {
        let answer = request.send().await?;
        let status = answer.status();
        let kind = answer
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|kind| kind.to_str().ok())
            .unwrap_or("application/octet-stream")
            .to_owned();
        Ok::<_, reqwest::Error>((status, kind, answer.bytes().await?))
    };
    match answer.await {
        Ok((status, kind, body)) => {
            let status = format!(
                "{} {}",
                status.as_str(),
                status.canonical_reason().unwrap_or("")
            );
            respond(stream, status.trim_end(), &kind, &body).await
        }
        Err(error) => {
            let error = error.without_url();
            tracing::debug!(%error, %name, "hCaptcha didn't answer through the proxy");
            respond(stream, "502 Bad Gateway", "text/plain", b"").await
        }
    }
}

/// A whole request: its head, and as much body as it says it has, which a
/// relayed request may send in any bytes.
async fn read(stream: &mut TcpStream) -> Result<(String, Vec<u8>)> {
    let mut request = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            bail!("the request ended early");
        }
        request.extend_from_slice(&chunk[..read]);
        if request.len() > MOST {
            bail!("the request is too large");
        }
        if let Some(end) = request.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&request[..end]).into_owned();
            let length = head
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().ok())?
                })
                .unwrap_or(0);
            if request.len() - end - 4 >= length {
                let body = request.split_off(end + 4);
                return Ok((head, body));
            }
        }
    }
}

async fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.shutdown().await?;
    Ok(())
}

/// The page: hCaptcha's widget for `captcha`, which posts its solution
/// back to the address it came from. With `relayed`, the relay's address,
/// the widget loads from it and sends everything to it.
fn page(captcha: &Captcha, relayed: Option<&str>) -> String {
    // As a JavaScript string, which can't end the script element early.
    let script = |value: &str| {
        serde_json::to_string(value)
            .unwrap_or_default()
            .replace("</", "<\\/")
    };
    let rqdata = captcha.rqdata.as_deref().map_or("null".to_owned(), script);
    let api = "render=explicit&onload=ready&recaptchacompat=off&host=discord.com";
    let api = match relayed {
        None => format!("https://js.hcaptcha.com/1/api.js?{api}"),
        // Its error reports and private state tokens off, which only reach
        // hCaptcha directly.
        Some(relay) => format!(
            "{relay}/js/1/api.js?{api}&endpoint={relay}/api&assethost={relay}/assets&imghost={relay}/imgs&reportapi={relay}/accounts&sentry=false&pat=off"
        ),
    };
    format!(
        r#"<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>Discord Captcha — Icebreak</title>
<style>
  body {{ margin: 0; min-height: 100vh; display: flex; flex-direction: column;
    align-items: center; justify-content: center; gap: 16px;
    background: #1e1f22; color: #dbdee1; font: 15px system-ui, sans-serif; }}
  h1 {{ font-size: 20px; margin: 0; }}
  p {{ margin: 0; color: #b5bac1; }}
</style>
<h1>Discord Captcha</h1>
<p id="note">Discord wants to check you're a person before continuing.</p>
<div id="captcha"></div>
<script>
  const sitekey = {sitekey};
  const rqdata = {rqdata};
  const note = document.getElementById("note");
  function ready() {{
    const id = hcaptcha.render("captcha", {{ sitekey, theme: "dark", callback: solved }});
    if (rqdata) hcaptcha.setData(id, {{ rqdata }});
  }}
  async function solved(solution) {{
    note.textContent = "Sending it to Icebreak...";
    try {{
      const answer = await fetch(location.pathname, {{ method: "POST", body: solution }});
      note.textContent = answer.ok
        ? "Done. You can close this page and go back to Icebreak."
        : "Icebreak didn't take it. Try again in Icebreak.";
    }} catch {{
      note.textContent = "Icebreak stopped waiting. Try again in Icebreak.";
    }}
  }}
</script>
<script src="{api}" async defer></script>
</html>
"#,
        sitekey = script(&captcha.sitekey),
    )
}

#[cfg(test)]
mod tests;
