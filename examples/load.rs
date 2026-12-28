//! Measures the redirect of a running server:
//!
//!     cargo run --release --example load -- 127.0.0.1:8080 CODE,CODE,... [connections] [seconds]
//!
//! Every connection sends its next request when it has the last answer.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [addr, codes, rest @ ..] = args.as_slice() else {
        eprintln!("usage: load ADDRESS CODE,CODE,... [connections] [seconds]");
        std::process::exit(2);
    };
    let number = |i: usize, default: u64| {
        rest.get(i)
            .map_or(default, |n| n.parse().expect("a number"))
    };
    let (connections, seconds) = (number(0, 64), number(1, 10));
    let requests: Vec<String> = codes
        .split(',')
        .map(|c| format!("GET /{c} HTTP/1.1\r\nhost: {addr}\r\nuser-agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36\r\n\r\n"))
        .collect();

    let end = Instant::now() + Duration::from_secs(seconds);
    let mut took: Vec<Duration> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..connections)
            .map(|n| {
                s.spawn({
                    let requests = &requests;
                    move || visit(addr, requests, n as usize, end)
                })
            })
            .collect();
        threads
            .into_iter()
            .flat_map(|t| t.join().expect("a connection"))
            .collect()
    });
    took.sort_unstable();
    let at = |share: f64| took[((took.len() - 1) as f64 * share) as usize];
    println!(
        "{} redirects a second over {connections} connections; p50 {:?}, p99 {:?}, p99.9 {:?}, slowest {:?}",
        took.len() as u64 / seconds,
        at(0.5),
        at(0.99),
        at(0.999),
        at(1.0),
    );
}

fn visit(addr: &str, requests: &[String], first: usize, end: Instant) -> Vec<Duration> {
    let mut to = TcpStream::connect(addr).expect("connect");
    to.set_nodelay(true).expect("no delay");
    let mut took = Vec::new();
    let mut buf = [0; 4096];
    for request in requests.iter().cycle().skip(first % requests.len()) {
        let start = Instant::now();
        if start >= end {
            break;
        }
        to.write_all(request.as_bytes()).expect("send");
        let mut n = 0;
        // A redirect has no body.
        while !buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
            let more = to.read(&mut buf[n..]).expect("read");
            assert!(more > 0, "the server closed the connection");
            n += more;
        }
        assert!(
            buf.starts_with(b"HTTP/1.1 302"),
            "{}",
            String::from_utf8_lossy(&buf[..n])
        );
        took.push(start.elapsed());
    }
    took
}
