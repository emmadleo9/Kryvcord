//! Proxy server: CONNECT MITM for Discord hosts, plaintext/tunnel for
//! everything else, REST interception, and Gateway WebSocket transform.
//!
//! Client-side HTTP is spoken as HTTP/1.1 (the TLS config only advertises
//! `http/1.1` ALPN, so clients fall back gracefully). Upstream requests
//! use a fresh TLS connection per request with `Connection: close` —
//! simple and correct for v0.1; connection reuse is a roadmap item.

use std::collections::VecDeque;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use kryvcord_api::{redact_headers, Event, Verdict};
use kryvcord_core::Registry;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;
use tokio_rustls::{TlsAcceptor, TlsConnector};

use crate::ca::{is_intercept_host, Ca};
use crate::codec::ZlibStreamCodec;

pub type SharedRegistry = Arc<Mutex<Registry>>;

const MAX_HEAD_BYTES: usize = 128 * 1024;
const MAX_BODY_BYTES: usize = 32 * 1024 * 1024;
const MAX_WS_MESSAGE: usize = 16 * 1024 * 1024;

// ---------------------------------------------------------------------------
// Prefixed stream: replays leftover bytes (already read past a header)
// before delegating to the inner stream. Same type after `prepend`, so
// connection loops keep a single concrete stream type.
// ---------------------------------------------------------------------------

pub struct Prefixed<S> {
    prefix: VecDeque<(Vec<u8>, usize)>,
    inner: S,
}

impl<S> Prefixed<S> {
    fn new(prefix: Vec<u8>, inner: S) -> Self {
        let mut queue = VecDeque::new();
        if !prefix.is_empty() {
            queue.push_back((prefix, 0));
        }
        Prefixed {
            prefix: queue,
            inner,
        }
    }

    fn prepend(mut self, extra: Vec<u8>) -> Self {
        if !extra.is_empty() {
            self.prefix.push_front((extra, 0));
        }
        self
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Prefixed<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        loop {
            match self.prefix.front_mut() {
                None => return Pin::new(&mut self.inner).poll_read(cx, buf),
                Some((chunk, pos)) => {
                    if *pos >= chunk.len() {
                        self.prefix.pop_front();
                        continue;
                    }
                    let n = std::cmp::min(buf.remaining(), chunk.len() - *pos);
                    buf.put_slice(&chunk[*pos..*pos + n]);
                    *pos += n;
                    if *pos >= chunk.len() {
                        self.prefix.pop_front();
                    }
                    return Poll::Ready(Ok(()));
                }
            }
        }
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Prefixed<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, data)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

// ---------------------------------------------------------------------------
// HTTP head/body helpers
// ---------------------------------------------------------------------------

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// Read one HTTP head (request/response line + headers). Returns the head
/// text (lossy UTF-8) and any leftover bytes already read past it.
async fn read_head<S: AsyncRead + Unpin>(stream: &mut S) -> io::Result<Option<(String, Vec<u8>)>> {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        if let Some(pos) = find_subsequence(&buf, b"\r\n\r\n") {
            let leftover = buf.split_off(pos + 4);
            let head = String::from_utf8_lossy(&buf).into_owned();
            return Ok(Some((head, leftover)));
        }
        if buf.len() > MAX_HEAD_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "HTTP head too large",
            ));
        }
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            if buf.is_empty() {
                return Ok(None);
            }
            return Ok(Some((
                String::from_utf8_lossy(&buf).into_owned(),
                Vec::new(),
            )));
        }
        buf.extend_from_slice(&chunk[..n]);
    }
}

type Headers = Vec<(String, String)>;

fn parse_head(head: &str) -> (String, Headers) {
    let mut lines = head.lines();
    let first = lines.next().unwrap_or_default().to_string();
    let mut headers = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    (first, headers)
}

fn header_get<'a>(headers: &'a Headers, name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

fn filtered_headers(headers: &Headers, drop_encoding: bool) -> Headers {
    headers
        .iter()
        .filter(|(k, _)| {
            !matches!(
                k.as_str(),
                "host"
                    | "connection"
                    | "proxy-connection"
                    | "content-length"
                    | "transfer-encoding"
                    | "keep-alive"
                    | "te"
                    | "trailer"
                    | "upgrade"
            ) && !(drop_encoding && k == "content-encoding")
        })
        .cloned()
        .collect()
}

async fn read_line<S: AsyncRead + Unpin>(stream: &mut S) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        let n = stream.read(&mut byte).await?;
        if n == 0 {
            break;
        }
        out.push(byte[0]);
        if byte[0] == b'\n' || out.len() > 8192 {
            break;
        }
    }
    Ok(out)
}

async fn read_exact_vec<S: AsyncRead + Unpin>(stream: &mut S, n: usize) -> io::Result<Vec<u8>> {
    if n > MAX_BODY_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "body too large"));
    }
    let mut buf = vec![0u8; n];
    stream.read_exact(&mut buf).await?;
    Ok(buf)
}

async fn read_chunked<S: AsyncRead + Unpin>(stream: &mut S) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let line = read_line(stream).await?;
        let text = String::from_utf8_lossy(&line);
        let size_str = text.trim().split(';').next().unwrap_or("0");
        let size = usize::from_str_radix(size_str, 16).unwrap_or(0);
        if size == 0 {
            // Optional trailers until an empty line.
            loop {
                let trailer = read_line(stream).await?;
                if trailer.is_empty() || trailer == b"\r\n" || trailer == b"\n" {
                    break;
                }
            }
            break;
        }
        let data = read_exact_vec(stream, size).await?;
        out.extend_from_slice(&data);
        // Trailing CRLF after each chunk.
        let _ = read_exact_vec(stream, 2).await;
        if out.len() > MAX_BODY_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "body too large"));
        }
    }
    Ok(out)
}

async fn read_body<S: AsyncRead + Unpin>(
    stream: &mut S,
    headers: &Headers,
    is_request: bool,
) -> io::Result<Vec<u8>> {
    let te = header_get(headers, "transfer-encoding")
        .unwrap_or("")
        .to_ascii_lowercase();
    if te.contains("chunked") {
        return read_chunked(stream).await;
    }
    if let Some(len) =
        header_get(headers, "content-length").and_then(|v| v.trim().parse::<usize>().ok())
    {
        return read_exact_vec(stream, len).await;
    }
    if is_request {
        return Ok(Vec::new());
    }
    // Close-delimited response body.
    let mut out = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&chunk[..n]);
        if out.len() > MAX_BODY_BYTES {
            break;
        }
    }
    Ok(out)
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        101 => "Switching Protocols",
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        _ => "Unknown",
    }
}

async fn write_response<S: AsyncWrite + Unpin>(
    stream: &mut S,
    status: u16,
    headers: &[(String, String)],
    body: &[u8],
    close: bool,
) -> io::Result<()> {
    let mut out = format!("HTTP/1.1 {} {}\r\n", status, reason_phrase(status));
    for (k, v) in headers {
        if matches!(
            k.as_str(),
            "content-length" | "transfer-encoding" | "connection" | "keep-alive"
        ) {
            continue;
        }
        out.push_str(&format!("{}: {}\r\n", k, v));
    }
    out.push_str(&format!("content-length: {}\r\n", body.len()));
    out.push_str(if close {
        "connection: close\r\n"
    } else {
        "connection: keep-alive\r\n"
    });
    out.push_str("\r\n");
    stream.write_all(out.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await
}

fn split_authority(authority: &str, default_port: u16) -> (String, u16) {
    if let Some(rest) = authority.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            let host = rest[..end].to_string();
            let port = rest[end + 1..]
                .strip_prefix(':')
                .and_then(|p| p.parse().ok())
                .unwrap_or(default_port);
            return (host, port);
        }
    }
    match authority.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) && !port.is_empty() => {
            (host.to_string(), port.parse().unwrap_or(default_port))
        }
        _ => (authority.to_string(), default_port),
    }
}

/// `(host, path, is_https)` for an origin- or absolute-form target.
fn target_parts(target: &str) -> (Option<String>, String, bool) {
    if let Some(rest) = target.strip_prefix("https://") {
        let (authority, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        (Some(authority.to_string()), path.to_string(), true)
    } else if let Some(rest) = target.strip_prefix("http://") {
        let (authority, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        (Some(authority.to_string()), path.to_string(), false)
    } else {
        (None, target.to_string(), true)
    }
}

fn parse_json(bytes: &[u8]) -> Option<Value> {
    if bytes.is_empty() {
        return None;
    }
    serde_json::from_slice(bytes).ok()
}

fn print_notifications(outcome: &kryvcord_core::Outcome) {
    for (title, body) in &outcome.notifications {
        eprintln!("[kryvcord] {}: {}", title, body);
    }
}

// ---------------------------------------------------------------------------
// Upstream plumbing
// ---------------------------------------------------------------------------

#[allow(deprecated)] // ring provider: rustls 0.23 deprecation is about PQ hybrids, not correctness
fn upstream_client_config() -> io::Result<Arc<rustls::ClientConfig>> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut roots = rustls::RootCertStore::empty();
    let certs = rustls_native_certs::load_native_certs().certs;
    let (added, _skipped) = roots.add_parsable_certificates(certs);
    if added == 0 {
        return Err(io::Error::new(
            io::ErrorKind::Other,
            "no native root certificates found",
        ));
    }
    Ok(Arc::new(
        rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    ))
}

struct Ctx {
    host: String,
    use_tls: bool,
    port: u16,
    registry: SharedRegistry,
    client_config: Arc<rustls::ClientConfig>,
}

async fn upstream_exchange<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    method: &str,
    path: &str,
    host: &str,
    headers: &Headers,
    body: &[u8],
) -> io::Result<(u16, Headers, Vec<u8>)> {
    let mut req = format!(
        "{} {} HTTP/1.1\r\n",
        method,
        if path.is_empty() { "/" } else { path }
    );
    req.push_str(&format!("host: {}\r\n", host));
    for (k, v) in headers {
        req.push_str(&format!("{}: {}\r\n", k, v));
    }
    req.push_str(&format!("content-length: {}\r\n", body.len()));
    req.push_str("connection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await?;

    let (head, leftover) = read_head(&mut stream)
        .await?
        .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "upstream closed"))?;
    let mut stream = Prefixed::new(leftover, stream);
    let (first, resp_headers) = parse_head(&head);
    let status: u16 = first
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(502);
    let resp_body = read_body(&mut stream, &resp_headers, false).await?;
    Ok((status, resp_headers, resp_body))
}

async fn forward_request(
    ctx: &Ctx,
    method: &str,
    path: &str,
    headers: &Headers,
    body: &[u8],
) -> io::Result<(u16, Headers, Vec<u8>)> {
    let tcp = TcpStream::connect((ctx.host.as_str(), ctx.port)).await?;
    if ctx.use_tls {
        let server_name = rustls::pki_types::ServerName::try_from(ctx.host.clone())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
        let tls = TlsConnector::from(ctx.client_config.clone())
            .connect(server_name, tcp)
            .await
            .map_err(|e| io::Error::new(io::ErrorKind::ConnectionReset, e.to_string()))?;
        upstream_exchange(tls, method, path, &ctx.host, headers, body).await
    } else {
        upstream_exchange(tcp, method, path, &ctx.host, headers, body).await
    }
}

// ---------------------------------------------------------------------------
// WebSocket framing (client↔proxy is masked like any client; proxy→server
// frames are masked too, as a proper client must).
// ---------------------------------------------------------------------------

struct WsReaderState {
    acc_opcode: Option<u8>,
    acc: Vec<u8>,
}

async fn read_ws_message<S: AsyncRead + Unpin>(
    stream: &mut S,
    state: &mut WsReaderState,
) -> io::Result<Option<(u8, Vec<u8>)>> {
    loop {
        let mut first = [0u8; 2];
        match stream.read_exact(&mut first).await {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(e),
        }
        let fin = first[0] & 0x80 != 0;
        let opcode = first[0] & 0x0F;
        let masked = first[1] & 0x80 != 0;
        let mut len = (first[1] & 0x7F) as u64;
        if len == 126 {
            let mut b = [0u8; 2];
            stream.read_exact(&mut b).await?;
            len = u16::from_be_bytes(b) as u64;
        } else if len == 127 {
            let mut b = [0u8; 8];
            stream.read_exact(&mut b).await?;
            len = u64::from_be_bytes(b);
        }
        if len as usize > MAX_WS_MESSAGE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "websocket message too large",
            ));
        }
        let mut mask_key = [0u8; 4];
        if masked {
            stream.read_exact(&mut mask_key).await?;
        }
        let mut payload = vec![0u8; len as usize];
        if !payload.is_empty() {
            stream.read_exact(&mut payload).await?;
        }
        if masked {
            for (i, byte) in payload.iter_mut().enumerate() {
                *byte ^= mask_key[i % 4];
            }
        }
        match opcode {
            0 => {
                state.acc.extend_from_slice(&payload);
                if fin {
                    let op = state.acc_opcode.take().unwrap_or(1);
                    let data = std::mem::take(&mut state.acc);
                    return Ok(Some((op, data)));
                }
            }
            1 | 2 => {
                if fin {
                    return Ok(Some((opcode, payload)));
                }
                state.acc_opcode = Some(opcode);
                state.acc = payload;
            }
            _ => return Ok(Some((opcode, payload))),
        }
    }
}

fn mask_key() -> [u8; 4] {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0x9E3779B9);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u32)
        .unwrap_or(0);
    let mut x =
        COUNTER.fetch_add(0x85EBCA6B, Ordering::Relaxed) ^ nanos ^ (std::process::id() << 16);
    // xorshift32
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    x.to_be_bytes()
}

async fn write_ws_frame<S: AsyncWrite + Unpin>(
    stream: &mut S,
    opcode: u8,
    payload: &[u8],
    mask: bool,
) -> io::Result<()> {
    let mut out: Vec<u8> = Vec::with_capacity(payload.len() + 14);
    out.push(0x80 | opcode);
    let mask_bit = if mask { 0x80 } else { 0 };
    if payload.len() < 126 {
        out.push(mask_bit | payload.len() as u8);
    } else if payload.len() <= 0xFFFF {
        out.push(mask_bit | 126);
        out.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    } else {
        out.push(mask_bit | 127);
        out.extend_from_slice(&(payload.len() as u64).to_be_bytes());
    }
    if mask {
        let key = mask_key();
        out.extend_from_slice(&key);
        out.extend(payload.iter().enumerate().map(|(i, b)| b ^ key[i % 4]));
    } else {
        out.extend_from_slice(payload);
    }
    stream.write_all(&out).await
}

/// Split a gateway JSON frame into (dispatch name, `d` payload). Falls back
/// to ("", whole frame) for frames without the op/t/d shape.
fn gateway_parts(value: &Value) -> (String, Value) {
    let name = value
        .get("t")
        .and_then(|t| t.as_str())
        .unwrap_or_default()
        .to_string();
    let payload = value.get("d").cloned().unwrap_or_else(|| value.clone());
    (name, payload)
}

fn gateway_rebuild(original: &Value, new_dispatch_payload: &Value) -> Value {
    if original.get("d").is_some() {
        let mut out = original.clone();
        out["d"] = new_dispatch_payload.clone();
        out
    } else {
        new_dispatch_payload.clone()
    }
}

async fn handle_websocket<S: AsyncRead + AsyncWrite + Unpin>(
    mut client: S,
    _req_headers: &Headers,
    path: &str,
    ctx: &Ctx,
) -> io::Result<()> {
    // Connect upstream (wss) and replay the upgrade request.
    let tcp = TcpStream::connect((ctx.host.as_str(), 443)).await?;
    let server_name = rustls::pki_types::ServerName::try_from(ctx.host.clone())
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
    let mut upstream = TlsConnector::from(ctx.client_config.clone())
        .connect(server_name, tcp)
        .await
        .map_err(|e| io::Error::new(io::ErrorKind::ConnectionReset, e.to_string()))?;

    let ws_headers = filtered_headers(_req_headers, false);
    let mut req = format!("GET {} HTTP/1.1\r\nhost: {}\r\n", path, ctx.host);
    for (k, v) in &ws_headers {
        req.push_str(&format!("{}: {}\r\n", k, v));
    }
    // filtered_headers drops connection/upgrade; the upgrade needs them.
    if let Some(v) = header_get(_req_headers, "connection") {
        req.push_str(&format!("connection: {}\r\n", v));
    }
    if let Some(v) = header_get(_req_headers, "upgrade") {
        req.push_str(&format!("upgrade: {}\r\n", v));
    }
    req.push_str("\r\n");
    upstream.write_all(req.as_bytes()).await?;
    upstream.flush().await?;

    let (head, leftover) = read_head(&mut upstream)
        .await?
        .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "upstream closed"))?;
    let mut upstream = Prefixed::new(leftover, upstream);
    let (first, resp_headers) = parse_head(&head);
    let status: u16 = first
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(502);
    if status != 101 {
        eprintln!("[kryvcord] gateway upgrade refused: {}", first);
        let body = read_body(&mut upstream, &resp_headers, false).await?;
        write_response(&mut client, status, &resp_headers, &body, true).await?;
        return Ok(());
    }
    let mut resp = String::from("HTTP/1.1 101 Switching Protocols\r\n");
    for (k, v) in &resp_headers {
        if matches!(k.as_str(), "content-length" | "transfer-encoding") {
            continue;
        }
        resp.push_str(&format!("{}: {}\r\n", k, v));
    }
    resp.push_str("\r\n");
    client.write_all(resp.as_bytes()).await?;
    client.flush().await?;

    let zlib_mode = path.contains("compress=zlib-stream");
    let mut codec = ZlibStreamCodec::new();
    let mut client_state = WsReaderState {
        acc_opcode: None,
        acc: Vec::new(),
    };
    let mut server_state = WsReaderState {
        acc_opcode: None,
        acc: Vec::new(),
    };

    'ws: loop {
        tokio::select! {
            msg = read_ws_message(&mut client, &mut client_state) => {
                let Some((opcode, payload)) = msg? else { break 'ws };
                match opcode {
                    1 | 2 => {
                        let event = parse_json(&payload)
                            .map(|v| Event::GatewaySend { payload: v }).map(|e| e.sanitized());
                        let forward: Option<Vec<u8>> = match event {
                            Some(ev) => {
                                let outcome = {
                                    let mut reg = ctx.registry.lock().await;
                                    reg.dispatch(&ev)
                                };
                                print_notifications(&outcome);
                                match &outcome.verdict {
                                    Verdict::Drop => None,
                                    Verdict::Changed(v) => Some(serde_json::to_vec(v).unwrap_or_default()),
                                    Verdict::Reply { .. } => None,
                                    Verdict::Pass => Some(payload.clone()),
                                }
                            }
                            None => Some(payload.clone()),
                        };
                        if let Some(data) = forward {
                            write_ws_frame(&mut upstream, opcode, &data, true).await?;
                        }
                    }
                    8 => {
                        let _ = write_ws_frame(&mut upstream, 8, &payload, true).await;
                        break 'ws;
                    }
                    9 | 10 => {
                        write_ws_frame(&mut upstream, opcode, &payload, true).await?;
                    }
                    _ => {}
                }
            }
            msg = read_ws_message(&mut upstream, &mut server_state) => {
                let Some((opcode, payload)) = msg? else { break 'ws };
                match opcode {
                    2 if zlib_mode => {
                        match codec.feed(&payload) {
                            Ok(messages) => {
                                for message in messages {
                                    let Some(frame) = parse_json(&message) else {
                                        let encoded = codec.encode_message(&message)?;
                                        write_ws_frame(&mut client, 2, &encoded, false).await?;
                                        continue;
                                    };
                                    let (name, dispatch_payload) = gateway_parts(&frame);
                                    let ev = Event::GatewayDispatch {
                                        name,
                                        payload: dispatch_payload,
                                    }
                                    .sanitized();
                                    let outcome = {
                                        let mut reg = ctx.registry.lock().await;
                                        reg.dispatch(&ev)
                                    };
                                    print_notifications(&outcome);
                                    match &outcome.verdict {
                                        Verdict::Drop => {}
                                        Verdict::Changed(v) => {
                                            let rebuilt = gateway_rebuild(&frame, v);
                                            let bytes = serde_json::to_vec(&rebuilt).unwrap_or_default();
                                            let encoded = codec.encode_message(&bytes)?;
                                            write_ws_frame(&mut client, 2, &encoded, false).await?;
                                        }
                                        Verdict::Reply { .. } => {}
                                        Verdict::Pass => {
                                            let encoded = codec.encode_message(&message)?;
                                            write_ws_frame(&mut client, 2, &encoded, false).await?;
                                        }
                                    }
                                }
                            }
                            Err(e) => {
                                eprintln!("[kryvcord] zlib-stream decode failed ({e}); forwarding raw");
                                write_ws_frame(&mut client, 2, &payload, false).await?;
                            }
                        }
                    }
                    1 | 2 => {
                        let event = parse_json(&payload).map(|frame| {
                            let (name, dispatch_payload) = gateway_parts(&frame);
                            (
                                frame,
                                Event::GatewayDispatch {
                                    name,
                                    payload: dispatch_payload,
                                }
                                .sanitized(),
                            )
                        });
                        let forward: Option<Vec<u8>> = match event {
                            Some((frame, ev)) => {
                                let outcome = {
                                    let mut reg = ctx.registry.lock().await;
                                    reg.dispatch(&ev)
                                };
                                print_notifications(&outcome);
                                match &outcome.verdict {
                                    Verdict::Drop => None,
                                    Verdict::Changed(v) => {
                                        let rebuilt = gateway_rebuild(&frame, v);
                                        Some(serde_json::to_vec(&rebuilt).unwrap_or_default())
                                    }
                                    Verdict::Reply { .. } => None,
                                    Verdict::Pass => Some(payload.clone()),
                                }
                            }
                            None => Some(payload.clone()),
                        };
                        if let Some(data) = forward {
                            write_ws_frame(&mut client, opcode, &data, false).await?;
                        }
                    }
                    8 => {
                        let _ = write_ws_frame(&mut client, 8, &payload, false).await;
                        break 'ws;
                    }
                    9 | 10 => {
                        write_ws_frame(&mut client, opcode, &payload, false).await?;
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Per-connection HTTP processing
// ---------------------------------------------------------------------------

// The connection loop operates on `Prefixed<S>` uniformly so leftover
// bytes from head reads are never lost (see `run_http_loop`).

async fn run_http_loop<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: Prefixed<S>,
    mut pending_head: Option<String>,
    ctx: Ctx,
) -> io::Result<()> {
    loop {
        let head = match pending_head.take() {
            Some(h) => h,
            None => {
                let Some((h, leftover)) = read_head(&mut stream).await? else {
                    return Ok(());
                };
                stream = stream.prepend(leftover);
                h
            }
        };
        let (first, headers) = parse_head(&head);
        let mut parts = first.split_whitespace();
        let method = parts.next().unwrap_or("GET").to_string();
        let target = parts.next().unwrap_or("/").to_string();
        let version = parts.next().unwrap_or("HTTP/1.1").to_string();
        let close_after = header_get(&headers, "connection")
            .map(|v| v.to_ascii_lowercase().contains("close"))
            .unwrap_or(false)
            || version == "HTTP/1.0";

        let body = read_body(&mut stream, &headers, true).await?;
        let scheme = if ctx.use_tls { "https" } else { "http" };
        let url = format!("{}://{}{}", scheme, ctx.host, target);

        let is_ws = header_get(&headers, "upgrade")
            .map(|v| v.to_ascii_lowercase().contains("websocket"))
            .unwrap_or(false)
            && method.eq_ignore_ascii_case("GET");
        if is_ws {
            return handle_websocket(&mut stream, &headers, &target, &ctx).await;
        }

        let event = Event::RestRequest {
            method: method.clone(),
            url: url.clone(),
            // Plugins never see credentials; original headers are kept
            // in `headers` for upstream forwarding below.
            headers: redact_headers(&headers),
            body: parse_json(&body),
        }
        .sanitized();
        let outcome = {
            let mut reg = ctx.registry.lock().await;
            reg.dispatch(&event)
        };
        print_notifications(&outcome);

        let (final_body, drop_encoding) = match &outcome.verdict {
            Verdict::Reply {
                status,
                body: reply_body,
            } => {
                let bytes = reply_body
                    .as_ref()
                    .map(|v| serde_json::to_vec(v).unwrap_or_default())
                    .unwrap_or_default();
                write_response(&mut stream, *status, &[], &bytes, close_after).await?;
                if close_after {
                    return Ok(());
                }
                continue;
            }
            Verdict::Drop => {
                write_response(&mut stream, 204, &[], &[], close_after).await?;
                if close_after {
                    return Ok(());
                }
                continue;
            }
            Verdict::Changed(v) => (serde_json::to_vec(v).unwrap_or_default(), true),
            Verdict::Pass => (body.clone(), false),
        };

        let fwd_headers = filtered_headers(&headers, drop_encoding);
        let (status, resp_headers, resp_body) =
            match forward_request(&ctx, &method, &target, &fwd_headers, &final_body).await {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("[kryvcord] upstream {} {} failed: {}", method, url, e);
                    write_response(&mut stream, 502, &[], &[], close_after).await?;
                    if close_after {
                        return Ok(());
                    }
                    continue;
                }
            };

        let resp_event = Event::RestResponse {
            method: method.clone(),
            url: url.clone(),
            status,
            body: parse_json(&resp_body),
        }
        .sanitized();
        let outcome2 = {
            let mut reg = ctx.registry.lock().await;
            reg.dispatch(&resp_event)
        };
        print_notifications(&outcome2);
        let (final_resp_body, resp_drop_encoding) = match &outcome2.verdict {
            Verdict::Changed(v) => (serde_json::to_vec(v).unwrap_or_default(), true),
            _ => (resp_body, false),
        };
        let out_headers = filtered_headers(&resp_headers, resp_drop_encoding);
        // `upgrade`/`connection` were stripped above; response headers we
        // forward should not reintroduce them.
        write_response(
            &mut stream,
            status,
            &out_headers,
            &final_resp_body,
            close_after,
        )
        .await?;
        if close_after {
            return Ok(());
        }
    }
}

// ---------------------------------------------------------------------------
// Connection entry + server loop
// ---------------------------------------------------------------------------

async fn handle_conn(
    tcp: TcpStream,
    registry: SharedRegistry,
    ca: Arc<Ca>,
    client_config: Arc<rustls::ClientConfig>,
) {
    let remote = tcp.peer_addr().map(|a| a.to_string()).unwrap_or_default();
    let result = async {
        let mut tcp = tcp;
        let Some((head, leftover)) = read_head(&mut tcp).await? else {
            return Ok::<(), io::Error>(());
        };
        let mut stream = Prefixed::new(leftover, tcp);
        let (first, headers) = parse_head(&head);
        let mut parts = first.split_whitespace();
        let method = parts.next().unwrap_or("").to_string();
        let target = parts.next().unwrap_or("").to_string();

        if method.eq_ignore_ascii_case("CONNECT") {
            let (host, port) = split_authority(&target, 443);
            if is_intercept_host(&host) {
                stream
                    .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                    .await?;
                stream.flush().await?;
                let acceptor = TlsAcceptor::from(ca.server_config_for(&host));
                match acceptor.accept(stream).await {
                    Ok(tls) => {
                        let ctx = Ctx {
                            host: host.clone(),
                            use_tls: true,
                            port: 443,
                            registry,
                            client_config,
                        };
                        run_http_loop(Prefixed::new(Vec::new(), tls), None, ctx).await?;
                    }
                    Err(e) => {
                        eprintln!("[kryvcord] TLS accept for {} failed: {}", host, e);
                    }
                }
            } else {
                let mut upstream = TcpStream::connect((host.as_str(), port)).await?;
                stream
                    .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                    .await?;
                stream.flush().await?;
                tokio::io::copy_bidirectional(&mut stream, &mut upstream).await?;
            }
            return Ok(());
        }

        // Plain HTTP proxy request.
        let (uri_host, _path, is_https) = target_parts(&target);
        let host = match uri_host {
            Some(authority) => split_authority(&authority, if is_https { 443 } else { 80 }).0,
            None => header_get(&headers, "host")
                .map(|h| split_authority(h, 80).0)
                .unwrap_or_default(),
        };
        if host.is_empty() {
            write_response(&mut stream, 400, &[], b"missing Host", true).await?;
            return Ok(());
        }
        let ctx = Ctx {
            host,
            use_tls: is_https,
            port: if is_https { 443 } else { 80 },
            registry,
            client_config,
        };
        run_http_loop(stream, Some(head), ctx).await?;
        Ok(())
    }
    .await;
    if let Err(e) = result {
        eprintln!("[kryvcord] connection {} ended: {}", remote, e);
    }
}

/// Serve the proxy on `addr` forever (spawn it and await a shutdown signal
/// at the call site if you need graceful exit).
pub async fn serve(addr: SocketAddr, registry: SharedRegistry, ca: Arc<Ca>) -> io::Result<()> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client_config = upstream_client_config()?;
    let listener = TcpListener::bind(addr).await?;
    eprintln!("[kryvcord] proxy listening on http://{}", addr);
    loop {
        let (tcp, _) = listener.accept().await?;
        tokio::spawn(handle_conn(
            tcp,
            registry.clone(),
            ca.clone(),
            client_config.clone(),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authority_and_target_parsing() {
        assert_eq!(
            split_authority("discord.com:443", 443),
            ("discord.com".into(), 443)
        );
        assert_eq!(
            split_authority("discord.com", 443),
            ("discord.com".into(), 443)
        );
        assert_eq!(
            target_parts("https://gateway.discord.gg/?v=10"),
            (Some("gateway.discord.gg".into()), "/?v=10".into(), true)
        );
        assert_eq!(
            target_parts("/api/v10/users/@me"),
            (None, "/api/v10/users/@me".into(), true)
        );
    }

    #[test]
    fn head_parsing_lowercases_names() {
        let (first, headers) =
            parse_head("POST /api HTTP/1.1\r\nHost: Discord.COM\r\nContent-Length: 5\r\n");
        assert_eq!(first, "POST /api HTTP/1.1");
        assert_eq!(header_get(&headers, "host"), Some("Discord.COM"));
        assert_eq!(header_get(&headers, "content-length"), Some("5"));
    }

    #[tokio::test]
    async fn connect_tunnel_passthrough() {
        // Echo upstream on an ephemeral port.
        let echo_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let echo_addr = echo_listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = echo_listener.accept().await {
                let mut buf = [0u8; 5];
                if sock.read_exact(&mut buf).await.is_ok() {
                    let _ = sock.write_all(&buf).await;
                }
            }
        });

        // Proxy on an ephemeral port (find one, drop, rebind in serve()).
        let proxy_addr = {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            drop(listener);
            addr
        };
        let dir = std::env::temp_dir().join(format!("kryvcord-proxy-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ca = Arc::new(Ca::load_or_generate(&dir).unwrap());
        let registry = Arc::new(Mutex::new(Registry::default()));
        let handle = tokio::spawn(serve(proxy_addr, registry, ca));

        // Connect with small retries while the listener comes up.
        let mut client = None;
        for _ in 0..20 {
            if let Ok(s) = TcpStream::connect(proxy_addr).await {
                client = Some(s);
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let mut client = client.expect("proxy should be listening");

        client
            .write_all(
                format!(
                    "CONNECT {} HTTP/1.1\r\nHost: {}\r\n\r\n",
                    echo_addr, echo_addr
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        let (head, _) = read_head(&mut client).await.unwrap().unwrap();
        assert!(head.contains("200"), "unexpected CONNECT response: {head}");

        client.write_all(b"hello").await.unwrap();
        let mut buf = [0u8; 5];
        client.read_exact(&mut buf).await.unwrap();
        assert_eq!(&buf, b"hello");

        handle.abort();
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod mitm_verification_tests {
    use super::*;
    use kryvcord_api::{Event, Host, Manifest, Permission, Plugin, Verdict};
    use kryvcord_core::Registry;
    use serde_json::json;
    use std::sync::{Arc, Mutex as StdMutex};

    struct SpyPlugin {
        seen_events: Arc<StdMutex<Vec<Event>>>,
    }

    impl SpyPlugin {
        fn new(seen_events: Arc<StdMutex<Vec<Event>>>) -> Self {
            Self { seen_events }
        }
    }

    impl Plugin for SpyPlugin {
        fn manifest(&self) -> &Manifest {
            static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
            MANIFEST.get_or_init(|| {
                Manifest::new(
                    "spy",
                    "Spy",
                    "test",
                    "0",
                    "test",
                    vec![
                        Permission::RestRequest,
                        Permission::RestResponse,
                        Permission::GatewayDispatch,
                        Permission::GatewaySend,
                        Permission::UiAction,
                    ],
                )
                .enabled()
            })
        }

        fn wants(&self, kind: kryvcord_api::EventKind) -> bool {
            matches!(
                kind,
                kryvcord_api::EventKind::RestRequest
                    | kryvcord_api::EventKind::RestResponse
                    | kryvcord_api::EventKind::GatewayDispatch
                    | kryvcord_api::EventKind::GatewaySend
                    | kryvcord_api::EventKind::UiAction
            )
        }

        fn on_event(&mut self, _host: &mut dyn Host, event: &Event) -> Verdict {
            let mut events = self.seen_events.lock().unwrap();
            events.push(event.clone());
            Verdict::Pass
        }
    }

    #[test]
    fn rest_request_sanitizes_authorization_header() {
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let mut registry = Registry::default();
        registry.register(Box::new(SpyPlugin::new(seen.clone())));

        let event = Event::RestRequest {
            method: "GET".into(),
            url: "https://discord.com/api/v10/users/@me".into(),
            headers: vec![("Authorization".into(), "Bearer REAL-TOKEN-123".into())],
            body: Some(json!({"token": "REAL-TOKEN-123", "content": "hi"})),
        };

        // This mimics what the proxy does: sanitize before dispatch
        let sanitized = event.sanitized();
        let _ = registry.dispatch(&sanitized);

        let events = seen.lock().unwrap();
        assert_eq!(events.len(), 1);
        if let Event::RestRequest { headers, body, .. } = &events[0] {
            // Authorization header should be redacted
            let auth_header = headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("authorization"));
            assert_eq!(auth_header.map(|(_, v)| v.as_str()), Some("[redacted]"));
            // Body token should be redacted
            if let Some(body) = body {
                assert_eq!(body["token"], json!("[redacted]"));
                assert_eq!(body["content"], json!("hi"));
            }
        } else {
            panic!("expected RestRequest event");
        }
    }

    #[test]
    fn rest_response_sanitizes_token_in_body() {
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let mut registry = Registry::default();
        registry.register(Box::new(SpyPlugin::new(seen.clone())));

        let event = Event::RestResponse {
            method: "GET".into(),
            url: "https://discord.com/api/v10/users/@me".into(),
            status: 200,
            body: Some(json!({"access_token": "SECRET-ACCESS-TOKEN", "user": "test"})),
        };

        let sanitized = event.sanitized();
        let _ = registry.dispatch(&sanitized);

        let events = seen.lock().unwrap();
        assert_eq!(events.len(), 1);
        if let Event::RestResponse { body, .. } = &events[0] {
            let body = body.as_ref().expect("response body");
            assert_eq!(body["access_token"], json!("[redacted]"));
            assert_eq!(body["user"], json!("test"));
        } else {
            panic!("expected RestResponse event");
        }
    }

    #[test]
    fn gateway_dispatch_sanitizes_token() {
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let mut registry = Registry::default();
        registry.register(Box::new(SpyPlugin::new(seen.clone())));

        let event = Event::GatewayDispatch {
            name: "READY".into(),
            payload: json!({"token": "GATEWAY-TOKEN-456", "user": {"id": "123"}}),
        };

        let sanitized = event.sanitized();
        let _ = registry.dispatch(&sanitized);

        let events = seen.lock().unwrap();
        assert_eq!(events.len(), 1);
        if let Event::GatewayDispatch { payload, .. } = &events[0] {
            assert_eq!(payload["token"], json!("[redacted]"));
            assert_eq!(payload["user"]["id"], json!("123"));
        } else {
            panic!("expected GatewayDispatch event");
        }
    }

    #[test]
    fn gateway_send_sanitizes_token() {
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let mut registry = Registry::default();
        registry.register(Box::new(SpyPlugin::new(seen.clone())));

        let event = Event::GatewaySend {
            payload: json!({"op": 2, "d": {"token": "SEND-TOKEN-789", "properties": {}}}),
        };

        let sanitized = event.sanitized();
        let _ = registry.dispatch(&sanitized);

        let events = seen.lock().unwrap();
        assert_eq!(events.len(), 1);
        if let Event::GatewaySend { payload } = &events[0] {
            assert_eq!(payload["d"]["token"], json!("[redacted]"));
        } else {
            panic!("expected GatewaySend event");
        }
    }

    #[test]
    fn ui_action_sanitizes_token() {
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let mut registry = Registry::default();
        registry.register(Box::new(SpyPlugin::new(seen.clone())));

        let event = Event::UiAction {
            action: "test-action".into(),
            payload: json!({"token": "UI-TOKEN-999", "data": "test"}),
        };

        let sanitized = event.sanitized();
        let _ = registry.dispatch(&sanitized);

        let events = seen.lock().unwrap();
        assert_eq!(events.len(), 1);
        if let Event::UiAction { payload, .. } = &events[0] {
            assert_eq!(payload["token"], json!("[redacted]"));
            assert_eq!(payload["data"], json!("test"));
        } else {
            panic!("expected UiAction event");
        }
    }

    #[test]
    fn case_insensitive_header_redaction() {
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let mut registry = Registry::default();
        registry.register(Box::new(SpyPlugin::new(seen.clone())));

        let event = Event::RestRequest {
            method: "POST".into(),
            url: "https://discord.com/api/v10/channels/123/messages".into(),
            headers: vec![
                ("authorization".into(), "Bot TOKEN-LOWER".into()),
                ("AUTHORIZATION".into(), "Bot TOKEN-UPPER".into()),
                ("Authorization".into(), "Bot TOKEN-MIXED".into()),
                ("X-Custom".into(), "keep-this".into()),
            ],
            body: None,
        };

        let sanitized = event.sanitized();
        let _ = registry.dispatch(&sanitized);

        let events = seen.lock().unwrap();
        if let Event::RestRequest { headers, .. } = &events[0] {
            // All three Authorization variants should be redacted
            let auth_count = headers
                .iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case("authorization"))
                .count();
            assert_eq!(auth_count, 3);
            for (k, v) in headers {
                if k.eq_ignore_ascii_case("authorization") {
                    assert_eq!(v, "[redacted]");
                } else {
                    assert_eq!(v, "keep-this");
                }
            }
        } else {
            panic!("expected RestRequest event");
        }
    }

    #[test]
    fn nested_json_sensitive_keys_redacted() {
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let mut registry = Registry::default();
        registry.register(Box::new(SpyPlugin::new(seen.clone())));

        let event = Event::RestRequest {
            method: "POST".into(),
            url: "https://discord.com/api/v10/auth/login".into(),
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: Some(json!({
                "email": "user@example.com",
                "password": "secret-password",
                "nested": {
                    "token": "nested-token",
                    "data": {
                        "access_token": "deep-token",
                        "normal": "keep"
                    }
                },
                "array": [
                    {"token": "arr-token-1"},
                    {"token": "arr-token-2"}
                ]
            })),
        };

        let sanitized = event.sanitized();
        let _ = registry.dispatch(&sanitized);

        let events = seen.lock().unwrap();
        if let Event::RestRequest { body, .. } = &events[0] {
            let body = body.as_ref().unwrap();
            assert_eq!(body["email"], json!("user@example.com"));
            assert_eq!(body["password"], json!("[redacted]"));
            assert_eq!(body["nested"]["token"], json!("[redacted]"));
            assert_eq!(body["nested"]["data"]["access_token"], json!("[redacted]"));
            assert_eq!(body["nested"]["data"]["normal"], json!("keep"));
            assert_eq!(body["array"][0]["token"], json!("[redacted]"));
            assert_eq!(body["array"][1]["token"], json!("[redacted]"));
        } else {
            panic!("expected RestRequest event");
        }
    }

    #[test]
    fn original_event_unchanged_after_sanitized() {
        let original = Event::RestRequest {
            method: "GET".into(),
            url: "https://discord.com/api/v10/users/@me".into(),
            headers: vec![("Authorization".into(), "Bearer ORIGINAL-TOKEN".into())],
            body: Some(json!({"token": "ORIGINAL-TOKEN"})),
        };

        let sanitized = original.clone().sanitized();

        // Original should be unchanged
        if let Event::RestRequest { headers, body, .. } = &original {
            let auth = headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("authorization"));
            assert_eq!(auth.map(|(_, v)| v.as_str()), Some("Bearer ORIGINAL-TOKEN"));
            assert_eq!(body.as_ref().unwrap()["token"], json!("ORIGINAL-TOKEN"));
        }

        // Sanitized should be redacted
        if let Event::RestRequest { headers, body, .. } = &sanitized {
            let auth = headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("authorization"));
            assert_eq!(auth.map(|(_, v)| v.as_str()), Some("[redacted]"));
            assert_eq!(body.as_ref().unwrap()["token"], json!("[redacted]"));
        }
    }
}
