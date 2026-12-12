use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use crate::error::ServerError;

type Job = Box<dyn FnOnce() + Send + 'static>;

/// Custom Fixed-Size ThreadPool พร้อม Graceful Shutdown ผ่าน RAII `Drop` (บท 05, 14, 22)
pub struct ThreadPool {
    workers: Vec<Option<JoinHandle<()>>>,
    sender: Option<Sender<Job>>,
}

impl ThreadPool {
    pub fn new(size: usize) -> Self {
        assert!(size > 0, "ThreadPool size ต้องมากกว่า 0");
        let (sender, receiver) = mpsc::channel::<Job>();
        let shared_rx = Arc::new(Mutex::new(receiver));

        let mut workers = Vec::with_capacity(size);
        for id in 0..size {
            let rx = Arc::clone(&shared_rx);
            let handle = thread::Builder::new()
                .name(format!("kv-worker-{id}"))
                .spawn(move || {
                    loop {
                        // จำกัด scope ของ MutexGuard ให้ปล่อย lock ทันทีที่ได้งาน
                        // เพื่อไม่ให้บล็อก worker ตัวอื่นขณะรัน `job()`!
                        let message = rx.lock().unwrap_or_else(|e| e.into_inner()).recv();
                        match message {
                            Ok(job) => job(),
                            // Sender ถูก drop -> ปิด worker อย่างสง่างาม
                            Err(_) => break,
                        }
                    }
                })
                .expect("failed to spawn worker thread");
            workers.push(Some(handle));
        }

        Self {
            workers,
            sender: Some(sender),
        }
    }

    pub fn execute<F>(&self, job: F) -> Result<(), ServerError>
    where
        F: FnOnce() + Send + 'static,
    {
        let sender = self.sender.as_ref().ok_or(ServerError::PoolClosed)?;
        sender
            .send(Box::new(job))
            .map_err(|_| ServerError::PoolClosed)
    }
}

impl Drop for ThreadPool {
    fn drop(&mut self) {
        // 1) Drop sender เพื่อส่งสัญญาณปิดช่องทางให้ทุก worker ออกจาก loop
        drop(self.sender.take());
        // 2) รอให้ทุก worker ทำงานที่ค้างอยู่ให้จบก่อนปิดโปรแกรม (Graceful Shutdown)
        for slot in &mut self.workers {
            if let Some(handle) = slot.take() {
                let _ = handle.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn test_thread_pool_executes_all_jobs_before_drop() {
        let done = Arc::new(AtomicUsize::new(0));
        {
            let pool = ThreadPool::new(4);
            for _ in 0..32 {
                let d = Arc::clone(&done);
                pool.execute(move || {
                    d.fetch_add(1, Ordering::Relaxed);
                })
                .unwrap();
            }
        } // Drop ต้อง join ทุก worker จนครบ!
        assert_eq!(done.load(Ordering::Acquire), 32);
    }
}
