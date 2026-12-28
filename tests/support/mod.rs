//! Runs the real server on a free port and talks to it as a browser, an
//! API client or a visitor would.
#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;
use ureq::Agent;

pub const PHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1";
pub const LAPTOP: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36";

pub struct Server {
    child: Option<Child>,
    pub addr: SocketAddr,
    pub dir: TempDir,
    env: Vec<(String, String)>,
    log: Arc<Mutex<String>>,
    pub agent: Agent,
}

/// An answer, read to the end.
#[derive(Debug)]
pub struct Answer {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub text: String,
}

impl Answer {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or_else(|e| panic!("{e}: {self:?}"))
    }
    pub fn location(&self) -> &str {
        self.headers
            .get("location")
            .unwrap_or_else(|| panic!("no redirect: {self:?}"))
    }
}

pub fn read(r: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Answer {
    let mut r = r.expect("an answer");
    let headers = r
        .headers()
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or_default().to_owned()))
        .collect();
    Answer {
        status: r.status().as_u16(),
        headers,
        text: r.body_mut().read_to_string().unwrap_or_default(),
    }
}

impl Server {
    /// A server that its admin set up and left open to all.
    pub fn start(env: &[(&str, &str)]) -> Server {
        let s = Server::fresh(env);
        let mut admin = s.setup();
        admin["allowSignUp"] = json!(true);
        admin["allowAnonymous"] = json!(true);
        s.ok("", "FinishSetup", admin);
        s
    }

    /// What finishes the setup of a new server.
    pub fn setup(&self) -> Value {
        json!({
            "code": self.setup_code(),
            "email": "admin@example.com",
            "password": "correct horse",
            "retentionDays": 365,
        })
    }

    /// The newest setup code in the log.
    pub fn setup_code(&self) -> String {
        let mut code = String::new();
        eventually("the log has a setup code", || {
            let log = self.log.lock().unwrap();
            let line = log.lines().rfind(|l| l.contains("enter the code"));
            code = line
                .and_then(|l| l.split(' ').next_back())
                .unwrap_or_default()
                .to_owned();
            !code.is_empty()
        });
        code
    }

    /// A new server, before its setup.
    pub fn fresh(env: &[(&str, &str)]) -> Server {
        let dir = tempfile::tempdir().unwrap();
        let env = env
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        let agent = Agent::config_builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .proxy(None)
            .timeout_global(Some(Duration::from_secs(20)))
            .build();
        let mut s = Server {
            child: None,
            addr: ([127, 0, 0, 1], 0).into(),
            dir,
            env,
            log: Arc::default(),
            agent: Agent::new_with_config(agent),
        };
        // Below the ports the system hands out, so nothing takes it while
        // the server restarts.
        static PORT: AtomicU16 = AtomicU16::new(21_000);
        let free = || TcpListener::bind(("127.0.0.1", PORT.fetch_add(1, Ordering::Relaxed))).ok();
        s.addr = std::iter::repeat_with(free)
            .flatten()
            .next()
            .unwrap()
            .local_addr()
            .unwrap();
        s.up();
        s
    }

    pub fn command(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_short"));
        c.env_clear()
            .env("LISTEN", self.addr.to_string())
            .env("BASE_URL", self.url(""))
            .env("DATA_DIR", self.dir.path().join("data"))
            .env("WORKERS", "2")
            // The tests need nothing from the web.
            .env("BLOCKLIST_URL", "0")
            .envs(self.env.iter().map(|(k, v)| (k, v)));
        c
    }

    pub fn set(&mut self, name: &str, value: &str) {
        self.env.push((name.to_owned(), value.to_owned()));
    }

    pub fn up(&mut self) {
        let mut child = self.command().stderr(Stdio::piped()).spawn().unwrap();
        let (stderr, log) = (child.stderr.take().unwrap(), self.log.clone());
        std::thread::spawn(move || {
            let show = std::env::var_os("SHOW_LOG").is_some();
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if show {
                    eprintln!("{line}");
                }
                let mut log = log.lock().unwrap();
                log.push_str(&line);
                log.push('\n');
            }
        });
        self.child = Some(child);
        eventually("the server answers", || {
            TcpStream::connect(self.addr).is_ok()
        });
    }

    /// Stop it as a service manager would, and check that it ends well.
    pub fn down(&mut self) {
        let mut child = self.child.take().unwrap();
        let pid = child.id().to_string();
        assert!(Command::new("kill").arg(&pid).status().unwrap().success());
        assert!(child.wait().unwrap().success(), "a clean exit");
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.host())
    }

    pub fn host(&self) -> String {
        format!("localhost:{}", self.addr.port())
    }

    /// Call the API as the web app does, with a session cookie.
    pub fn rpc(&self, cookie: &str, method: &str, body: Value) -> Answer {
        read(
            self.agent
                .post(self.url(&format!("/short.ShortService/{method}")))
                .header("content-type", "application/json")
                .header("cookie", cookie)
                .header("sec-fetch-site", "same-origin")
                .send(body.to_string()),
        )
    }

    pub fn ok(&self, cookie: &str, method: &str, body: Value) -> Value {
        let a = self.rpc(cookie, method, body);
        assert_eq!(a.status, 200, "{method}: {a:?}");
        a.json()
    }

    /// Make an account; returns its cookie.
    pub fn sign_up(&self, email: &str) -> String {
        let a = self.rpc(
            "",
            "SignUp",
            json!({"email": email, "password": "correct horse"}),
        );
        assert_eq!(a.status, 200, "{a:?}");
        cookie(&a)
    }

    pub fn shorten(&self, cookie: &str, url: &str, alias: &str) -> Value {
        self.ok(cookie, "ShortenLink", json!({"url": url, "alias": alias}))
    }

    pub fn visit(&self, path: &str, headers: &[(&str, &str)]) -> Answer {
        let mut r = self.agent.get(self.url(path));
        for (k, v) in headers {
            r = r.header(*k, *v);
        }
        read(r.call())
    }

    pub fn unlock(&self, path: &str, password: &str) -> Answer {
        read(
            self.agent
                .post(self.url(path))
                .send_form([("password", password)]),
        )
    }

    pub fn rest(&self, key: &str, method: &str, path: &str, body: Option<Value>) -> Answer {
        let mut r = ureq::http::Request::builder()
            .method(method)
            .uri(self.url(path));
        if !key.is_empty() {
            r = r.header("authorization", format!("Bearer {key}"));
        }
        match body {
            Some(b) => {
                let r = r
                    .header("content-type", "application/json")
                    .body(b.to_string());
                read(self.agent.run(r.unwrap()))
            }
            None => read(self.agent.run(r.body(()).unwrap())),
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

pub fn cookie(a: &Answer) -> String {
    let c = a
        .headers
        .get("set-cookie")
        .unwrap_or_else(|| panic!("no cookie: {a:?}"));
    c.split(';').next().unwrap().to_owned()
}

/// A 64-bit number, which JSON from Connect holds as a string.
pub fn int(v: &Value) -> i64 {
    match v {
        Value::Null => 0,
        Value::String(s) => s.parse().unwrap(),
        v => v.as_i64().unwrap(),
    }
}

pub fn eventually(what: &str, mut ok: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ok() {
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "waited too long until {what}"
        );
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// A DNS server that answers every TXT question with the same records.
pub fn dns(records: &std::sync::Arc<std::sync::Mutex<Vec<String>>>) -> SocketAddr {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let addr = socket.local_addr().unwrap();
    let records = records.clone();
    std::thread::spawn(move || {
        let mut buf = [0; 512];
        while let Ok((n, from)) = socket.recv_from(&mut buf) {
            let mut m = buf[..n].to_vec();
            let records = records.lock().unwrap();
            m[2] = 0x81;
            m[3] = if records.is_empty() { 0x83 } else { 0x80 };
            m[7] = u8::try_from(records.len()).unwrap();
            for r in records.iter() {
                let len = u8::try_from(r.len()).unwrap();
                m.extend([0xc0, 12, 0, 16, 0, 1, 0, 0, 0, 60, 0, len + 1, len]);
                m.extend(r.bytes());
            }
            let _ = socket.send_to(&m, from);
        }
    });
    addr
}

/// A web server with a list, whose version is its length. Notes the
/// status of each answer.
pub fn web_list(list: &Arc<Mutex<String>>) -> (String, Arc<Mutex<Vec<u16>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/list.txt", listener.local_addr().unwrap());
    let (list, answers) = (list.clone(), Arc::new(Mutex::new(Vec::new())));
    let noted = answers.clone();
    std::thread::spawn(move || {
        for s in listener.incoming() {
            let (mut s, mut head, mut buf) = (s.unwrap(), Vec::new(), [0; 4096]);
            while !head.ends_with(b"\r\n\r\n") {
                let n = s.read(&mut buf).unwrap();
                head.extend(&buf[..n]);
            }
            let text = list.lock().unwrap().clone();
            let etag = format!("\"{}\"", text.len());
            let (status, body) = if String::from_utf8_lossy(&head).contains(&etag) {
                (304, "")
            } else {
                (200, text.as_str())
            };
            write!(
                s,
                "HTTP/1.1 {status} X\r\netag: {etag}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            noted.lock().unwrap().push(status);
        }
    });
    (url, answers)
}

/// A web server that answers with `status` and passes on what it got:
/// the head and the body.
pub fn receiver(status: u16) -> (String, Receiver<(String, String)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/hook", listener.local_addr().unwrap());
    let (send, receive) = channel();
    std::thread::spawn(move || {
        for s in listener.incoming() {
            let mut s = s.unwrap();
            let (mut got, mut buf) = (Vec::new(), [0; 4096]);
            let (head, body) = loop {
                let n = s.read(&mut buf).unwrap();
                got.extend(&buf[..n]);
                let text = String::from_utf8_lossy(&got).into_owned();
                let Some((head, body)) = text.split_once("\r\n\r\n") else {
                    continue;
                };
                let head = head.to_ascii_lowercase();
                let len: usize = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length: "))
                    .map_or(0, |n| n.parse().unwrap());
                if body.len() >= len || n == 0 {
                    break (head, body.to_owned());
                }
            };
            write!(
                s,
                "HTTP/1.1 {status} X\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
            )
            .unwrap();
            if send.send((head, body)).is_err() {
                return;
            }
        }
    });
    (url, receive)
}

/// A GeoIP database with two countries: addresses below 128.0.0.0 are in
/// Indonesia and the rest in the United States.
pub fn geoip() -> Vec<u8> {
    fn text(s: &str) -> Vec<u8> {
        let mut v = vec![0x40 | u8::try_from(s.len()).unwrap()];
        v.extend(s.bytes());
        v
    }
    let uint16 = |n: u8| vec![0xa1, n];
    let country = |code: &str| {
        [
            vec![0xe1],
            text("country"),
            vec![0xe1],
            text("iso_code"),
            text(code),
        ]
        .concat()
    };
    let (id, us) = (country("ID"), country("US"));
    // One node; a record above the node count points into the data, which
    // starts 16 after it.
    let left = 1 + 16;
    let right = left + u8::try_from(id.len()).unwrap();
    let mut db = vec![0, 0, left, 0, 0, right];
    db.extend([0; 16]);
    db.extend(id);
    db.extend(us);
    db.extend(b"\xab\xcd\xefMaxMind.com");
    db.push(0xe9);
    for (key, value) in [
        ("node_count", vec![0xc1, 1]),
        ("record_size", uint16(24)),
        ("ip_version", uint16(4)),
        ("database_type", text("Test")),
        ("languages", vec![0x00, 0x04]),
        ("binary_format_major_version", uint16(2)),
        ("binary_format_minor_version", uint16(0)),
        ("build_epoch", vec![0x01, 0x02, 1]),
        ("description", vec![0xe0]),
    ] {
        db.extend(text(key));
        db.extend(value);
    }
    db
}
