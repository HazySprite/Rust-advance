// บทที่ 16: Lock-Free Data Structures, SpinLock และ False Sharing Prevention
//
// ต่อยอดจากบทที่ 15 (Atomics & Memory Ordering) มาสร้างโครงสร้างข้อมูลระดับ Systems จริง ๆ:
// 1. **SpinLock<T>** พร้อม RAII `SpinGuard<'a, T>` (`UnsafeCell` + `AtomicBool` + `Acquire`/`Release`)
// 2. **CachePadded<T>** (`#[repr(align(64))]`) — ป้องกัน **False Sharing** บน CPU Cache Line!
// 3. **Lock-Free SPSC Ring Buffer** (Single-Producer, Single-Consumer Queue)
//    — ไม่มี Mutex ไม่มี syscall แค่ atomic load/store แบบ Acquire/Release! (ใช้จริงใน audio/network/trading)
// 4. สรุปแนวคิด **ABA Problem** และทำไม lock-free memory reclamation ถึงต้องใช้ Epoch / Hazard Pointers

use std::cell::UnsafeCell;
use std::mem::MaybeUninit;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

fn main() {
    println!("=== 1. Custom SpinLock<T> พร้อม RAII Guard ===");
    spinlock_demo();

    println!("\n=== 2. CachePadded<T> ป้องกัน False Sharing ===");
    false_sharing_layout_demo();

    println!("\n=== 3. Lock-Free SPSC Ring Buffer (Zero-Mutex Queue) ===");
    spsc_ring_buffer_demo();
}

// ---------------------------------------------------------------------------
// 1. `SpinLock<T>` — Mutex ฉบับสร้างเองด้วย AtomicBool + UnsafeCell
// ---------------------------------------------------------------------------
// การทำงาน:
// - `lock()`: พยายามเปลี่ยน `locked` จาก `false` -> `true` ด้วย `Acquire`
//   ถ้ายังเป็น `true` ให้วน spin พร้อมเรียก `std::hint::spin_loop()` (ลดไฟ/บอก CPU hyperthreading)
// - `Drop for SpinGuard`: ตั้ง `locked = false` ด้วย `Release`
//   -> สร้าง Happens-Before: ทุกการแก้ข้อมูลภายใน lock จะมองเห็นโดย thread ถัดไปที่ได้ lock!

pub struct SpinLock<T> {
    locked: AtomicBool,
    data: UnsafeCell<T>,
}

// SAFETY: SpinLock ป้องกันไม่ให้เข้าถึง `T` พร้อมกันเกิน 1 thread เสมอ
// หาก `T: Send` การย้าย/เข้าถึงทีละ thread จึงปลอดภัย
unsafe impl<T: Send> Sync for SpinLock<T> {}
unsafe impl<T: Send> Send for SpinLock<T> {}

pub struct SpinGuard<'a, T> {
    lock: &'a SpinLock<T>,
}

impl<T> SpinLock<T> {
    pub const fn new(data: T) -> Self {
        Self {
            locked: AtomicBool::new(false),
            data: UnsafeCell::new(data),
        }
    }

    pub fn lock(&self) -> SpinGuard<'_, T> {
        // Test-and-Test-and-Set (TTAS): อ่านแบบ Relaxed ก่อนเพื่อลด cache line bouncing!
        while self
            .locked
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            while self.locked.load(Ordering::Relaxed) {
                std::hint::spin_loop();
            }
        }
        SpinGuard { lock: self }
    }
}

impl<T> Deref for SpinGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        // SAFETY: `SpinGuard` มีอยู่ได้เฉพาะเมื่อ thread นี้ถือสิทธิ์ lock แต่เพียงผู้เดียว
        unsafe { &*self.lock.data.get() }
    }
}

impl<T> DerefMut for SpinGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: `SpinGuard` ถือสิทธิ์ exclusive และรับ `&mut self`
        unsafe { &mut *self.lock.data.get() }
    }
}

impl<T> Drop for SpinGuard<'_, T> {
    fn drop(&mut self) {
        // Release: เผยแพร่การเปลี่ยนแปลงทั้งหมดใน `data` ให้ thread ถัดไปที่จะ Acquire เห็นครบถ้วน
        self.lock.locked.store(false, Ordering::Release);
    }
}

fn spinlock_demo() {
    let lock = SpinLock::new(Vec::new());
    thread::scope(|s| {
        for t in 0..4 {
            let lock_ref = &lock;
            s.spawn(move || {
                for i in 0..25 {
                    lock_ref.lock().push((t, i));
                }
            });
        }
    });
    println!(
        "จำนวนสมาชิกที่ push ผ่าน SpinLock = {} (ต้องเท่ากับ 100)",
        lock.lock().len()
    );
}

// ---------------------------------------------------------------------------
// 2. `CachePadded<T>` — ป้องกัน False Sharing
// ---------------------------------------------------------------------------
// CPU อ่าน/เขียน RAM ทีละ **Cache Line** (ปกติ 64 bytes หรือ 128 bytes บน Apple Silicon)
// ถ้า `head` (producer เขียน) กับ `tail` (consumer เขียน) อยู่ติดกันใน cache line เดียวกัน
// ทุกครั้งที่ core 1 เขียน `head`, cache line ของ core 2 จะถูก invalidate ทั้งเส้น -> ช้าลง 5–10 เท่า!
// วิธีแก้: ใช้ `#[repr(align(64))]` แยกให้อยู่คนละ cache line!

#[repr(align(64))]
struct CachePadded<T>(T);

fn false_sharing_layout_demo() {
    struct SharedCounters {
        producer_idx: CachePadded<AtomicUsize>,
        consumer_idx: CachePadded<AtomicUsize>,
    }

    let offset_prod = std::mem::offset_of!(SharedCounters, producer_idx);
    let offset_cons = std::mem::offset_of!(SharedCounters, consumer_idx);
    println!(
        "offset producer_idx = {offset_prod}, offset consumer_idx = {offset_cons} (ห่างกัน >= 64 bytes ป้องกัน False Sharing!)"
    );
}

// ---------------------------------------------------------------------------
// 3. Lock-Free SPSC (Single-Producer, Single-Consumer) Ring Buffer
// ---------------------------------------------------------------------------
// ออกแบบให้มีแค่ 1 Producer (`Sender`) และ 1 Consumer (`Receiver`)
// - Producer เป็นเจ้าของสิทธิ์เขียน `tail` เท่านั้น และอ่าน `head` แบบ Acquire
// - Consumer เป็นเจ้าของสิทธิ์เขียน `head` เท่านั้น และอ่าน `tail` แบบ Acquire
// - ใช้ capacity ที่เป็น power of two (`N`) เพื่อ wrap index ด้วย `idx & (N - 1)`
// - ปล่อยให้ index เพิ่มขึ้นเรื่อย ๆ (wrapping_add) เพื่อแยกแยะ "ว่าง" (`head == tail`)
//   กับ "เต็ม" (`tail.wrapping_sub(head) == N`) ได้ครบทุกช่อง N ช่อง!

struct SpscInner<T, const N: usize> {
    head: CachePadded<AtomicUsize>, // Consumer เขียน, Producer อ่าน
    tail: CachePadded<AtomicUsize>, // Producer เขียน, Consumer อ่าน
    buffer: [UnsafeCell<MaybeUninit<T>>; N],
}

// SAFETY: การแยกเป็น `SpscProducer` และ `SpscConsumer` อย่างละ 1 ตัว รับประกันว่า:
// - Producer แตะเฉพาะช่องที่ `tail` (ยังว่างอยู่)
// - Consumer แตะเฉพาะช่องที่ `head` (ถูกเขียนเสร็จและ publish ด้วย Release แล้ว)
// - ไม่มีทางเข้าถึง slot เดียวกันพร้อมกัน!
unsafe impl<T: Send, const N: usize> Sync for SpscInner<T, N> {}

impl<T, const N: usize> Drop for SpscInner<T, N> {
    fn drop(&mut self) {
        let head = *self.head.0.get_mut();
        let tail = *self.tail.0.get_mut();
        let mut idx = head;
        while idx != tail {
            let slot = idx & (N - 1);
            // SAFETY: ทุกช่องในช่วง `head..tail` ถูก initialize ไว้แล้วและยังไม่ถูก pop
            unsafe {
                (*self.buffer[slot].get()).assume_init_drop();
            }
            idx = idx.wrapping_add(1);
        }
    }
}

pub struct SpscProducer<T, const N: usize> {
    inner: std::sync::Arc<SpscInner<T, N>>,
}

pub struct SpscConsumer<T, const N: usize> {
    inner: std::sync::Arc<SpscInner<T, N>>,
}

pub fn spsc_channel<T, const N: usize>() -> (SpscProducer<T, N>, SpscConsumer<T, N>) {
    const {
        assert!(N.is_power_of_two(), "SPSC capacity N ต้องเป็นเลขยกกำลังของ 2");
    }
    let inner = std::sync::Arc::new(SpscInner {
        head: CachePadded(AtomicUsize::new(0)),
        tail: CachePadded(AtomicUsize::new(0)),
        buffer: [const { UnsafeCell::new(MaybeUninit::uninit()) }; N],
    });
    (
        SpscProducer {
            inner: std::sync::Arc::clone(&inner),
        },
        SpscConsumer { inner },
    )
}

impl<T, const N: usize> SpscProducer<T, N> {
    pub fn try_push(&mut self, value: T) -> Result<(), T> {
        let tail = self.inner.tail.0.load(Ordering::Relaxed);
        // Acquire เพื่อรับรองว่าการอ่าน/pop ในช่องเดิมของ Consumer จบก่อนเราจะเขียนทับ
        let head = self.inner.head.0.load(Ordering::Acquire);

        if tail.wrapping_sub(head) == N {
            return Err(value); // คิวเต็ม
        }

        let slot = tail & (N - 1);
        // SAFETY: ช่อง `slot` ว่างอยู่ และมีแค่ `SpscProducer` ตัวเดียวที่เขียนช่องนี้
        unsafe {
            (*self.inner.buffer[slot].get()).write(value);
        }

        // Release: รับประกันว่า `write(value)` เสร็จสมบูรณ์ก่อนที่ Consumer จะเห็น `tail + 1`!
        self.inner
            .tail
            .0
            .store(tail.wrapping_add(1), Ordering::Release);
        Ok(())
    }
}

impl<T, const N: usize> SpscConsumer<T, N> {
    pub fn try_pop(&mut self) -> Option<T> {
        let head = self.inner.head.0.load(Ordering::Relaxed);
        // Acquire: รับประกันว่าจะเห็นข้อมูลที่ Producer เขียนไว้ก่อน Release `tail`
        let tail = self.inner.tail.0.load(Ordering::Acquire);

        if head == tail {
            return None; // คิวว่าง
        }

        let slot = head & (N - 1);
        // SAFETY: ช่อง `slot` ถูก Producer เขียนครบแล้ว และมีแค่ `SpscConsumer` ตัวเดียวที่อ่าน
        let value = unsafe { (*self.inner.buffer[slot].get()).assume_init_read() };

        // Release: บอก Producer ว่าอ่านเสร็จแล้ว ช่องนี้พร้อมให้เขียนทับใหม่ได้
        self.inner
            .head
            .0
            .store(head.wrapping_add(1), Ordering::Release);
        Some(value)
    }
}

fn spsc_ring_buffer_demo() {
    let (mut prod, mut cons) = spsc_channel::<u64, 64>();
    let total = 10_000_u64;

    let sender = thread::spawn(move || {
        for i in 1..=total {
            while prod.try_push(i).is_err() {
                std::hint::spin_loop();
            }
        }
    });

    let mut sum = 0_u64;
    let mut count = 0_u64;
    while count < total {
        if let Some(v) = cons.try_pop() {
            sum += v;
            count += 1;
        } else {
            std::hint::spin_loop();
        }
    }
    sender.join().unwrap();

    let expected = total * (total + 1) / 2;
    assert_eq!(sum, expected);
    println!("ส่งข้อมูลผ่าน Lock-Free SPSC Ring Buffer ครบ {total} รายการ! sum = {sum}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_spinlock_mutual_exclusion() {
        let counter = SpinLock::new(0_usize);
        thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    for _ in 0..5_000 {
                        *counter.lock() += 1;
                    }
                });
            }
        });
        assert_eq!(*counter.lock(), 20_000);
    }

    #[test]
    fn test_spsc_handles_non_copy_strings_and_drop() {
        let (mut prod, mut cons) = spsc_channel::<String, 4>();
        for i in 0..4 {
            assert!(prod.try_push(format!("msg-{i}")).is_ok());
        }
        assert!(prod.try_push("overflow".into()).is_err());
        assert_eq!(cons.try_pop().as_deref(), Some("msg-0"));
        assert_eq!(cons.try_pop().as_deref(), Some("msg-1"));
        // ที่เหลือ 2 ตัว ("msg-2", "msg-3") จะถูก drop อย่างสะอาดเมื่อ channel ถูก drop!
    }
}
