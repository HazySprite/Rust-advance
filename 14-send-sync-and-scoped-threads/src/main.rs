// บทที่ 14: `Send` & `Sync`, Scoped Threads (`thread::scope`), `RwLock`, `Condvar` และ `Barrier`
//
// ระบบ "Fearless Concurrency" ของ Rust ไม่ใช่ magic ใน compiler แต่สร้างจาก
// 2 Auto Traits เล็ก ๆ เท่านั้น:
// - `Send`: โอน ownership ข้าม thread ได้ปลอดภัย
// - `Sync`: แชร์ reference (`&T`) ข้ามหลาย thread พร้อมกันได้ปลอดภัย (`T: Sync` <=> `&T: Send`)
//
// ในบทนี้เราจะได้เรียนรู้:
// 1. ตรวจสอบ `Send` / `Sync` ตอน compile time ด้วย static assertion
// 2. `std::thread::scope` — ยืมข้อมูลบน stack (`&[T]` / `&mut [T]`) ข้าม thread ได้โดยไม่ต้อง `Arc`!
// 3. `RwLock<T>` — อ่านพร้อมกันได้หลาย thread, เขียนได้ทีละ thread
// 4. `Condvar` — สั่ง thread นอนรอเงื่อนไขโดยไม่กิน CPU (แทน busy-spin)
// 5. `Barrier` — นัดให้หลาย thread รอจนพร้อมกันก่อนเริ่มเฟสถัดไป
// 6. การรับมือกับ Mutex Poisoning

use std::collections::VecDeque;
use std::sync::{Arc, Barrier, Condvar, Mutex, RwLock};
use std::thread;

fn main() {
    println!("=== 1. ตรวจ Send / Sync ตอน Compile Time ===");
    send_sync_assertions();

    println!("\n=== 2. Scoped Threads (std::thread::scope) — Parallel Map ไม่ต้องใช้ Arc ===");
    scoped_threads_demo();

    println!("\n=== 3. RwLock<T> (Multiple Readers / Single Writer) ===");
    rwlock_demo();

    println!("\n=== 4. Condvar — Bounded Blocking Queue (Producer-Consumer) ===");
    condvar_queue_demo();

    println!("\n=== 5. Barrier & Mutex Poisoning Recovery ===");
    barrier_and_poison_demo();
}

// ---------------------------------------------------------------------------
// 1. Static Assertions สำหรับ `Send` และ `Sync`
// ---------------------------------------------------------------------------
// ตัวอย่างที่สำคัญมาก:
// - `Rc<T>`      -> ไม่ Send, ไม่ Sync (refcount ไม่ใช่ atomic)
// - `Cell<T>` / `RefCell<T>` -> Send (ถ้า T: Send) แต่ **ไม่ Sync** (ห้ามแชร์ &Cell ข้าม thread)
// - `Mutex<T>`   -> Sync (ถ้า T: Send! ทำให้ `Mutex<RefCell<T>>` แชร์ข้าม thread ได้!)
// - `Arc<T>`     -> Send + Sync ก็ต่อเมื่อ `T: Send + Sync`

fn assert_send<T: Send>() {}
fn assert_sync<T: Sync>() {}

fn send_sync_assertions() {
    assert_send::<String>();
    assert_sync::<String>();
    assert_send::<Arc<Mutex<Vec<i32>>>>();
    assert_sync::<Arc<RwLock<String>>>();
    // assert_send::<std::rc::Rc<i32>>();        // ❌ Compile Error!
    // assert_sync::<std::cell::RefCell<i32>>(); // ❌ Compile Error!
    println!("ผ่าน compile-time check: String, Arc<Mutex<...>>, Arc<RwLock<...>> เป็น Send + Sync!");
}

// ---------------------------------------------------------------------------
// 2. Scoped Threads (`std::thread::scope`)
// ---------------------------------------------------------------------------
// `thread::spawn` บังคับ closure ต้องเป็น `'static` (จึงต้องย้าย ownership หรือใช้ Arc)
// แต่ `thread::scope` รับประกันว่าทุก thread ที่ spawn ข้างในจะ `join()` จบก่อนออกจาก scope
// ดังนั้น thread ลูกจึงยืมตัวแปรบน stack ของ main thread ได้ตรง ๆ (ทั้ง `&` และ `&mut` แบบ disjoint)!

fn parallel_scale_in_place(data: &mut [i64], factor: i64, workers: usize) {
    let workers = workers.max(1);
    let chunk_size = data.len().div_ceil(workers).max(1);

    thread::scope(|s| {
        // แบ่ง `&mut [i64]` ออกเป็นชิ้นที่ไม่ทับซ้อนกัน แล้วส่งให้แต่ละ thread แก้พร้อมกัน!
        for chunk in data.chunks_mut(chunk_size) {
            s.spawn(move || {
                for x in chunk {
                    *x *= factor;
                }
            });
        }
    }); // ทุก thread ถูก join() อัตโนมัติตรงนี้ก่อนคืน borrow ของ `data`!
}

fn scoped_threads_demo() {
    let mut numbers: Vec<i64> = (1..=12).collect();
    parallel_scale_in_place(&mut numbers, 10, 4);
    println!("หลัง parallel_scale_in_place (*10 ด้วย 4 threads): {numbers:?}");
}

// ---------------------------------------------------------------------------
// 3. `RwLock<T>` — อ่านพร้อมกันได้หลาย thread
// ---------------------------------------------------------------------------

fn rwlock_demo() {
    let config = RwLock::new(vec!["feature_a", "feature_b"]);

    thread::scope(|s| {
        // Reader 3 ตัวอ่านพร้อมกันได้โดยไม่บล็อกกันเอง
        for id in 0..3 {
            let cfg = &config;
            s.spawn(move || {
                let guard = cfg.read().expect("rwlock read");
                println!("  reader #{id} อ่าน config: {:?}", *guard);
            });
        }
    });

    // Writer ขอล็อกแบบ exclusive
    {
        let mut guard = config.write().expect("rwlock write");
        guard.push("feature_c");
    }
    println!("หลัง writer อัปเดต: {:?}", *config.read().unwrap());
}

// ---------------------------------------------------------------------------
// 4. `Condvar` — Bounded Producer-Consumer Queue
// ---------------------------------------------------------------------------
// กฎทองของ Condvar: ต้องเช็คเงื่อนไขใน `while` loop เสมอ (ไม่ใช่ `if`)
// เพราะ OS อาจเกิด **Spurious Wakeup** (ตื่นขึ้นมาเองแม้เงื่อนไขยังไม่เป็นจริง!)

struct BoundedQueue<T> {
    buf: Mutex<VecDeque<T>>,
    not_empty: Condvar,
    not_full: Condvar,
    capacity: usize,
}

impl<T> BoundedQueue<T> {
    fn new(capacity: usize) -> Self {
        assert!(capacity > 0);
        Self {
            buf: Mutex::new(VecDeque::with_capacity(capacity)),
            not_empty: Condvar::new(),
            not_full: Condvar::new(),
            capacity,
        }
    }

    fn push(&self, item: T) {
        let mut guard = self.buf.lock().unwrap();
        while guard.len() == self.capacity {
            // ปล่อย lock ชั่วคราวแล้วนอนรอจนกว่าจะมีที่ว่าง
            guard = self.not_full.wait(guard).unwrap();
        }
        guard.push_back(item);
        self.not_empty.notify_one();
    }

    fn pop(&self) -> T {
        let mut guard = self.buf.lock().unwrap();
        while guard.is_empty() {
            guard = self.not_empty.wait(guard).unwrap();
        }
        let item = guard.pop_front().unwrap();
        self.not_full.notify_one();
        item
    }
}

fn condvar_queue_demo() {
    let q = Arc::new(BoundedQueue::new(2));
    let q_prod = Arc::clone(&q);

    let producer = thread::spawn(move || {
        for i in 1..=5 {
            q_prod.push(i * 10);
        }
    });

    let mut received = Vec::new();
    for _ in 0..5 {
        received.push(q.pop());
    }
    producer.join().unwrap();
    println!("รับงานผ่าน BoundedQueue ครบ: {received:?}");
}

// ---------------------------------------------------------------------------
// 5. `Barrier` และ การกู้คืนจาก Mutex Poisoning
// ---------------------------------------------------------------------------
// ถ้า thread หนึ่ง panic ขณะถือ MutexLock อยู่ Mutex จะติดสถานะ "Poisoned"
// เพื่อเตือน thread อื่นว่าข้อมูลข้างในอาจอยู่ในสถานะครึ่ง ๆ กลาง ๆ
// เราเลือกกู้คืนด้วย `.unwrap_or_else(|e| e.into_inner())` ได้ถ้ามั่นใจว่าจัดการ state ได้

fn barrier_and_poison_demo() {
    let barrier = Barrier::new(3);
    thread::scope(|s| {
        for id in 0..3 {
            let b = &barrier;
            s.spawn(move || {
                // ทุก thread จะมารอพร้อมกันที่ barrier ก่อนเข้าสู่เฟส 2
                let wait_res = b.wait();
                if wait_res.is_leader() {
                    println!("  thread #{id} เป็น leader หลังทุกคนผ่าน Barrier พร้อมกัน!");
                }
            });
        }
    });

    // จำลอง Mutex Poisoning
    let shared = Arc::new(Mutex::new(vec![1, 2, 3]));
    let shared_clone = Arc::clone(&shared);
    let _ = thread::spawn(move || {
        let mut guard = shared_clone.lock().unwrap();
        guard.push(999);
        panic!("จำลอง panic ระหว่างถือ lock");
    })
    .join();

    // lock() จะคืน Err(PoisonError) -> กู้คืนข้อมูลด้วย into_inner()
    let recovered = match shared.lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            println!("  ตรวจพบ Mutex Poisoned! ทำการกู้คืนและล้าง state...");
            poisoned.into_inner()
        }
    };
    println!("ข้อมูลที่กู้คืนมาได้: {:?}", *recovered);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parallel_scale_in_place() {
        let mut data: Vec<i64> = (1..=100).collect();
        parallel_scale_in_place(&mut data, 3, 4);
        assert_eq!(data[0], 3);
        assert_eq!(data[99], 300);
    }

    #[test]
    fn test_bounded_queue_fifo() {
        let q = Arc::new(BoundedQueue::new(3));
        let q2 = Arc::clone(&q);
        let h = thread::spawn(move || {
            for i in 0..20 {
                q2.push(i);
            }
        });
        let got: Vec<i32> = (0..20).map(|_| q.pop()).collect();
        h.join().unwrap();
        assert_eq!(got, (0..20).collect::<Vec<_>>());
    }
}
