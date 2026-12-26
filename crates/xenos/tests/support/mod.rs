#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use xenos::XenosServer;

pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub fn headers(&self, name: &str) -> impl Iterator<Item = &str> {
        self.headers
            .iter()
            .filter(move |(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// Start a server on a free localhost port and wait until it accepts
/// connections.

pub async fn start(server: &XenosServer) -> u16 {
    server
        .register_routes()
        .await
        .expect("macro routes register");

    let probe = TcpListener::bind("127.0.0.1:0").expect("reserve a free port");

    let port = probe
        .local_addr()
        .expect("probe has an address")
        .port();

    drop(probe);

    server
        .listen(port)
        .await
        .expect("server starts");

    wait_for_port(port).await;

    port
}

async fn wait_for_port(port: u16) {
    let deadline = Instant::now() + Duration::from_secs(10);

    loop {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return;
        }

        if Instant::now() >= deadline {
            panic!("server did not start listening on port {port}");
        }

        // std::time::sleep(Duration::from_millis(10)).await;
    }
}

pub fn request(
    port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Response {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect to test server");

    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("set read timeout");

    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .expect("set write timeout");

    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );

    for (name, value) in headers {
        head.push_str(name);

        head.push_str(": ");

        head.push_str(value);

        head.push_str("\r\n");
    }

    head.push_str("\r\n");

    stream
        .write_all(head.as_bytes())
        .expect("write request head");

    stream
        .write_all(body)
        .expect("write request body");

    stream
        .flush()
        .expect("flush request");

    let mut raw = Vec::new();

    stream
        .read_to_end(&mut raw)
        .expect("read response");

    parse_response(&raw)
}

fn parse_response(raw: &[u8]) -> Response {
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap_or_else(|| panic!("response has no header terminator: {:?}", raw));

    let head = std::str::from_utf8(&raw[..split]).expect("response head is UTF-8");

    let mut body = raw[split + 4..].to_vec();

    let mut lines = head.split("\r\n");

    let status_line = lines
        .next()
        .expect("status line");

    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|value| {
            value
                .parse::<u16>()
                .ok()
        })
        .unwrap_or_else(|| panic!("invalid status line: {status_line}"));

    let mut headers: Vec<(String, String)> = Vec::new();

    let mut content_length = None;

    let mut chunked = false;

    for line in lines {
        if line.is_empty() {
            continue;
        }

        let (name, value) = line
            .split_once(':')
            .unwrap_or_else(|| panic!("invalid response header: {line}"));

        let name = name
            .trim()
            .to_ascii_lowercase();

        let value = value
            .trim()
            .to_string();

        if name == "content-length" {
            content_length = value
                .parse::<usize>()
                .ok();
        }

        if name == "transfer-encoding" && value.eq_ignore_ascii_case("chunked") {
            chunked = true;
        }

        headers.push((name, value));
    }

    if chunked {
        body = decode_chunked(&body);
    }
    else if let Some(length) = content_length {
        body.truncate(length);
    }

    Response {
        status,
        headers,
        body,
    }
}

fn decode_chunked(mut data: &[u8]) -> Vec<u8> {
    let mut decoded = Vec::new();

    loop {
        let line_end = data
            .windows(2)
            .position(|window| window == b"\r\n")
            .expect("chunk size line");

        let size = std::str::from_utf8(&data[..line_end])
            .expect("chunk size is UTF-8")
            .trim();

        let size = usize::from_str_radix(size, 16).expect("valid chunk size");

        data = &data[line_end + 2..];

        if size == 0 {
            break;
        }

        decoded.extend_from_slice(&data[..size]);

        data = &data[size + 2..];
    }

    decoded
}
