// บทที่ 12: Custom Allocators (`GlobalAlloc`) และ Bump / Arena Allocator
//
// ในงาน Systems Programming, Game Engine, Compiler (เช่น `rustc` เอง!) หรือ
// High-Frequency Trading การคุมการจัดสรรหน่วยความจำเป็นหัวใจของความเร็ว
//
// ในบทนี้เราจะได้เรียนรู้:
// 1. `#[global_allocator]` & `GlobalAlloc` — สร้าง **TrackingAllocator** เพื่อนับจำนวนครั้ง
//    และจำนวน byte ที่ทุก `Vec`/`String`/`Box` ในโปรแกรมจองและคืนจริง ๆ!
// 2. **Bump / Arena Allocator** — จองหน่วยความจำแบบ O(1) ด้วยการเลื่อน pointer แค่ครั้งเดียว
//    แล้วคืนทั้งหมดพร้อมกันเมื่อ Arena จบชีวิต (เหมาะกับ Request-Scoped / AST Parsing)
// 3. การคำนวณ Alignment (`align_up`) อย่างถูกต้องเพื่อไม่ให้เกิด Unaligned UB

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

// ---------------------------------------------------------------------------
// 1. Tracking Global Allocator (ห่อ `std::alloc::System` เพื่อนับสถิติ)
// ---------------------------------------------------------------------------

struct TrackingAllocator;

static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static DEALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static LIVE_BYTES: AtomicUsize = AtomicUsize::new(0);

// SAFETY: เรา delegate การจองและคืนหน่วยความจำทั้งหมดไปยัง `std::alloc::System`
// โดยไม่ดัดแปลง pointer หรือ layout เลย ทำเพียงบันทึกตัวเลขผ่าน Atomic เท่านั้น
unsafe impl GlobalAlloc for TrackingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: ส่งต่อเงื่อนไขของ GlobalAlloc ไปยัง System::alloc
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            LIVE_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        DEALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        LIVE_BYTES.fetch_sub(layout.size(), Ordering::Relaxed);
        // SAFETY: `ptr` และ `layout` มาจาก `System::alloc`
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: TrackingAllocator = TrackingAllocator;

fn snapshot_alloc_stats() -> (usize, usize, usize) {
    (
        ALLOC_COUNT.load(Ordering::Relaxed),
        DEALLOC_COUNT.load(Ordering::Relaxed),
        LIVE_BYTES.load(Ordering::Relaxed),
    )
}

fn main() {
    println!("=== 1. Tracking Global Allocator วัดการจอง Heap จริง ===");
    tracking_allocator_demo();

    println!("\n=== 2. Bump / Arena Allocator (O(1) Allocation & Bulk Reset) ===");
    bump_arena_demo();
}

fn tracking_allocator_demo() {
    let (a0, _, b0) = snapshot_alloc_stats();

    {
        // Vec ที่ไม่ได้ระบุ capacity -> grow หลายครั้ง!
        let mut v_grow = Vec::new();
        for i in 0..1000_u64 {
            v_grow.push(i);
        }
        let (a1, _, b1) = snapshot_alloc_stats();
        println!(
            "Vec::new() push 1000 ตัว -> allocs เพิ่ม = {}, live bytes เพิ่ม = {}",
            a1 - a0,
            b1.saturating_sub(b0)
        );
    }

    let (a2, d2, b2) = snapshot_alloc_stats();
    {
        // Vec::with_capacity -> alloc แค่ 1 ครั้งเป๊ะ!
        let mut v_pre = Vec::with_capacity(1000);
        for i in 0..1000_u64 {
            v_pre.push(i);
        }
        let (a3, _, b3) = snapshot_alloc_stats();
        println!(
            "Vec::with_capacity(1000) -> allocs เพิ่ม = {}, live bytes เพิ่ม = {}",
            a3 - a2,
            b3.saturating_sub(b2)
        );
    }
    let (_, d3, _) = snapshot_alloc_stats();
    println!("deallocs รวมหลัง drop: {}", d3 - d2);
}

// ---------------------------------------------------------------------------
// 2. Bump / Arena Allocator (สำหรับ Copy/POD types ใน Fixed Buffer)
// ---------------------------------------------------------------------------
// หลักการ:
// - จองก้อน memory ขนาดใหญ่ไว้ก้อนเดียว (เช่น 4 KB)
// - ทุกครั้งที่เรียก `arena.alloc(val)` แค่ปัด `offset` ขึ้นให้ตรง alignment ของ `T`
//   แล้วเขียนค่าลงไป (O(1) แค่ไม่กี่ CPU instructions!)
// - ห้ามคืนทีละตัว แต่คืนทั้งหมดทีเดียวด้วย `.reset()` หรือตอน drop Arena
//
// หมายเหตุ: ตัวอย่างนี้รับเฉพาะ `T: Copy` เพื่อให้การ `.reset()` โดยไม่รัน Drop ไม่เกิด memory leak

struct BumpArena {
    storage: Box<[u8]>,
    offset: Cell<usize>,
}

impl BumpArena {
    fn with_capacity(bytes: usize) -> Self {
        Self {
            storage: vec![0u8; bytes].into_boxed_slice(),
            offset: Cell::new(0),
        }
    }

    fn used_bytes(&self) -> usize {
        self.offset.get()
    }

    /// จองและวางค่า `value` ลงใน Arena คืน `&mut T` ที่มีอายุผูกกับ `&self` ของ Arena
    /// (ใช้ `&self` ได้เพราะ `offset` เป็น `Cell<usize>` และแต่ละช่องไม่ทับซ้อนกัน!)
    #[allow(clippy::mut_from_ref)]
    fn alloc<T: Copy>(&self, value: T) -> Option<&mut T> {
        let layout = Layout::new::<T>();
        let base = self.storage.as_ptr() as usize;
        let current = base + self.offset.get();

        // ปัด address ขึ้นให้หารด้วย layout.align() ลงตัว (align ต้องเป็น power of two)
        let align = layout.align();
        let aligned = (current + align - 1) & !(align - 1);
        let new_offset = (aligned - base).checked_add(layout.size())?;

        if new_offset > self.storage.len() {
            return None; // พื้นที่ใน Arena ไม่พอ
        }

        self.offset.set(new_offset);
        let slot_ptr = aligned as *mut T;

        // SAFETY:
        // 1. `aligned` หารด้วย `align_of::<T>()` ลงตัว และ `[aligned..aligned+size]` อยู่ใน `self.storage`
        // 2. `self.offset` ขยับเลยช่วงนี้ไปแล้ว ดังนั้นจะไม่มีการแจกพื้นที่ซ้ำทับช่วงนี้จนกว่าจะ `&mut self` (reset)
        // 3. `T: Copy` จึงไม่มีปัญหา drop leak ตอน reset และเราเขียนค่าครบก่อนคืน `&mut T`
        unsafe {
            slot_ptr.write(value);
            Some(&mut *slot_ptr)
        }
    }

    /// รีเซ็ต Arena กลับไปที่ 0 ในเวลา O(1)!
    /// รับ `&mut self` เพื่อบังคับให้ reference ทุกตัวที่ยืมจาก Arena หมดอายุก่อนรีเซ็ต (borrow checker รับรอง!)
    fn reset(&mut self) {
        self.offset.set(0);
    }
}

fn bump_arena_demo() {
    let mut arena = BumpArena::with_capacity(1024);

    let (allocs_before, _, _) = snapshot_alloc_stats();
    {
        let a = arena.alloc(42_u64).unwrap();
        let b = arena.alloc([1_u32, 2, 3, 4]).unwrap();
        let c = arena.alloc(true).unwrap();
        *a += 8;
        println!("allocated in arena: a={a}, b={b:?}, c={c}");
        println!("used_bytes = {} / 1024", arena.used_bytes());
    }
    let (allocs_after, _, _) = snapshot_alloc_stats();
    println!(
        "Global heap allocs ระหว่างใช้ arena (ไม่รวม println) แทบเป็นศูนย์: delta={}",
        allocs_after - allocs_before
    );

    // รีเซ็ตทั้งหมดใน O(1) — borrow checker บังคับว่า a, b, c ต้องหมดอายุไปแล้ว!
    arena.reset();
    println!("หลัง arena.reset() -> used_bytes = {}", arena.used_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bump_arena_alignment_and_reset() {
        let mut arena = BumpArena::with_capacity(64);
        {
            let byte_ref = arena.alloc(7_u8).unwrap();
            let u64_ref = arena.alloc(0xDEAD_BEEF_u64).unwrap();
            assert_eq!(*byte_ref, 7);
            assert_eq!(*u64_ref, 0xDEAD_BEEF);
            // ตรวจสอบ alignment ของ u64 ว่าหาร 8 ลงตัวจริง
            assert_eq!((u64_ref as *const u64 as usize) % align_of::<u64>(), 0);
        }
        arena.reset();
        assert_eq!(arena.used_bytes(), 0);
        // จองเกินความจุต้องคืน None อย่างปลอดภัย
        assert!(arena.alloc([0u8; 128]).is_none());
    }
}
