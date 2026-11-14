//! Shared test helpers for the `pds` modules (HTTP stub for the PLC
//! directory / relay-crawl endpoints).

#[cfg(test)]
use std::io::{Read, Write};
#[cfg(test)]
use parking_lot::Mutex;
#[cfg(test)]
use std::sync::Arc;

/// Accepts `calls` connections, capturing each full request (head + body)
/// into one string, and answers each with the same `status_line`/`body`
/// (correct Content-Length, `Connection: close`). Returns `(base_url,
/// captured_requests, thread)`.
#[cfg(test)]
pub fn stub_http(
    status_line: &str,
    body: &str,
    calls: usize,
) -> (String, Arc<Mutex<String>>, std::thread::JoinHandle<()>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub listener");
    let base = format!("http://{}", listener.local_addr().expect("stub addr"));
    let captured = Arc::new(Mutex::new(String::new()));
    let cap = Arc::clone(&captured);

    let body = body.to_string();
    let status_line = status_line.to_string();
    let thread = std::thread::spawn(move || {
        let response = format!(
            "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        for _ in 0..calls {
            let Ok((mut stream, _)) = listener.accept() else { return };
            // Read the request head, then the body sized by Content-Length.
            let mut head = Vec::new();
            let mut buf = [0u8; 1024];
            loop {
                let Ok(n) = stream.read(&mut buf) else { break };
                if n == 0 {
                    break;
                }
                head.extend_from_slice(&buf[..n]);
                if head.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            let head_text = String::from_utf8_lossy(&head).to_string();
            let content_length: usize = head_text
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    k.eq_ignore_ascii_case("content-length")
                        .then(|| v.trim().parse().ok())?
                })
                .unwrap_or(0);
            // Body bytes may already have arrived in the head's segment.
            let boundary = head
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map_or(head.len(), |i| i + 4);
            let mut body_buf = head.split_off(boundary);
            while body_buf.len() < content_length {
                let Ok(n) = stream.read(&mut buf) else { break };
                if n == 0 {
                    break;
                }
                body_buf.extend_from_slice(&buf[..n]);
            }
            cap.lock().push_str(&head_text);
            cap.lock().push_str(&String::from_utf8_lossy(&body_buf));
            let _ = stream.write_all(response.as_bytes());
        }
    });
    (base, captured, thread)
}
