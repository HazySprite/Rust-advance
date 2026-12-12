// บทที่ 10: Unsafe Rust, Raw Pointers, `MaybeUninit`, `ManuallyDrop` และ Safety Invariants
//
// `unsafe` ใน Rust **ไม่ได้ปิด borrow checker**! มันแค่เปิดสิทธิ์ 5 อย่างที่ compiler
// พิสูจน์เองไม่ได้ และโอนภาระการรับรองความปลอดภัย (Soundness) มาให้โปรแกรมเมอร์แทน:
//   1. Dereference raw pointer (`*const T`, `*mut T`)
//   2. เรียก `unsafe fn` หรือ `extern` function
//   3. เข้าถึงหรือแก้ไข mutable static (`static mut`)
//   4. Implement `unsafe trait` (เช่น `Send`, `Sync`, `GlobalAlloc`)
//   5. เข้าถึง field ของ `union`
//
// กฎทองของมืออาชีพ:
// - ห่อ `unsafe` ให้เล็กที่สุด แล้วเปิด **Safe Abstraction** ออกไปข้างนอก
// - เขียน `// SAFETY: ...` อธิบายเหตุผลว่าทำไมไม่เกิด Undefined Behavior (UB) ทุกครั้ง!
// - ทดสอบด้วย `cargo +nightly miri test` เสมอเมื่อเขียนโค้ด unsafe
//
// ในบทนี้เราจะได้เรียนรู้:
// 1. สร้าง Safe Abstraction `split_at_mut` ด้วย raw pointers (เหตุผลที่ borrow checker ทำเองไม่ได้)
// 2. `MaybeUninit<T>` — Initialize array บน stack ทีละช่องโดยไม่ต้องกำหนดค่าเริ่มต้นซ้ำซ้อน
// 3. `NonNull<T>` — Pointer ที่รับรองว่าไม่เป็น null (และได้ niche optimization ด้วย)
// 4. `ManuallyDrop<T>` — ควบคุมเวลา Drop ของข้อมูลอย่างแม่นยำ
// 5. Edition 2024: `&raw const` / `&raw mut` และการเขียน `unsafe` block ภายใน `unsafe fn`

use std::mem::{ManuallyDrop, MaybeUninit};
use std::ptr::NonNull;

fn main() {
    println!("=== 1. Safe Abstraction: split_at_mut ด้วย Raw Pointers ===");
    split_at_mut_demo();

    println!("\n=== 2. MaybeUninit<T>: Initialize Array อย่างปลอดภัยและไม่เสียรอบ ===");
    maybe_uninit_demo();

    println!("\n=== 3. NonNull<T> & Pointer Arithmetic ===");
    non_null_demo();

    println!("\n=== 4. ManuallyDrop<T> ควบคุมลำดับ Drop ===");
    manually_drop_demo();

    println!("\n=== 5. Edition 2024: &raw const / &raw mut และ unsafe fn ===");
    edition_2024_unsafe_demo();
}

// ---------------------------------------------------------------------------
// 1. Safe Abstraction: `split_at_mut`
// ---------------------------------------------------------------------------
// Borrow checker มอง `&mut [T]` เป็นก้อนเดียว จึงไม่ยอมให้เราคืน `(&mut slice[..mid], &mut slice[mid..])`
// ทั้งที่ความจริง 2 ช่วงนี้ *ไม่ทับซ้อนกัน* (disjoint)!
// เราจึงใช้ `unsafe` ห่อข้างใน และตรวจ `assert!(mid <= len)` เพื่อรับรองว่าฟังก์ชันนี้ปลอดภัย 100%

fn my_split_at_mut<T>(slice: &mut [T], mid: usize) -> (&mut [T], &mut [T]) {
    let len = slice.len();
    assert!(mid <= len, "mid ({mid}) เกินความยาว slice ({len})");

    let ptr = slice.as_mut_ptr();
    // SAFETY:
    // 1. `mid <= len` ถูกเช็คด้วย assert แล้ว ดังนั้น `ptr..ptr+mid` และ `ptr+mid..ptr+len`
    //    อยู่ในขอบเขตของ allocation เดียวกันทั้งหมด และถูกต้องตาม alignment ของ `T`
    // 2. ทั้งสอง slice ไม่ทับซ้อนกัน (disjoint) จึงไม่ละเมิดกฎ aliasing ของ `&mut`
    // 3. lifetime ของทั้งคู่ผูกกับ `&mut [T]` ขาเข้า จึงไม่มีทางเกิด dangling pointer
    unsafe {
        (
            std::slice::from_raw_parts_mut(ptr, mid),
            std::slice::from_raw_parts_mut(ptr.add(mid), len - mid),
        )
    }
}

fn split_at_mut_demo() {
    let mut nums = [10, 20, 30, 40, 50];
    let (left, right) = my_split_at_mut(&mut nums, 2);
    left[0] += 1;
    right[0] += 100;
    println!("หลังแก้ไขพร้อมกัน: left={left:?}, right={right:?}");
    println!("array รวม: {nums:?}");
}

// ---------------------------------------------------------------------------
// 2. `MaybeUninit<T>` — Initialize Array ที่ไม่ใช่ Copy โดยไม่สร้างค่าหลอก
// ---------------------------------------------------------------------------
// การสร้าง `[String; 4]` บน stack โดยไม่ใช้ Vec: ถ้าใช้ `mem::uninitialized()` (deprecated) คือ UB ทันที!
// วิธีที่ถูกต้องคือใช้ `[MaybeUninit<T>; N]` เติมให้ครบทุกช่องแล้วค่อย `assume_init`!

fn init_strings<const N: usize>(make: impl Fn(usize) -> String) -> [String; N] {
    // 1) จองพื้นที่บน stack แบบ uninitialized (ไม่ถือเป็น UB เพราะห่อด้วย MaybeUninit)
    let mut arr: [MaybeUninit<String>; N] = [const { MaybeUninit::uninit() }; N];

    // 2) เขียนค่าให้ครบทุกช่อง 0..N
    for (i, slot) in arr.iter_mut().enumerate() {
        slot.write(make(i));
    }

    // 3) แปลง [MaybeUninit<String>; N] -> [String; N]
    // หมายเหตุ: กรณีนี้ใช้ `arr.map(|slot| unsafe { slot.assume_init() })` ปลอดภัยและอ่านง่ายมาก
    // SAFETY: loop ด้านบนได้ `.write(...)` ลงครบทุก index 0..N แล้ว (และไม่ panic กลางทาง)
    arr.map(|slot| unsafe { slot.assume_init() })
}

fn maybe_uninit_demo() {
    let labels: [String; 4] = init_strings(|i| format!("slot-{i}"));
    println!("Array ที่สร้างด้วย MaybeUninit: {labels:?}");
}

// ---------------------------------------------------------------------------
// 3. `NonNull<T>` — Raw Pointer ที่ไม่มีวันเป็น Null (Covariant & Niche)
// ---------------------------------------------------------------------------
// ต่างจาก `*mut T` (ที่เป็น invariant และเป็น null ได้)
// `NonNull<T>` เป็นมาตรฐานสำหรับสร้าง data structure ระดับต่ำอย่าง `Vec`, `Box`, Linked List

fn non_null_demo() {
    let mut value = 42_i32;
    let mut ptr: NonNull<i32> = NonNull::from(&mut value);

    // SAFETY: `ptr` ชี้ไปยัง `value` ซึ่งยังอยู่ใน scope, aligned และไม่มี reference อื่นใช้งานอยู่
    unsafe {
        *ptr.as_mut() += 8;
        println!("อ่านค่าผ่าน NonNull<i32>: {}", *ptr.as_ref());
    }
    println!(
        "size_of::<Option<NonNull<i32>>>() == {} bytes (Niche!)",
        std::mem::size_of::<Option<NonNull<i32>>>()
    );
}

// ---------------------------------------------------------------------------
// 4. `ManuallyDrop<T>` — ควบคุมการ Drop ด้วยตัวเอง
// ---------------------------------------------------------------------------
// ป้องกัน Rust เรียก `drop` อัตโนมัติ (ใช้เวลาเขียน custom allocator, union, หรือย้าย field ออกใน Drop)

struct GuardedResource {
    name: String,
}

impl Drop for GuardedResource {
    fn drop(&mut self) {
        println!("  [Drop] ปล่อยทรัพยากร: {}", self.name);
    }
}

struct Container {
    // ต้องการให้ `inner` ถูก drop *ก่อน* `logger` แม้ใน struct จะประกาศสลับกัน
    logger: ManuallyDrop<GuardedResource>,
    inner: ManuallyDrop<GuardedResource>,
}

impl Drop for Container {
    fn drop(&mut self) {
        // SAFETY: Drop ถูกเรียกเพียงครั้งเดียว และเราไม่แตะทั้งสอง field อีกหลัง drop
        unsafe {
            ManuallyDrop::drop(&mut self.inner);
            ManuallyDrop::drop(&mut self.logger);
        }
    }
}

fn manually_drop_demo() {
    let _c = Container {
        logger: ManuallyDrop::new(GuardedResource {
            name: "Logger (ต้องปิดทีหลังสุด)".into(),
        }),
        inner: ManuallyDrop::new(GuardedResource {
            name: "Connection (ต้องปิดก่อน Logger)".into(),
        }),
    };
}

// ---------------------------------------------------------------------------
// 5. Edition 2024: `&raw const` / `&raw mut` และ `unsafe_op_in_unsafe_fn`
// ---------------------------------------------------------------------------
// ใน Edition 2024:
// - การสร้าง raw pointer จากตัวแปรใช้ `&raw const x` / `&raw mut x` (แทนการสร้าง reference ชั่วคราว)
// - ภายใน `unsafe fn` ต้องครอบคำสั่ง unsafe ด้วย `unsafe { ... }` อย่างชัดเจน!

/// อ่านค่าจาก raw pointer ที่ผู้เรียกต้องรับประกันว่า valid และ aligned
///
/// # Safety
/// - `ptr` ต้องไม่เป็น null, aligned ตาม `i32`, และชี้ไปยังหน่วยความจำที่ initialized แล้ว
unsafe fn read_raw_i32(ptr: *const i32) -> i32 {
    // ใน Edition 2024 ต้องระบุ block `unsafe {}` ข้างใน `unsafe fn` อย่างชัดเจน
    // SAFETY: เป็นภาระสัญญา (precondition) ของผู้เรียกตาม `# Safety` doc ด้านบน
    unsafe { *ptr }
}

fn edition_2024_unsafe_demo() {
    let mut x = 77;
    let raw_mut: *mut i32 = &raw mut x;
    let raw_const: *const i32 = &raw const x;

    // SAFETY: `raw_mut` ชี้ไปยัง local variable `x` ที่ยังมีชีวิตอยู่และไม่ถูกยืมโดย reference ใด
    unsafe {
        *raw_mut += 23;
        let val = read_raw_i32(raw_const);
        println!("ค่าหลังแก้ผ่าน &raw mut และอ่านผ่าน unsafe fn = {val}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_my_split_at_mut() {
        let mut data = [1, 2, 3, 4];
        let (a, b) = my_split_at_mut(&mut data, 2);
        a.reverse();
        b.reverse();
        assert_eq!(data, [2, 1, 4, 3]);
    }

    #[test]
    #[should_panic(expected = "เกินความยาว slice")]
    fn test_my_split_at_mut_out_of_bounds() {
        let mut data = [1, 2];
        let _ = my_split_at_mut(&mut data, 5);
    }

    #[test]
    fn test_init_strings_maybe_uninit() {
        let arr: [String; 3] = init_strings(|i| format!("k{i}"));
        assert_eq!(arr, ["k0", "k1", "k2"]);
    }

    #[test]
    fn test_raw_read_edition_2024() {
        let v = 99;
        let p = &raw const v;
        // SAFETY: `p` ชี้ไปยัง local variable `v`
        assert_eq!(unsafe { read_raw_i32(p) }, 99);
    }
}
