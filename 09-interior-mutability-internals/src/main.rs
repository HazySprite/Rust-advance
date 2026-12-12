// บทที่ 09: Interior Mutability Internals — `UnsafeCell`, `Cell`, `RefCell`, `OnceLock` & `LazyLock`
//
// ใน Rust การแปลง `&T` เป็น `&mut T` โดยตรงคือ **Undefined Behavior ทันที**
// ยกเว้นเพียงวิธีเดียวในภาษาที่ถูกกฎหมาย: ผ่าน **`UnsafeCell<T>`**!
// ทุก interior mutability type ใน Rust (`Cell`, `RefCell`, `Mutex`, `RwLock`, `Atomic*`, `OnceLock`)
// ล้วนสร้างทับอยู่บน `UnsafeCell<T>` ทั้งหมด!
//
// ในบทนี้เราจะได้เรียนรู้:
// 1. `Cell<T>` vs `RefCell<T>` — ใช้ต่างกันอย่างไร (Copy/swap ไม่มี runtime panic vs runtime borrow check)
// 2. `OnceCell`, `OnceLock` และ `LazyLock` (Rust 1.80+) — Global / Lazy init ที่ปลอดภัย 100%
// 3. สร้าง **`MyRefCell<T>`** ของเราเองจากศูนย์ด้วย `UnsafeCell<T>` + `Cell<isize>` + RAII Guard (`Drop`)!

use std::cell::{Cell, OnceCell, UnsafeCell};
use std::ops::{Deref, DerefMut};
use std::sync::{LazyLock, OnceLock};

fn main() {
    println!("=== 1. Cell<T> (Zero-Overhead Interior Mutability สำหรับ Copy/Take) ===");
    cell_demo();

    println!("\n=== 2. OnceCell / OnceLock / LazyLock ===");
    once_and_lazy_demo();

    println!("\n=== 3. สร้าง MyRefCell<T> ด้วยมือจาก UnsafeCell<T> ===");
    custom_refcell_demo();
}

// ---------------------------------------------------------------------------
// 1. `Cell<T>`: ไม่มี reference ออกไปข้างนอก -> ไม่มีวัน panic!
// ---------------------------------------------------------------------------
// Cell ไม่เคยแจก `&T` หรือ `&mut T` ออกไป แต่ใช้ `.get()` (copy ออก), `.set()` (เขียนทับ),
// `.replace()`, `.take()` แทน -> จึงไม่มี overhead ของ borrow counter และไม่ panic ตอน runtime!

struct RequestTracker {
    hits: Cell<u64>,
    last_error: Cell<Option<String>>, // แม้ String ไม่ Copy แต่ใช้ .take() / .set() ได้!
}

impl RequestTracker {
    fn new() -> Self {
        Self {
            hits: Cell::new(0),
            last_error: Cell::new(None),
        }
    }

    // สังเกตว่า method รับ `&self` แต่ยังอัปเดตภายในได้!
    fn record_hit(&self) {
        self.hits.set(self.hits.get() + 1);
    }

    fn record_error(&self, msg: String) {
        self.last_error.set(Some(msg));
    }

    fn take_last_error(&self) -> Option<String> {
        self.last_error.take()
    }
}

fn cell_demo() {
    let tracker = RequestTracker::new();
    tracker.record_hit();
    tracker.record_hit();
    tracker.record_error("timeout 504".to_string());
    println!(
        "hits = {}, last_error = {:?}",
        tracker.hits.get(),
        tracker.take_last_error()
    );
    println!("after take, last_error = {:?}", tracker.take_last_error());
}

// ---------------------------------------------------------------------------
// 2. `OnceCell`, `OnceLock` และ `LazyLock`
// ---------------------------------------------------------------------------
// - `OnceCell<T>`: single-threaded initialize ครั้งเดียว (เช่น lazy field ใน struct)
// - `OnceLock<T>`: thread-safe initialize ครั้งเดียว (เหมาะกับ global config ที่รับค่าตอน runtime)
// - `LazyLock<T>`: thread-safe lazy static (แทนที่ crate `once_cell` / `lazy_static` ใน std!)

static GLOBAL_CONFIG: OnceLock<String> = OnceLock::new();

static PRIME_TABLE: LazyLock<Vec<u32>> = LazyLock::new(|| {
    println!("  [LazyLock] กำลังคำนวณจำนวนเฉพาะครั้งแรก...");
    (2..30).filter(|&n| (2..n).all(|d| n % d != 0)).collect()
});

struct ExpensiveReport {
    raw_numbers: Vec<i32>,
    cached_sum: OnceCell<i32>,
}

impl ExpensiveReport {
    fn sum(&self) -> i32 {
        *self.cached_sum.get_or_init(|| {
            println!("  [OnceCell] คำนวณผลรวมครั้งแรกแล้ว cache ไว้...");
            self.raw_numbers.iter().sum()
        })
    }
}

fn once_and_lazy_demo() {
    // OnceLock: ตั้งค่าได้ครั้งเดียว ถ้าตั้งซ้ำจะได้ Err(value)
    GLOBAL_CONFIG.get_or_init(|| "prod-ap-southeast-1".to_string());
    println!("GLOBAL_CONFIG = {:?}", GLOBAL_CONFIG.get());

    // LazyLock: เรียกครั้งแรกจะรัน closure ครั้งต่อไปอ่านตรงเลย
    println!("PRIME_TABLE (ครั้งที่ 1) = {:?}", *PRIME_TABLE);
    println!("PRIME_TABLE (ครั้งที่ 2) = {:?}", *PRIME_TABLE);

    // OnceCell ใน struct (รับ &self แต่ cache ผลลัพธ์ได้!)
    let report = ExpensiveReport {
        raw_numbers: vec![10, 20, 30, 40],
        cached_sum: OnceCell::new(),
    };
    println!("report.sum() ครั้งที่ 1 = {}", report.sum());
    println!("report.sum() ครั้งที่ 2 = {}", report.sum());
}

// ---------------------------------------------------------------------------
// 3. สร้าง `MyRefCell<T>` จากศูนย์ด้วย `UnsafeCell<T>`
// ---------------------------------------------------------------------------
// กฎ borrow state (`state: Cell<isize>`):
//   state ==  0  -> ยังไม่มีใครยืม
//   state >   0  -> มีคนยืมแบบ shared (`&T`) จำนวน `state` คน
//   state == -1  -> มีคนยืมแบบ exclusive (`&mut T`) อยู่ 1 คน
//
// หมายเหตุ: `MyRefCell<T>` ไม่มี `Sync` โดยอัตโนมัติเพราะมี `UnsafeCell<T>`
// จึงปลอดภัย 100% จาก data race ข้าม thread (compiler ห้ามส่ง `&MyRefCell<T>` ข้าม thread!)

struct MyRefCell<T> {
    value: UnsafeCell<T>,
    borrow_state: Cell<isize>,
}

struct MyRef<'a, T> {
    cell: &'a MyRefCell<T>,
}

struct MyRefMut<'a, T> {
    cell: &'a MyRefCell<T>,
}

impl<T> MyRefCell<T> {
    fn new(value: T) -> Self {
        Self {
            value: UnsafeCell::new(value),
            borrow_state: Cell::new(0),
        }
    }

    fn try_borrow(&self) -> Option<MyRef<'_, T>> {
        let state = self.borrow_state.get();
        if state < 0 {
            return None; // กำลังถูก borrow_mut อยู่
        }
        self.borrow_state.set(state + 1);
        Some(MyRef { cell: self })
    }

    fn borrow(&self) -> MyRef<'_, T> {
        self.try_borrow()
            .expect("MyRefCell: already mutably borrowed")
    }

    fn try_borrow_mut(&self) -> Option<MyRefMut<'_, T>> {
        if self.borrow_state.get() != 0 {
            return None; // มีคนยืมอยู่แล้ว (ทั้ง shared หรือ mut)
        }
        self.borrow_state.set(-1);
        Some(MyRefMut { cell: self })
    }

    fn borrow_mut(&self) -> MyRefMut<'_, T> {
        self.try_borrow_mut().expect("MyRefCell: already borrowed")
    }
}

impl<T> Deref for MyRef<'_, T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        // SAFETY: `MyRef` ถูกสร้างได้ก็ต่อเมื่อ `borrow_state > 0`
        // รับประกันว่าไม่มี `MyRefMut` (`&mut T`) อยู่ในขณะนี้
        unsafe { &*self.cell.value.get() }
    }
}

impl<T> Drop for MyRef<'_, T> {
    fn drop(&mut self) {
        self.cell.borrow_state.set(self.cell.borrow_state.get() - 1);
    }
}

impl<T> Deref for MyRefMut<'_, T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        // SAFETY: `MyRefMut` ถือสิทธิ์ exclusive (`borrow_state == -1`)
        unsafe { &*self.cell.value.get() }
    }
}

impl<T> DerefMut for MyRefMut<'_, T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        // SAFETY: `MyRefMut` ถือสิทธิ์ exclusive เพียงผู้เดียว (`borrow_state == -1`)
        // และไม่เคยแจก alias reference อื่นออกไปพร้อมกัน
        unsafe { &mut *self.cell.value.get() }
    }
}

impl<T> Drop for MyRefMut<'_, T> {
    fn drop(&mut self) {
        self.cell.borrow_state.set(0);
    }
}

fn custom_refcell_demo() {
    let cell = MyRefCell::new(vec![1, 2, 3]);

    // ยืมแบบ shared หลายตัวพร้อมกันได้
    {
        let r1 = cell.borrow();
        let r2 = cell.borrow();
        println!("shared borrows พร้อมกัน: r1={:?}, r2={:?}", *r1, *r2);
        // ระหว่างมี shared borrow -> try_borrow_mut ต้องคืน None
        assert!(cell.try_borrow_mut().is_none());
    } // r1, r2 ถูก drop -> borrow_state กลับมาเป็น 0!

    // ตอนนี้ยืมแบบ mutable ได้แล้ว
    {
        let mut w = cell.borrow_mut();
        w.push(4);
        assert!(cell.try_borrow().is_none());
    } // w ถูก drop -> borrow_state กลับมาเป็น 0!

    println!("หลัง borrow_mut เสร็จ: {:?}", *cell.borrow());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_my_refcell_borrowing_rules() {
        let cell = MyRefCell::new(10);
        {
            let a = cell.borrow();
            let b = cell.borrow();
            assert_eq!(*a + *b, 20);
            assert!(cell.try_borrow_mut().is_none());
        }
        {
            let mut m = cell.borrow_mut();
            *m += 5;
            assert!(cell.try_borrow().is_none());
            assert!(cell.try_borrow_mut().is_none());
        }
        assert_eq!(*cell.borrow(), 15);
    }

    #[test]
    #[should_panic(expected = "already mutably borrowed")]
    fn test_my_refcell_panics_on_conflicting_borrow() {
        let cell = MyRefCell::new(1);
        let _m = cell.borrow_mut();
        let _r = cell.borrow();
    }

    #[test]
    fn test_once_cell_caching() {
        let report = ExpensiveReport {
            raw_numbers: vec![1, 2, 3],
            cached_sum: OnceCell::new(),
        };
        assert_eq!(report.sum(), 6);
        assert_eq!(report.sum(), 6);
    }
}
