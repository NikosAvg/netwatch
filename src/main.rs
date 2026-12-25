//! Terminal version: serves the page to your browser on this machine only.

use netwatch::{Engine, Options};
use std::io::Read;
use std::path::PathBuf;
use tiny_http::{Header, Method, Response, Server};

const PORT: u16 = 7878;

/// Only answer requests addressed to this machine, so that a web page using a
/// rebound domain name cannot read the connection list.
fn local_host(host: &str) -> bool {
    host == format!("127.0.0.1:{PORT}") || host == format!("localhost:{PORT}")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let server = match Server::http(("127.0.0.1", PORT)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cannot listen on port {PORT}: {e}");
            std::process::exit(1);
        }
    };
    let engine = Engine::start(Options {
        data: PathBuf::from(std::env::var("NETWATCH_DATA").unwrap_or_else(|_| "data".into())),
        demo: has("--demo"),
        dns: has("--dns"),
        notify: has("--notify"),
    });
    println!("netwatch is on http://127.0.0.1:{PORT}  (Ctrl+C to stop)");

    for mut request in server.incoming_requests() {
        let header_is = |name: &'static str, ok: &dyn Fn(&str) -> bool| {
            request.headers().iter().any(|h| h.field.equiv(name) && ok(h.value.as_str()))
        };
        let allowed = header_is("Host", &local_host);
        // A custom header cannot be sent cross-site without a preflight we never grant.
        let from_page = header_is("X-Netwatch", &|v| v == "1");
        let post = *request.method() == Method::Post;
        let url = request.url().to_string();
        let answer = if !allowed || (post && !from_page) {
            netwatch::Response { status: 403, kind: "text/plain", body: b"forbidden".to_vec() }
        } else {
            let mut body = String::new();
            let _ = request.as_reader().take(256).read_to_string(&mut body);
            engine.handle(post, &url, &body)
        };
        let header = Header::from_bytes("Content-Type", answer.kind).expect("static header");
        let response = Response::from_data(answer.body).with_status_code(answer.status);
        let _ = request.respond(response.with_header(header));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_foreign_hosts() {
        assert!(local_host("localhost:7878"));
        assert!(!local_host("evil.example:7878"));
    }
}
