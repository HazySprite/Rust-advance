// บทที่ 11: Custom Smart Pointers, `Deref`/`Drop` และสร้าง `MyVec<T>` จากศูนย์
//
// วิธีที่ดีที่สุดในการเข้าใจ `Vec<T>`, `Box<T>` และ `Drop` ของ Rustonomicon
// คือการลงมือสร้าง `MyVec<T>` เองด้วย `NonNull<T>`, `std::alloc` และ `PhantomData<T>`!
//
// ในบทนี้เราจะได้เรียนรู้:
// 1. `Deref` & `DerefMut` Coercion — ทำให้ `&MyVec<T>` ใช้งานทุก method ของ `&[T]` ได้ฟรี!
// 2. ลำดับการ `Drop` (Drop Order) และเหตุผลที่ต้องใส่ `PhantomData<T>` ให้ Drop Check
// 3. การจัดการ Raw Heap Memory (`Layout`, `alloc`, `realloc`, `dealloc`, `handle_alloc_error`)
// 4. การรองรับ Zero-Sized Types (ZST) อย่างถูกต้อง (ไม่ต้อง allocate heap เลย!)

use std::alloc::{self, Layout};
use std::marker::PhantomData;
use std::mem::size_of;
use std::ops::{Deref, DerefMut};
use std::ptr::{self, NonNull};

fn main() {
    println!("=== 1. สร้างและใช้งาน MyVec<T> (Grow, Push, Pop, Deref) ===");
    my_vec_demo();

    println!("\n=== 2. ตรวจสอบ Drop Order ของสมาชิกใน MyVec<T> ===");
    drop_order_demo();

    println!("\n=== 3. Zero-Sized Type (ZST) ใน MyVec<()> ===");
    zst_vec_demo();
}

// ---------------------------------------------------------------------------
// โครงสร้างของ `MyVec<T>` (เหมือนแนวคิดของ `std::vec::Vec<T>` ฉบับย่อ)
// ---------------------------------------------------------------------------

pub struct MyVec<T> {
    ptr: NonNull<T>,
    cap: usize,
    len: usize,
    // บอก compiler ว่า MyVec<T> "เป็นเจ้าของ" T (สำคัญต่อ Variance และ Drop Check!)
    _marker: PhantomData<T>,
}

// SAFETY: MyVec<T> เป็นเจ้าของข้อมูล T แต่เพียงผู้เดียว เช่นเดียวกับ std::vec::Vec<T>
unsafe impl<T: Send> Send for MyVec<T> {}
unsafe impl<T: Sync> Sync for MyVec<T> {}

impl<T> MyVec<T> {
    pub fn new() -> Self {
        // ถ้า T เป็น ZST (size == 0) เราไม่ต้องจอง heap เลย ตั้ง cap เป็น usize::MAX
        let cap = if size_of::<T>() == 0 { usize::MAX } else { 0 };
        Self {
            ptr: NonNull::dangling(),
            cap,
            len: 0,
            _marker: PhantomData,
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn capacity(&self) -> usize {
        self.cap
    }

    fn grow(&mut self) {
        // ZST มี cap = usize::MAX อยู่แล้ว ถ้าโตถึงตรงนี้คือ overflow
        assert!(size_of::<T>() != 0, "capacity overflow สำหรับ ZST");

        let (new_cap, new_layout) = if self.cap == 0 {
            (1, Layout::array::<T>(1).expect("layout error"))
        } else {
            let new_cap = self.cap.checked_mul(2).expect("capacity overflow");
            let new_layout = Layout::array::<T>(new_cap).expect("layout overflow");
            (new_cap, new_layout)
        };

        // กฎของ LLVM/Rust allocator: ขนาด allocation ห้ามเกิน `isize::MAX` bytes
        assert!(
            new_layout.size() <= isize::MAX as usize,
            "Allocation too large"
        );

        let new_ptr = if self.cap == 0 {
            // SAFETY: new_layout มีขนาด > 0 เพราะ size_of::<T>() > 0 และ new_cap == 1
            unsafe { alloc::alloc(new_layout) }
        } else {
            let old_layout = Layout::array::<T>(self.cap).expect("old layout valid");
            let old_ptr = self.ptr.as_ptr().cast::<u8>();
            // SAFETY: `old_ptr` มาจาก global allocator ด้วย `old_layout` เดิมจริง
            // และ `new_layout.size() > 0`
            unsafe { alloc::realloc(old_ptr, old_layout, new_layout.size()) }
        };

        self.ptr = match NonNull::new(new_ptr.cast::<T>()) {
            Some(p) => p,
            None => alloc::handle_alloc_error(new_layout),
        };
        self.cap = new_cap;
    }

    pub fn push(&mut self, elem: T) {
        if self.len == self.cap {
            self.grow();
        }
        // SAFETY: `self.len < self.cap` จึงมีพื้นที่เพียงพอและ aligned
        // ใช้ `ptr::write` (ไม่ใช่ `*ptr = elem`) เพื่อไม่ให้ Rust พยายาม drop ขยะที่ยังไม่ init!
        unsafe {
            ptr::write(self.ptr.as_ptr().add(self.len), elem);
        }
        self.len += 1;
    }

    pub fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        // SAFETY: index `self.len` ถูก initialize ไว้แล้ว และเราลด `self.len` ลงแล้ว
        // จึงไม่ถูก read หรือ drop ซ้ำในอนาคต
        unsafe { Some(ptr::read(self.ptr.as_ptr().add(self.len))) }
    }
}

impl<T> Default for MyVec<T> {
    fn default() -> Self {
        Self::new()
    }
}

// Implement `Deref` & `DerefMut` ไปยัง `[T]` -> ได้ `.iter()`, `.sort()`, `[i]`, `.contains()` ฟรีทั้งหมด!
impl<T> Deref for MyVec<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        // SAFETY: `self.ptr` non-null, aligned (แม้ตอน len == 0 ใช้ NonNull::dangling() ซึ่ง valid),
        // และสมาชิก 0..self.len ถูก initialize ครบถ้วน
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), self.len) }
    }
}

impl<T> DerefMut for MyVec<T> {
    fn deref_mut(&mut self) -> &mut [T] {
        // SAFETY: เช่นเดียวกับ Deref และเราถือ `&mut self` แต่เพียงผู้เดียว
        unsafe { std::slice::from_raw_parts_mut(self.ptr.as_ptr(), self.len) }
    }
}

impl<T> Drop for MyVec<T> {
    fn drop(&mut self) {
        // 1) ต้อง drop สมาชิกทุกตัวที่ยังอยู่ใน buffer ก่อนคืน memory! (ไม่งั้นเกิด memory leak)
        while self.pop().is_some() {}

        // 2) คืน heap buffer เฉพาะเมื่อมีการจองจริง (cap > 0 และไม่ใช่ ZST)
        if self.cap != 0 && size_of::<T>() != 0 {
            let layout = Layout::array::<T>(self.cap).expect("valid layout");
            // SAFETY: `self.ptr` ถูกจองด้วย `layout` นี้จาก global allocator จริง
            unsafe {
                alloc::dealloc(self.ptr.as_ptr().cast::<u8>(), layout);
            }
        }
    }
}

fn my_vec_demo() {
    let mut v = MyVec::new();
    for i in [30, 10, 50, 20, 40] {
        v.push(i);
        println!("push({i}) -> len={}, cap={}", v.len(), v.capacity());
    }

    // DerefMut ทำให้เรียก `.sort()` ของ slice `&mut [i32]` ได้ทันที!
    v.sort();
    println!("หลังเรียก slice::sort(): {:?}", &*v);
    println!("pop() = {:?}, เหลือ {:?}", v.pop(), &*v);
}

fn drop_order_demo() {
    struct Loud(usize);
    impl Drop for Loud {
        fn drop(&mut self) {
            println!("  drop Loud({})", self.0);
        }
    }

    let mut v = MyVec::new();
    v.push(Loud(1));
    v.push(Loud(2));
    v.push(Loud(3));
    println!("กำลังปล่อย MyVec<Loud> ออกจาก scope:");
    drop(v);
}

fn zst_vec_demo() {
    let mut v = MyVec::new();
    for _ in 0..1000 {
        v.push(());
    }
    println!(
        "MyVec<()>: len = {}, capacity = {} (0 bytes ที่จองบน heap!)",
        v.len(),
        v.capacity()
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn test_my_vec_push_pop_and_deref() {
        let mut v = MyVec::new();
        assert!(v.is_empty());
        for i in 0..50 {
            v.push(format!("item-{i}"));
        }
        assert_eq!(v.len(), 50);
        assert_eq!(v[0], "item-0");
        assert_eq!(v[49], "item-49");
        assert_eq!(v.pop().as_deref(), Some("item-49"));
        assert_eq!(v.len(), 49);
    }

    #[test]
    fn test_my_vec_drops_every_element_exactly_once() {
        let dropped = Arc::new(AtomicUsize::new(0));
        struct DropCounter(Arc<AtomicUsize>);
        impl Drop for DropCounter {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }

        {
            let mut v = MyVec::new();
            for _ in 0..25 {
                v.push(DropCounter(Arc::clone(&dropped)));
            }
            let _ = v.pop();
            assert_eq!(dropped.load(Ordering::SeqCst), 1);
        }
        assert_eq!(dropped.load(Ordering::SeqCst), 25);
    }

    #[test]
    fn test_my_vec_zst() {
        let mut v = MyVec::new();
        for _ in 0..10 {
            v.push(());
        }
        assert_eq!(v.len(), 10);
        assert_eq!(v.pop(), Some(()));
        assert_eq!(v.len(), 9);
    }
}
