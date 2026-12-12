use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::error::ServerError;
use crate::pool::ThreadPool;
use crate::protocol::{Command, parse_command};
use crate::store::ShardedStore;

/// จัดการ 1 TCP Connection (อ่านทีละบรรทัด -> parse แบบ Zero-Copy -> execute -> ตอบกลับ)
fn handle_client(stream: TcpStream, store: Arc<ShardedStore>) {
    let mut writer = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };
    let mut reader = BufReader::new(stream);
    // Reuse line buffer เดิมทุกรอบเพื่อหลีกเลี่ยง heap allocation ซ้ำ ๆ (บท 23!)
    let mut line = String::with_capacity(256);

    loop {
        line.clear();
        let bytes_read = match reader.read_line(&mut line) {
            Ok(0) => break, // client ปิดการเชื่อมต่อ (EOF)
            Ok(n) => n,
            Err(_) => break,
        };
        if bytes_read == 0 {
            break;
        }

        let response = match parse_command(&line) {
            Ok(Command::Ping) => "PONG\n".to_string(),
            Ok(Command::Set {
                key,
                value,
                ttl_secs,
            }) => {
                store.set(
                    key.to_string(),
                    value.to_string(),
                    ttl_secs.map(Duration::from_secs),
                );
                "OK\n".to_string()
            }
            Ok(Command::Get { key }) => match store.get(key) {
                Some(val) => format!("VALUE {val}\n"),
                None => "NIL\n".to_string(),
            },
            Ok(Command::Del { key }) => {
                if store.del(key) {
                    "DELETED 1\n".to_string()
                } else {
                    "DELETED 0\n".to_string()
                }
            }
            Ok(Command::Keys) => {
                let keys = store.keys();
                if keys.is_empty() {
                    "KEYS (empty)\n".to_string()
                } else {
                    format!("KEYS {}\n", keys.join(","))
                }
            }
            Ok(Command::Stats) => {
                let m = store.metrics();
                format!(
                    "STATS gets={} sets={} dels={} hits={} misses={}\n",
                    m.gets, m.sets, m.dels, m.hits, m.misses
                )
            }
            Ok(Command::Quit) => {
                let _ = writer.write_all(b"BYE\n");
                let _ = writer.flush();
                break;
            }
            Err(err) => format!("ERR {err}\n"),
        };

        if writer.write_all(response.as_bytes()).is_err() || writer.flush().is_err() {
            break;
        }
    }
}

/// Handle สำหรับควบคุม Server ที่รันอยู่บน background thread (รองรับ Graceful Shutdown)
pub struct ServerHandle {
    addr: SocketAddr,
    shutdown_flag: Arc<AtomicBool>,
    store: Arc<ShardedStore>,
    accept_thread: Option<JoinHandle<()>>,
}

impl ServerHandle {
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn store(&self) -> &Arc<ShardedStore> {
        &self.store
    }

    pub fn shutdown(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        if !self.shutdown_flag.swap(true, Ordering::AcqRel) {
            // ปลุก `listener.accept()` ที่อาจกำลังรออยู่ด้วยการเชื่อมต่อ loopback สั้น ๆ
            let _ = TcpStream::connect(self.addr);
        }
        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

/// สตาร์ท Concurrent Sharded KV TCP Server
///
/// ส่ง `"127.0.0.1:0"` เพื่อให้ OS เลือกพอร์ตว่างอัตโนมัติ (เหมาะมากกับ integration test และ demo)
pub fn start_server(bind_addr: &str, worker_threads: usize) -> Result<ServerHandle, ServerError> {
    let listener = TcpListener::bind(bind_addr)?;
    let addr = listener.local_addr()?;
    let store = Arc::new(ShardedStore::new());
    let shutdown_flag = Arc::new(AtomicBool::new(false));

    let store_for_loop = Arc::clone(&store);
    let flag_for_loop = Arc::clone(&shutdown_flag);

    let accept_thread = thread::Builder::new()
        .name("kv-accept-loop".into())
        .spawn(move || {
            let pool = ThreadPool::new(worker_threads);
            for incoming in listener.incoming() {
                if flag_for_loop.load(Ordering::Acquire) {
                    break;
                }
                if let Ok(stream) = incoming {
                    let s = Arc::clone(&store_for_loop);
                    let _ = pool.execute(move || handle_client(stream, s));
                }
            }
            // เมื่อหลุดจาก loop -> `pool` ถูก drop -> join ทุก worker ให้จบงานอย่างสง่างาม!
        })?;

    Ok(ServerHandle {
        addr,
        shutdown_flag,
        store,
        accept_thread: Some(accept_thread),
    })
}
