//! A small DNS client for TXT records, which the standard library cannot
//! look up.

use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, UdpSocket};
use std::time::Duration;

use kakarot::{Error, Result};

use crate::usecase::ports::Dns;

const TXT: u16 = 16;
const TIMEOUT: Duration = Duration::from_secs(2);

/// Asks the given servers, in order.
pub struct TxtClient(Vec<SocketAddr>);

impl TxtClient {
    /// Ask `server`, or else those of `/etc/resolv.conf`.
    #[must_use]
    pub fn new(server: Option<SocketAddr>) -> TxtClient {
        if let Some(s) = server {
            return TxtClient(vec![s]);
        }
        let conf = std::fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
        let servers = conf
            .lines()
            .filter_map(|l| l.trim().strip_prefix("nameserver"))
            .filter_map(|ip| ip.trim().parse::<IpAddr>().ok())
            .map(|ip| SocketAddr::new(ip, 53))
            .take(3)
            .collect();
        TxtClient(servers)
    }
}

fn question(id: u16, name: &str) -> Option<Vec<u8>> {
    let mut q = Vec::with_capacity(64);
    q.extend(id.to_be_bytes());
    // One question, recursion wanted.
    q.extend([1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in name.split('.') {
        let len = u8::try_from(label.len())
            .ok()
            .filter(|n| (1..=63).contains(n))?;
        q.push(len);
        q.extend(label.bytes());
    }
    q.push(0);
    q.extend(TXT.to_be_bytes());
    q.extend([0, 1]);
    Some(q)
}

/// Reads a message front to back; every read is checked.
struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1)?.first().copied()
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?))
    }
    fn skip_name(&mut self) -> Option<()> {
        loop {
            match self.u8()? {
                0 => return Some(()),
                n if n & 0xc0 == 0xc0 => return self.u8().map(|_| ()),
                n => self.take(usize::from(n & 0x3f))?,
            };
        }
    }
}

enum Reply {
    Records(Vec<String>),
    /// Too long for UDP.
    Truncated,
}

fn parse(id: u16, message: &[u8]) -> Option<Reply> {
    let mut c = Cursor(message);
    if c.u16()? != id {
        return None;
    }
    let (flags, code) = (c.u8()?, c.u8()? & 0x0f);
    // 0 is an answer and 3 says the name does not exist; the rest are
    // failures.
    if flags & 0x80 == 0 || !matches!(code, 0 | 3) {
        return None;
    }
    if flags & 0x02 != 0 {
        return Some(Reply::Truncated);
    }
    let (questions, answers) = (c.u16()?, c.u16()?);
    c.take(4)?;
    for _ in 0..questions {
        c.skip_name()?;
        c.take(4)?;
    }
    let mut records = Vec::new();
    for _ in 0..answers {
        c.skip_name()?;
        let kind = c.u16()?;
        c.take(6)?;
        let len = c.u16()?;
        let mut data = Cursor(c.take(usize::from(len))?);
        if kind != TXT {
            continue;
        }
        // A record is one or more strings, which belong together.
        let mut text = Vec::new();
        while !data.0.is_empty() {
            let n = data.u8()?;
            text.extend(data.take(usize::from(n))?);
        }
        records.push(String::from_utf8_lossy(&text).into_owned());
    }
    Some(Reply::Records(records))
}

fn ask(server: SocketAddr, name: &str) -> std::io::Result<Option<Vec<String>>> {
    let id: u16 = rand::random();
    let Some(q) = question(id, name) else {
        return Ok(None);
    };
    let any: SocketAddr = if server.is_ipv4() {
        ([0, 0, 0, 0], 0).into()
    } else {
        ([0u16; 8], 0).into()
    };
    let socket = UdpSocket::bind(any)?;
    socket.set_read_timeout(Some(TIMEOUT))?;
    // Connected, so that only this server's packets arrive.
    socket.connect(server)?;
    socket.send(&q)?;
    let mut buf = [0; 4096];
    let n = socket.recv(&mut buf)?;
    match parse(id, buf.get(..n).unwrap_or_default()) {
        Some(Reply::Records(r)) => return Ok(Some(r)),
        None => return Ok(None),
        Some(Reply::Truncated) => {}
    }
    let mut tcp = TcpStream::connect_timeout(&server, TIMEOUT)?;
    tcp.set_read_timeout(Some(TIMEOUT))?;
    tcp.set_write_timeout(Some(TIMEOUT))?;
    let mut framed = u16::try_from(q.len()).unwrap_or(0).to_be_bytes().to_vec();
    framed.extend(q);
    tcp.write_all(&framed)?;
    let mut len = [0; 2];
    tcp.read_exact(&mut len)?;
    let mut message = vec![0; usize::from(u16::from_be_bytes(len))];
    tcp.read_exact(&mut message)?;
    Ok(match parse(id, &message) {
        Some(Reply::Records(r)) => Some(r),
        _ => None,
    })
}

impl Dns for TxtClient {
    fn txt(&self, name: &str) -> Result<Vec<String>> {
        for server in &self.0 {
            if let Ok(Some(records)) = ask(*server, name) {
                return Ok(records);
            }
        }
        Err(Error::internal_msg("no DNS server answered"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(id: u16, name: &str, records: &[&[&str]]) -> Vec<u8> {
        let mut m = question(id, name).unwrap();
        m[2] = 0x81;
        m[3] = 0x80;
        m[7] = u8::try_from(records.len()).unwrap();
        for strings in records {
            m.extend([0xc0, 12, 0, 16, 0, 1, 0, 0, 0, 60]);
            let data: Vec<u8> = strings
                .iter()
                .flat_map(|s| std::iter::once(u8::try_from(s.len()).unwrap()).chain(s.bytes()))
                .collect();
            m.extend(u16::try_from(data.len()).unwrap().to_be_bytes());
            m.extend(data);
        }
        m
    }

    #[test]
    fn asks_a_server() {
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = server.local_addr().unwrap();
        let t = std::thread::spawn(move || {
            let mut buf = [0; 512];
            let (n, from) = server.recv_from(&mut buf).unwrap();
            let id = u16::from_be_bytes([buf[0], buf[1]]);
            assert_eq!(&buf[..n], question(id, "_short.go.example.com").unwrap());
            let m = answer(
                id,
                "_short.go.example.com",
                &[&["short-", "verify=abc"], &["other"]],
            );
            server.send_to(&m, from).unwrap();
        });
        let got = TxtClient::new(Some(addr))
            .txt("_short.go.example.com")
            .unwrap();
        t.join().unwrap();
        assert_eq!(got, ["short-verify=abc", "other"]);
    }

    #[test]
    fn damaged_answers_are_refused() {
        let m = answer(7, "a.example", &[&["hello"]]);
        assert!(matches!(parse(7, &m), Some(Reply::Records(r)) if r == ["hello"]));
        assert!(parse(8, &m).is_none(), "another question's answer");
        for n in 0..m.len() {
            assert!(parse(7, &m[..n]).is_none(), "cut at {n}");
        }
        // A name that points at itself ends.
        assert!(parse(7, &[0, 7, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0, 0xc0, 12]).is_none());
        assert!(question(1, "a..b").is_none());
    }
}
