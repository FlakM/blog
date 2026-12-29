use std::{
    env,
    io::{self, ErrorKind, Read, Write},
    net::{Shutdown, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const PROBE: u8 = b'p';
const BULK: u8 = b'b';

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("server") => serve(&required(&mut args, "address")?)?,
        Some("client") => {
            let address = required(&mut args, "address")?;
            let mut seconds = 10;
            let mut bulk_streams = 0;

            while let Some(option) = args.next() {
                match option.as_str() {
                    "--seconds" => seconds = required(&mut args, "seconds")?.parse()?,
                    "--bulk" => bulk_streams = required(&mut args, "stream count")?.parse()?,
                    _ => return Err(invalid(format!("unknown option: {option}"))),
                }
            }

            measure(&address, Duration::from_secs(seconds), bulk_streams)?;
        }
        _ => {
            return Err(invalid(
                "usage: network-saturation server <address> | client <address> [--seconds N] [--bulk N]",
            ));
        }
    }
    Ok(())
}

fn required(args: &mut impl Iterator<Item = String>, name: &str) -> io::Result<String> {
    args.next()
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, format!("missing {name}")))
}

fn invalid(message: impl Into<String>) -> Box<dyn std::error::Error> {
    Box::new(io::Error::new(ErrorKind::InvalidInput, message.into()))
}

fn serve(address: &str) -> io::Result<()> {
    let listener = TcpListener::bind(address)?;
    eprintln!("listening on {address}");

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                thread::spawn(move || {
                    if let Err(error) = handle(stream) {
                        eprintln!("connection closed: {error}");
                    }
                });
            }
            Err(error) => eprintln!("accept failed: {error}"),
        }
    }
    Ok(())
}

fn handle(mut stream: TcpStream) -> io::Result<()> {
    stream.set_nodelay(true)?;
    let mut mode = [0];
    stream.read_exact(&mut mode)?;

    match mode[0] {
        PROBE => loop {
            stream.write_all(&[PROBE])?;
            stream.read_exact(&mut mode)?;
            if mode[0] != PROBE {
                return Err(io::Error::new(ErrorKind::InvalidData, "invalid probe"));
            }
        },
        BULK => {
            let block = [0; 64 * 1024];
            loop {
                stream.write_all(&block)?;
            }
        }
        _ => Err(io::Error::new(
            ErrorKind::InvalidData,
            "unknown connection mode",
        )),
    }
}

fn measure(address: &str, duration: Duration, bulk_streams: usize) -> io::Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    let bulk_bytes = Arc::new(AtomicU64::new(0));
    let bulk = (0..bulk_streams)
        .map(|_| spawn_bulk(address.to_owned(), stop.clone(), bulk_bytes.clone()))
        .collect::<Vec<_>>();

    if bulk_streams > 0 {
        thread::sleep(Duration::from_millis(200));
        bulk_bytes.store(0, Ordering::Relaxed);
    }

    let mut probe = TcpStream::connect(address)?;
    probe.set_nodelay(true)?;
    probe.set_read_timeout(Some(Duration::from_secs(1)))?;
    probe.set_write_timeout(Some(Duration::from_secs(1)))?;

    let deadline = Instant::now() + duration;
    let mut latencies = Vec::new();
    let mut reply = [0];
    while Instant::now() < deadline {
        let started = Instant::now();
        probe.write_all(&[PROBE])?;
        probe.read_exact(&mut reply)?;
        latencies.push(started.elapsed());
        thread::sleep(Duration::from_millis(10));
    }

    stop.store(true, Ordering::Relaxed);
    probe.shutdown(Shutdown::Both)?;
    for handle in bulk {
        handle.join().expect("bulk thread panicked")?;
    }

    latencies.sort_unstable();
    let megabits =
        bulk_bytes.load(Ordering::Relaxed) as f64 * 8.0 / duration.as_secs_f64() / 1_000_000.0;
    println!(
        "requests={} p50={:.3}ms p99={:.3}ms max={:.3}ms bulk={megabits:.1}Mbit/s",
        latencies.len(),
        millis(percentile(&latencies, 50)),
        millis(percentile(&latencies, 99)),
        millis(*latencies.last().unwrap_or(&Duration::ZERO)),
    );
    Ok(())
}

fn spawn_bulk(
    address: String,
    stop: Arc<AtomicBool>,
    bytes: Arc<AtomicU64>,
) -> thread::JoinHandle<io::Result<()>> {
    thread::spawn(move || {
        let mut stream = TcpStream::connect(address)?;
        stream.write_all(&[BULK])?;
        stream.set_read_timeout(Some(Duration::from_millis(100)))?;
        let mut buffer = [0; 64 * 1024];

        while !stop.load(Ordering::Relaxed) {
            match stream.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    bytes.fetch_add(read as u64, Ordering::Relaxed);
                }
                Err(error)
                    if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    })
}

fn percentile(sorted: &[Duration], percentile: usize) -> Duration {
    sorted
        .get((sorted.len().saturating_sub(1) * percentile) / 100)
        .copied()
        .unwrap_or_default()
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_nearest_rank_percentiles() {
        let samples = (1..=100).map(Duration::from_millis).collect::<Vec<_>>();
        assert_eq!(percentile(&samples, 50), Duration::from_millis(50));
        assert_eq!(percentile(&samples, 99), Duration::from_millis(99));
    }
}
