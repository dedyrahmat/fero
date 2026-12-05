use crate::{Command, icons::BRAND_SVG, preferences::Accent};
use anyhow::{Context, Result, ensure};
use base64::{Engine as _, engine::general_purpose};
use fero::Transfer;
use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    Method, Request, Response, StatusCode,
    body::{Bytes, Incoming},
    header,
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use ring::{digest, rand};
use rusqlite::{Connection, OptionalExtension, params};
use rustls::{
    ServerConfig,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
};
use std::{
    collections::HashMap,
    convert::Infallible,
    net::{IpAddr, SocketAddr, TcpListener},
    path::PathBuf,
    sync::{Arc, Mutex, RwLock, mpsc::Sender},
    thread,
    time::Duration,
};
use subtle::ConstantTimeEq;
use tokio::sync::{Semaphore, oneshot};
use tokio_rustls::TlsAcceptor;

const MAX_TORRENT: usize = 10_000_000;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
/// A client that has not finished TLS or its request headers by then is dropped.
const OPENING_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_CONNECTIONS: usize = 64;
const MAX_CONNECTIONS_PER_ADDRESS: usize = 8;

/// Counts open connections by client address, so one device cannot take them all.
#[derive(Clone, Default)]
struct Clients(Arc<Mutex<HashMap<IpAddr, usize>>>);

struct ClientSlot(Clients, IpAddr);

impl Clients {
    fn enter(&self, address: IpAddr) -> Option<ClientSlot> {
        let mut open = self.0.lock().expect("LAN client lock");
        let count = open.entry(address).or_default();
        (*count < MAX_CONNECTIONS_PER_ADDRESS).then(|| {
            *count += 1;
            ClientSlot(self.clone(), address)
        })
    }
}

impl Drop for ClientSlot {
    fn drop(&mut self) {
        let mut open = self.0.0.lock().expect("LAN client lock");
        if let Some(count) = open.get_mut(&self.1) {
            *count -= 1;
            if *count == 0 {
                open.remove(&self.1);
            }
        }
    }
}

#[derive(Clone)]
pub struct WebSettings {
    pub address: SocketAddr,
    pub enabled: bool,
    pub certificate: PathBuf,
    pub private_key: PathBuf,
}

pub fn is_lan_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_link_local() || ip.is_loopback(),
        IpAddr::V6(ip) => ip.is_unique_local() || ip.is_loopback(),
    }
}

impl WebSettings {
    fn tls(&self) -> Result<Arc<ServerConfig>> {
        ensure!(
            is_lan_ip(self.address.ip()) && self.address.port() != 0,
            "Enter a private LAN IP address and port"
        );
        let certificates = CertificateDer::pem_file_iter(&self.certificate)
            .context("Open TLS certificate")?
            .collect::<Result<Vec<_>, _>>()
            .context("Read TLS certificate")?;
        let key = PrivateKeyDer::from_pem_file(&self.private_key)
            .context("Read a supported TLS private key")?;
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        Ok(Arc::new(
            ServerConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()?
                .with_no_client_auth()
                .with_single_cert(certificates, key)
                .context("Load HTTPS certificate and matching key")?,
        ))
    }
}

pub enum WebAction {
    List,
    Magnet(String),
    Torrent(Vec<u8>),
    Pause(i64, bool),
}

pub type Reply = oneshot::Sender<Result<(Vec<Transfer>, crate::preferences::Preferences), String>>;

#[derive(Default)]
pub struct WebControl {
    settings: Option<WebSettings>,
    server: Option<Server>,
}

#[derive(Clone)]
struct Access {
    tls: Arc<ServerConfig>,
    credentials: [u8; 32],
}

type SharedAccess = Arc<RwLock<Access>>;

impl WebControl {
    pub fn load(&mut self, db: &Connection, commands: &Sender<Command>) -> Result<()> {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS web_access (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                address TEXT NOT NULL, certificate TEXT NOT NULL,
                private_key TEXT NOT NULL, credentials BLOB NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1
            );",
        )?;
        let has_enabled: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('web_access') WHERE name = 'enabled')",
            [],
            |row| row.get(0),
        )?;
        if !has_enabled {
            db.execute(
                "ALTER TABLE web_access ADD COLUMN enabled INTEGER NOT NULL DEFAULT 1",
                [],
            )?;
        }
        let saved = db
            .query_row(
                "SELECT address, certificate, private_key, credentials, enabled FROM web_access WHERE id = 1",
                [],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, [u8; 32]>(3)?, row.get::<_, bool>(4)?)),
            )
            .optional()?;
        if let Some((address, certificate, private_key, credentials, enabled)) = saved {
            let settings = WebSettings {
                address: address.parse()?,
                certificate: certificate.into(),
                private_key: private_key.into(),
                enabled,
            };
            self.settings = Some(settings.clone());
            if !enabled {
                return Ok(());
            }
            let access = Access {
                tls: settings.tls()?,
                credentials,
            };
            self.server = Some(Server::start(settings.address, access, commands.clone())?);
        }
        Ok(())
    }

    pub fn retry_pending(&mut self, db: &Connection, commands: &Sender<Command>) -> bool {
        self.settings
            .as_ref()
            .is_some_and(|settings| settings.enabled)
            && self.server.is_none()
            && self.load(db, commands).is_ok()
            && self.server.is_some()
    }

    pub fn view(&self) -> (Option<WebSettings>, bool) {
        (self.settings.clone(), self.server.is_some())
    }

    pub fn set_enabled(
        &mut self,
        db: &Connection,
        commands: &Sender<Command>,
        enabled: bool,
    ) -> Result<()> {
        let settings = self.settings.as_mut().context("Save LAN settings first")?;
        if settings.enabled == enabled {
            return Ok(());
        }
        let server = if enabled {
            let tls = settings.tls()?;
            let credentials = db.query_row(
                "SELECT credentials FROM web_access WHERE id = 1",
                [],
                |row| row.get(0),
            )?;
            Some(Server::start(
                settings.address,
                Access { tls, credentials },
                commands.clone(),
            )?)
        } else {
            None
        };
        db.execute("UPDATE web_access SET enabled = ?1 WHERE id = 1", [enabled])?;
        self.server = server;
        settings.enabled = enabled;
        Ok(())
    }

    pub fn save(
        &mut self,
        db: &Connection,
        commands: &Sender<Command>,
        mut settings: WebSettings,
    ) -> Result<String> {
        settings.enabled = true;
        let tls = settings.tls()?;
        let secret = rand::generate::<[u8; 24]>(&rand::SystemRandom::new())
            .map_err(|_| anyhow::anyhow!("Could not generate web credentials"))?;
        let password = general_purpose::URL_SAFE_NO_PAD.encode(secret.expose());
        let access = Access {
            tls,
            credentials: hash(format!("fero:{password}").as_bytes()),
        };
        let previous = self
            .server
            .as_ref()
            .filter(|server| server.address == settings.address);
        let replacement = if previous.is_none() {
            Some(Server::start(
                settings.address,
                access.clone(),
                commands.clone(),
            )?)
        } else {
            None
        };
        db.execute(
            "REPLACE INTO web_access (id, address, certificate, private_key, credentials, enabled) VALUES (1, ?1, ?2, ?3, ?4, 1)",
            params![
                settings.address.to_string(),
                settings
                    .certificate
                    .to_str()
                    .context("Certificate path must be valid UTF-8")?,
                settings
                    .private_key
                    .to_str()
                    .context("Private key path must be valid UTF-8")?,
                access.credentials,
            ],
        )?;
        if let Some(previous) = previous {
            *previous.access.write().expect("Web credentials lock") = access;
        } else {
            self.server = replacement;
        }
        self.settings = Some(settings);
        Ok(password)
    }
}

fn hash(bytes: &[u8]) -> [u8; 32] {
    digest::digest(&digest::SHA256, bytes)
        .as_ref()
        .try_into()
        .expect("SHA-256 length")
}

struct Server {
    address: SocketAddr,
    access: SharedAccess,
    shutdown: Option<oneshot::Sender<()>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Server {
    fn start(address: SocketAddr, access: Access, commands: Sender<Command>) -> Result<Self> {
        let listener =
            TcpListener::bind(address).with_context(|| format!("Listen on {address}"))?;
        listener.set_nonblocking(true)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let listener = {
            let _entered = runtime.enter();
            tokio::net::TcpListener::from_std(listener)?
        };
        let access = Arc::new(RwLock::new(access));
        let thread_access = access.clone();
        let (shutdown, mut stop) = oneshot::channel();
        let thread = thread::Builder::new().name("fero-https".into()).spawn(move || {
            runtime.block_on(async {
                let permits = Arc::new(Semaphore::new(MAX_CONNECTIONS));
                let clients = Clients::default();
                loop {
                    let permit = tokio::select! {
                        biased;
                        _ = &mut stop => break,
                        result = permits.clone().acquire_owned() => result.expect("Server semaphore stays open"),
                    };
                    let accepted = tokio::select! {
                        biased;
                        _ = &mut stop => break,
                        result = listener.accept() => result,
                    };
                    let Ok((socket, peer)) = accepted else {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        continue;
                    };
                    let Some(slot) = clients.enter(peer.ip()) else {
                        continue;
                    };
                    let access = thread_access.clone();
                    let commands = commands.clone();
                    tokio::spawn(async move {
                        let _permit = permit;
                        let _slot = slot;
                        let _ = tokio::time::timeout(REQUEST_TIMEOUT, async move {
                            let tls = access.read().expect("Web credentials lock").tls.clone();
                            let handshake = TlsAcceptor::from(tls).accept(socket);
                            if let Ok(Ok(stream)) =
                                tokio::time::timeout(OPENING_TIMEOUT, handshake).await
                            {
                                let service = service_fn(move |request| {
                                    serve(request, address, access.clone(), commands.clone())
                                });
                                let _ = http1::Builder::new()
                                    .keep_alive(false)
                                    .timer(TokioTimer::new())
                                    .header_read_timeout(OPENING_TIMEOUT)
                                    .serve_connection(TokioIo::new(stream), service)
                                    .await;
                            }
                        }).await;
                    });
                }
            });
        })?;
        Ok(Self {
            address,
            access,
            shutdown: Some(shutdown),
            thread: Some(thread),
        })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.shutdown.take().expect("Web shutdown sender").send(());
        let _ = self.thread.take().expect("Web server thread").join();
    }
}

async fn serve(
    request: Request<Incoming>,
    address: SocketAddr,
    access: SharedAccess,
    commands: Sender<Command>,
) -> Result<Response<Full<Bytes>>, Infallible> {
    let hostname = if address.port() == 443 {
        match address.ip() {
            IpAddr::V4(ip) => ip.to_string(),
            IpAddr::V6(ip) => format!("[{ip}]"),
        }
    } else {
        address.to_string()
    };
    let origin = format!("https://{hostname}");
    let headers = request.headers();
    let read = |name| headers.get(name).and_then(|value| value.to_str().ok());
    if read(header::HOST) != Some(hostname.as_str()) || request.uri().authority().is_some() {
        return Ok(response(
            StatusCode::BAD_REQUEST,
            "Use the configured Fero address".into(),
        ));
    }
    let presented = read(header::AUTHORIZATION)
        .and_then(|value| value.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("basic"))
        .and_then(|(_, value)| general_purpose::STANDARD.decode(value).ok())
        .map(|value| hash(&value));
    let authorized = || {
        presented.is_some_and(|digest| {
            let access = access.read().expect("Web credentials lock");
            digest.ct_eq(&access.credentials).into()
        })
    };
    if !authorized() {
        let mut reply = response(
            StatusCode::UNAUTHORIZED,
            "Enter your Fero credentials".into(),
        );
        reply.headers_mut().insert(
            header::WWW_AUTHENTICATE,
            r#"Basic realm="Fero""#.parse().unwrap(),
        );
        return Ok(reply);
    }

    let path = request.uri().path().to_owned();
    if request.method() == Method::GET && path == "/upload.js" {
        let mut reply = response(StatusCode::OK, include_str!("web_upload.js").into());
        reply.headers_mut().insert(
            header::CONTENT_TYPE,
            "text/javascript; charset=utf-8".parse().unwrap(),
        );
        return Ok(reply);
    }

    let action = match *request.method() {
        Method::GET if path == "/" => WebAction::List,
        Method::POST if read(header::ORIGIN) == Some(origin.as_str()) => {
            let limit = match path.as_str() {
                "/torrent" if read(header::CONTENT_TYPE) == Some("application/x-bittorrent") => {
                    MAX_TORRENT
                }
                "/magnet" | "/pause" | "/resume"
                    if read(header::CONTENT_TYPE) == Some("application/x-www-form-urlencoded") =>
                {
                    16_384
                }
                _ => {
                    return Ok(response(
                        StatusCode::BAD_REQUEST,
                        "Invalid Fero action".into(),
                    ));
                }
            };
            let Ok(body) = Limited::new(request.into_body(), limit).collect().await else {
                return Ok(response(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "Could not read request body".into(),
                ));
            };
            let body = body.to_bytes();
            if path == "/torrent" {
                WebAction::Torrent(body.to_vec())
            } else {
                let field = |key| {
                    url::form_urlencoded::parse(&body)
                        .find(|(name, _)| name == key)
                        .map(|(_, value)| value.into_owned())
                };
                match path.as_str() {
                    "/magnet" => WebAction::Magnet(field("magnet").unwrap_or_default()),
                    _ => {
                        let Some(id) = field("id").and_then(|id| id.parse().ok()) else {
                            return Ok(response(
                                StatusCode::BAD_REQUEST,
                                "Invalid transfer ID".into(),
                            ));
                        };
                        WebAction::Pause(id, path == "/pause")
                    }
                }
            }
        }
        Method::POST => {
            return Ok(response(
                StatusCode::FORBIDDEN,
                "Open Fero before sending a command".into(),
            ));
        }
        _ => return Ok(response(StatusCode::NOT_FOUND, "Page not found".into())),
    };
    if !authorized() {
        return Ok(response(
            StatusCode::UNAUTHORIZED,
            "Fero credentials changed".into(),
        ));
    }
    let listing = matches!(action, WebAction::List);
    let (reply, received) = oneshot::channel();
    let result = async {
        commands.send(Command::WebAction(action, reply)).ok()?;
        received.await.ok()
    }
    .await;
    Ok(match result {
        Some(Ok((rows, preferences))) if listing => {
            response(StatusCode::OK, page(rows, &preferences, &hostname))
        }
        Some(Ok(_)) => {
            let mut reply = response(StatusCode::SEE_OTHER, String::new());
            reply
                .headers_mut()
                .insert(header::LOCATION, "/".parse().unwrap());
            reply
        }
        Some(Err(error)) => response(
            StatusCode::BAD_REQUEST,
            format!(
                "<!doctype html><meta name=viewport content='width=device-width, initial-scale=1'><p>{}</p><a href='/'>Back to Fero</a>",
                escape(&error)
            ),
        ),
        None => response(
            StatusCode::SERVICE_UNAVAILABLE,
            "Fero is unavailable".into(),
        ),
    })
}

fn response(status: StatusCode, body: String) -> Response<Full<Bytes>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .header("Referrer-Policy", "same-origin")
        .header(
            "Content-Security-Policy",
            "default-src 'none'; script-src 'self'; connect-src 'self'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'",
        )
        .body(Full::new(Bytes::from(body)))
        .expect("Static HTTP headers")
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn page(
    rows: Vec<Transfer>,
    preferences: &crate::preferences::Preferences,
    hostname: &str,
) -> String {
    use crate::about;
    use crate::desktop::{quantity, rate, row_rate, traffic_rates};
    use std::fmt::Write;
    let palette = match preferences.accent {
        Accent::Signal => "signal",
        Accent::Tide => "tide",
        Accent::Flare => "flare",
        Accent::Iris => "iris",
    };
    let [download, upload] = traffic_rates(&rows);
    let mut page = include_str!("web_page.html")
        .replace("FERO_PALETTE", palette)
        .replace(
            "FERO_MOTION",
            if preferences.reduce_motion {
                "reduced"
            } else {
                "auto"
            },
        )
        .replace("<!-- FERO_BRAND -->", BRAND_SVG)
        .replace("<!-- FERO_DOWNLOAD_RATE -->", &rate(download))
        .replace("<!-- FERO_UPLOAD_RATE -->", &rate(upload))
        .replace("<!-- FERO_ADDRESS -->", &escape(hostname));
    let folder = preferences.download_folder();
    let home = dirs::home_dir();
    let folder = folder.as_deref().map(|folder| {
        if let Some(relative) = home
            .as_ref()
            .and_then(|home| folder.strip_prefix(home).ok())
        {
            format!("~/{}", relative.display())
        } else {
            folder.display().to_string()
        }
    });
    let behavior = if preferences.start_paused {
        "starts paused"
    } else {
        "starts automatically"
    };
    let hint = folder.map_or_else(
        || "Set a default save folder in Fero to add transfers.".into(),
        |folder| format!("Saves to {folder} · {behavior}"),
    );
    let (panel, remainder) = page
        .split_once("<!-- FERO_DEFAULTS -->")
        .expect("LAN page defaults marker");
    page = format!("{panel}{}{remainder}", escape(&hint));
    let total = rows.len();
    let active = rows
        .iter()
        .filter(|row| matches!(row.state.as_str(), "Downloading" | "Seeding"))
        .count();
    let _ = write!(
        page,
        "<section aria-labelledby='transfer-heading'><h2 id='transfer-heading' class='eyebrow'><span class='sr-only'>Transfers · </span>{active} active of {total}</h2>"
    );
    if total == 0 {
        page.push_str("<p>No transfers yet.</p>");
    }
    for row in rows {
        let progress = if row.progress.is_finite() {
            (row.progress * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        let (action, label, pending, symbol) = if row.paused {
            (
                "resume",
                "Resume",
                "Resuming…",
                include_str!("../design/icons/play.svg"),
            )
        } else {
            (
                "pause",
                "Pause",
                "Pausing…",
                include_str!("../design/icons/pause.svg"),
            )
        };
        let state = match row.state.as_str() {
            "Downloading" => "downloading",
            "Seeding" => "seeding",
            _ => "",
        };
        let metadata = match row.state.as_str() {
            "Downloading" if row.download_rate > 0 => {
                let eta = row_rate(&row)
                    .1
                    .map(|eta| format!(" · {eta}"))
                    .unwrap_or_default();
                format!("{}{eta}", rate(row.download_rate.into()))
            }
            "Seeding" if row.upload_rate > 0 => format!("↑ {}", rate(row.upload_rate.into())),
            "Seeding" => String::new(),
            _ if row.wanted > 0 => format!(
                "{} of {}",
                quantity(row.wanted.saturating_sub(row.remaining)),
                quantity(row.wanted)
            ),
            _ => String::new(),
        };
        let _ = write!(
            page,
            "<article class='{state}'><div><h3>{name}</h3>\
             <progress aria-label='Progress for {name}' max='100' value='{progress:.1}'></progress>\
             <p class='transfer-meta'><strong>{}</strong> <span>{}</span></p>\
             <p class='transfer-swarm'><span>Seeds {}</span><span>Peers {} of {}</span></p></div>\
             <form action='/{action}' method='post'><input type='hidden' name='id' value='{}'>\
             <button class='transfer-action' data-pending='{pending}' aria-label='{label} {name}' title='{label}'>\
             <span aria-hidden='true'>{symbol}</span></button></form></article>",
            escape(&row.state),
            escape(&metadata),
            row.seeds,
            row.peers,
            row.known_peers,
            row.id,
            name = escape(&row.name),
        );
    }
    let _ = write!(
        page,
        "</section><footer><h2 class='eyebrow'>About Fero</h2><p>{} Version {}.</p><details><summary>Credits and license notices</summary><p>{}</p><p>{} <a href='{}' rel='noreferrer'>Solar Icons source</a> · <a href='{}' rel='noreferrer'>CC BY 4.0 license</a></p>",
        escape(about::NAME_ORIGIN),
        about::VERSION,
        escape(about::CORE_CREDIT),
        escape(about::SOLAR_CREDIT),
        about::SOLAR_SOURCE,
        about::SOLAR_LICENSE,
    );
    for &(name, text) in about::NOTICES {
        let _ = write!(
            page,
            "<details><summary>{}</summary><pre>{}</pre></details>",
            escape(name),
            escape(text),
        );
    }
    page.push_str("</details></footer></main></body></html>");
    page
}

#[cfg(test)]
#[test]
fn lan_requests_without_the_password_host_and_origin_are_rejected() -> Result<()> {
    use std::io::{Read as _, Write as _};

    // Authorization does not depend on TLS, so the requests travel over plain TCP.
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    let tls =
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_cert_resolver(Arc::new(rustls::server::ResolvesServerCertUsingSni::new()));
    let access: SharedAccess = Arc::new(RwLock::new(Access {
        tls: Arc::new(tls),
        credentials: hash(b"fero:correct"),
    }));
    let (commands, received) = std::sync::mpsc::channel();
    let server = thread::spawn(move || -> Result<()> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async {
            listener.set_nonblocking(true)?;
            let listener = tokio::net::TcpListener::from_std(listener)?;
            for _ in 0..7 {
                let (socket, _) = listener.accept().await?;
                let (access, commands) = (access.clone(), commands.clone());
                let service = service_fn(move |request| {
                    serve(request, address, access.clone(), commands.clone())
                });
                let _ = http1::Builder::new()
                    .keep_alive(false)
                    .serve_connection(TokioIo::new(socket), service)
                    .await;
            }
            Ok(())
        })
    });
    let basic = |text: &str| {
        format!(
            "Authorization: Basic {}\r\n",
            general_purpose::STANDARD.encode(text)
        )
    };
    let good = basic("fero:correct");
    let host = format!("Host: {address}\r\n");
    let form = "Content-Type: application/x-www-form-urlencoded\r\nContent-Length: 0\r\n";
    for (line, headers, status) in [
        ("GET /", host.clone(), "401"),
        ("GET /", format!("{host}{}", basic("fero:wrong")), "401"),
        ("POST /pause", format!("{host}{form}"), "401"),
        ("GET /", format!("Host: attacker.example\r\n{good}"), "400"),
        ("POST /pause", format!("{host}{good}{form}"), "403"),
        (
            "POST /pause",
            format!("{host}{good}{form}Origin: https://attacker.example\r\n"),
            "403",
        ),
        ("GET /upload.js", format!("{host}{good}"), "200"),
    ] {
        let mut stream = std::net::TcpStream::connect(address)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        write!(stream, "{line} HTTP/1.1\r\n{headers}\r\n")?;
        let mut reply = String::new();
        stream.read_to_string(&mut reply)?;
        assert!(
            reply.starts_with(&format!("HTTP/1.1 {status}")),
            "{line} {headers}: {reply}"
        );
    }
    server.join().expect("Test server")?;
    assert!(
        received.try_recv().is_err(),
        "A rejected request ran a command"
    );
    Ok(())
}

#[cfg(test)]
#[test]
fn one_address_cannot_take_every_lan_connection() {
    let clients = Clients::default();
    let address = IpAddr::from([192, 168, 1, 20]);
    let mut slots: Vec<_> = (0..MAX_CONNECTIONS_PER_ADDRESS)
        .map(|_| clients.enter(address).expect("Free slot"))
        .collect();
    assert!(clients.enter(address).is_none());
    assert!(clients.enter(IpAddr::from([192, 168, 1, 21])).is_some());
    slots.pop();
    assert!(clients.enter(address).is_some());
}

#[cfg(test)]
#[test]
fn lan_page_includes_about_and_license_notices() {
    let html = page(
        Vec::new(),
        &crate::preferences::Preferences::default(),
        "127.0.0.1:8443",
    );
    assert!(html.contains("<h2 class='eyebrow'>About Fero</h2>"));
    assert!(html.contains(&format!("Version {}", crate::about::VERSION)));
    assert!(html.contains("Solar Icons by 480 Design"));
    for &(name, text) in crate::about::NOTICES {
        assert!(html.contains(&format!(
            "<summary>{}</summary><pre>{}</pre>",
            escape(name),
            escape(text)
        )));
    }
}

#[cfg(test)]
#[test]
fn lan_page_renders_library_rates_and_connected_swarm_counts() {
    let row = |id, download_rate, upload_rate, seeds, peers, known_peers| Transfer {
        id,
        name: format!("Fixture {id}"),
        progress: 0.5,
        download_rate,
        upload_rate,
        size: 8192,
        wanted: 8192,
        remaining: 4096,
        peers,
        known_peers,
        seeds,
        destination: String::new(),
        state: "Downloading".into(),
        error: String::new(),
        paused: false,
        finished: false,
        has_metadata: true,
        downloaded: 4096,
        uploaded: 0,
        row_pieces: Vec::new(),
    };
    let html = page(
        vec![row(1, 1024, 1024, 2, 3, 9), row(2, 2048, 3072, 1, 1, 4)],
        &crate::preferences::Preferences::default(),
        "127.0.0.1:8443",
    );
    assert!(html.contains("↓ </span>3.0 KiB/s"));
    assert!(html.contains("↑ </span>4.0 KiB/s"));
    assert!(html.contains("<span>Seeds 2</span><span>Peers 3 of 9</span>"));
    assert!(html.contains("<span>Seeds 1</span><span>Peers 1 of 4</span>"));
    assert!(html.contains("href=\"/\">Refresh</a>"));
}

#[cfg(test)]
#[test]
fn disabled_lan_access_keeps_legacy_settings_and_credentials_on_disk() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let database = temp.path().join("web.sqlite3");
    let db = Connection::open(&database)?;
    let credentials = [7_u8; 32];
    db.execute_batch(
        "CREATE TABLE web_access (id INTEGER PRIMARY KEY, address TEXT NOT NULL,
         certificate TEXT NOT NULL, private_key TEXT NOT NULL, credentials BLOB NOT NULL);",
    )?;
    db.execute(
        "INSERT INTO web_access VALUES (1, '127.0.0.1:8443', 'certificate.pem', 'key.pem', ?1)",
        [&credentials],
    )?;
    let (commands, _) = std::sync::mpsc::channel();
    let mut web = WebControl::default();
    // The missing certificate prevents a listener from starting, even though the saved intent is on.
    assert!(web.load(&db, &commands).is_err());
    assert!(web.view().0.unwrap().enabled);
    web.set_enabled(&db, &commands, false)?;
    drop(db);

    let db = Connection::open(&database)?;
    let mut web = WebControl::default();
    web.load(&db, &commands)?;
    let (settings, running) = web.view();
    let settings = settings.unwrap();
    assert!(!running && !settings.enabled);
    assert_eq!(settings.address.to_string(), "127.0.0.1:8443");
    assert_eq!(settings.certificate, PathBuf::from("certificate.pem"));
    assert_eq!(settings.private_key, PathBuf::from("key.pem"));
    assert!(!web.retry_pending(&db, &commands));
    let saved: [u8; 32] =
        db.query_row("SELECT credentials FROM web_access", [], |row| row.get(0))?;
    assert_eq!(saved, credentials);
    Ok(())
}
