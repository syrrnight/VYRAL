use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}};
use std::time::Duration;

use crate::stream::{Shared, StreamReader};

pub(super) struct Server {
    pub base: String,
    stopped: Arc<AtomicBool>,
}

impl Drop for Server {
    fn drop(&mut self) { self.stopped.store(true, Ordering::Relaxed); }
}

impl Server {
    pub fn start(shared: Arc<Shared>, mime: String, art: Option<(Vec<u8>, String)>, receiver: IpAddr) -> anyhow::Result<Self> {
        let route = UdpSocket::bind("0.0.0.0:0")?;
        route.connect((receiver, 8009))?;
        let listener = TcpListener::bind((route.local_addr()?.ip(), 0))?;
        listener.set_nonblocking(true)?;
        let base = format!("http://{}", listener.local_addr()?);
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = stopped.clone();
        let resources = Arc::new((shared.clone(), mime, art));
        let lease = StreamReader::new(shared);
        std::thread::Builder::new().name("cast-media".into()).spawn(move || {
            let _lease = lease;
            let active = Arc::new(AtomicUsize::new(0));
            while !stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, peer)) if peer.ip() == receiver && active.load(Ordering::Relaxed) < 8 => {
                        let (resources, active, stop) = (resources.clone(), active.clone(), stop.clone());
                        active.fetch_add(1, Ordering::Relaxed);
                        std::thread::spawn(move || {
                            let _ = serve(stream, &resources, &stop);
                            active.fetch_sub(1, Ordering::Relaxed);
                        });
                    }
                    Ok(_) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(20)),
                    Err(_) => break,
                }
            }
        })?;
        Ok(Self { base, stopped })
    }
}

type Resources = (Arc<Shared>, String, Option<(Vec<u8>, String)>);

fn serve(mut socket: TcpStream, resources: &Resources, stopped: &AtomicBool) -> anyhow::Result<()> {
    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
    socket.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut header = Vec::new();
    let mut chunk = [0; 1024];
    while !header.windows(4).any(|part| part == b"\r\n\r\n") {
        let read = socket.read(&mut chunk)?;
        if read == 0 { return Ok(()); }
        header.extend_from_slice(&chunk[..read]);
        if header.len() > 8192 { return reply(&mut socket, "431 Request Header Fields Too Large"); }
    }
    let header = std::str::from_utf8(&header)?;
    let mut lines = header.split("\r\n");
    let request: Vec<_> = lines.next().unwrap_or_default().split_whitespace().collect();
    if request.len() != 3 || !matches!(request[0], "GET" | "HEAD") { return reply(&mut socket, "405 Method Not Allowed"); }
    let (total, mime, artwork) = match request[1] {
        "/media" => (resources.0.total, resources.1.as_str(), None),
        "/artwork" => match &resources.2 {
            Some((data, mime)) => (data.len() as u64, mime.as_str(), Some(data)),
            None => return reply(&mut socket, "404 Not Found"),
        },
        _ => return reply(&mut socket, "404 Not Found"),
    };
    let mut range = None;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') && name.eq_ignore_ascii_case("range") {
            if range.is_some() { return reply(&mut socket, "416 Range Not Satisfiable"); }
            range = Some(value.trim());
        }
    }
    let Some((start, end)) = byte_range(range, total) else {
        write!(socket, "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    };
    let code = if range.is_some() { "206 Partial Content" } else { "200 OK" };
    write!(socket, "HTTP/1.1 {code}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n", end - start + 1)?;
    if range.is_some() { write!(socket, "Content-Range: bytes {start}-{end}/{total}\r\n")?; }
    socket.write_all(b"\r\n")?;
    if request[0] == "HEAD" { return Ok(()); }
    if let Some(data) = artwork { socket.write_all(&data[start as usize..=end as usize])?; }
    else {
        let mut source = StreamReader::new(resources.0.clone());
        source.seek(SeekFrom::Start(start))?;
        let mut remaining = end - start + 1;
        let mut buffer = [0; 64 * 1024];
        while remaining > 0 && !stopped.load(Ordering::Relaxed) {
            let cap = remaining.min(buffer.len() as u64) as usize;
            let count = source.read(&mut buffer[..cap])?;
            if count == 0 { break; }
            socket.write_all(&buffer[..count])?;
            remaining -= count as u64;
        }
    }
    Ok(())
}

fn reply(socket: &mut TcpStream, status: &str) -> anyhow::Result<()> {
    write!(socket, "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
    Ok(())
}

fn byte_range(header: Option<&str>, total: u64) -> Option<(u64, u64)> {
    let last = total.checked_sub(1)?;
    let Some(header) = header else { return Some((0, last)); };
    let (start, end) = header.strip_prefix("bytes=")?.split_once('-')?;
    if start.is_empty() {
        let count = end.parse::<u64>().ok()?.min(total);
        return (count > 0).then_some((total - count, last));
    }
    let start = start.parse::<u64>().ok()?;
    let end = if end.is_empty() { last } else { end.parse::<u64>().ok()?.min(last) };
    (start <= end && start < total).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn receiver_ranges_support_seeking_suffixes_and_reject_invalid_requests() {
        assert_eq!(byte_range(None, 100), Some((0, 99)));
        assert_eq!(byte_range(Some("bytes=10-19"), 100), Some((10, 19)));
        assert_eq!(byte_range(Some("bytes=70-"), 100), Some((70, 99)));
        assert_eq!(byte_range(Some("bytes=-8"), 100), Some((92, 99)));
        assert_eq!(byte_range(Some("bytes=90-200"), 100), Some((90, 99)));
        for range in ["bytes=100-", "bytes=20-10", "bytes=0-5,8-9", "items=1-2", "bytes=-0"] {
            assert_eq!(byte_range(Some(range), 100), None, "{range}");
        }
        assert_eq!(byte_range(None, 0), None);
    }

    #[test]
    fn receiver_can_read_seek_and_get_artwork_without_access_to_other_files() {
        let shared = Shared::from_bytes(b"0123456789".to_vec(), 120_000, None);
        let server = Server::start(shared, "audio/mp4".into(), Some((b"cover".to_vec(), "image/png".into())), "127.0.0.1".parse().unwrap()).unwrap();
        let address = server.base.strip_prefix("http://").unwrap();
        let request = |path: &str, headers: &str, head: bool| {
            let mut stream = TcpStream::connect(address).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            write!(stream, "{} {path} HTTP/1.1\r\nHost: localhost\r\n{headers}\r\n", if head { "HEAD" } else { "GET" }).unwrap();
            let mut reply = String::new();
            stream.read_to_string(&mut reply).unwrap();
            reply
        };
        let full = request("/media", "", false);
        assert!(full.starts_with("HTTP/1.1 200"));
        assert!(full.ends_with("0123456789"));
        let seek = request("/media", "Range: bytes=4-6\r\n", false);
        assert!(seek.starts_with("HTTP/1.1 206"));
        assert!(seek.contains("Content-Range: bytes 4-6/10"));
        assert!(seek.ends_with("456"));
        let head = request("/media", "", true);
        assert!(head.contains("Content-Length: 10"));
        assert!(head.ends_with("\r\n\r\n"));
        assert!(request("/artwork", "", false).ends_with("cover"));
        assert!(request("/../../app.ron", "", false).starts_with("HTTP/1.1 404"));
        assert!(request("/media", "Range: bytes=100-\r\n", false).starts_with("HTTP/1.1 416"));
    }
}
