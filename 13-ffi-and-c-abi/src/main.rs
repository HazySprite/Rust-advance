// บทที่ 13: FFI (Foreign Function Interface) และ C ABI (Rust Edition 2024)
//
// จุดแข็งมหาศาลของ Rust คือสื่อสารกับ C/C++/Python/Swift/OS Kernel ได้โดยมี
// **Zero FFI Overhead** (เรียกตรงตาม C ABI ไม่ต้องมี VM หรือ GC bridge!)
//
// ในบทนี้เราจะได้เรียนรู้:
// 1. การเรียกฟังก์ชัน C (`libc`) จาก Rust ด้วย `unsafe extern "C" { ... }` (Edition 2024)
// 2. การ Export ฟังก์ชัน Rust ให้ภาษาอื่นเรียก ด้วย `#[unsafe(no_mangle)] pub extern "C" fn`
// 3. การส่ง String ข้าม FFI อย่างปลอดภัยด้วย `CString` / `CStr` (Null-terminated!)
// 4. `#[repr(C)]` Structs และ **Opaque Pointer Pattern** (ซ่อน struct Rust ไว้หลัง raw pointer
//    แล้วห่อด้วย Safe RAII Wrapper พร้อม `Drop`!)
// 5. กฎสำคัญ: **ห้ามปล่อยให้ `panic!` ข้าม FFI boundary** (`std::panic::catch_unwind`)

use std::ffi::{CStr, CString, c_char, c_int};
use std::panic;

// ---------------------------------------------------------------------------
// 1. เรียกฟังก์ชันมาตรฐานของ C (libc) ด้วย Edition 2024 Syntax
// ---------------------------------------------------------------------------
// ใน Edition 2024 บล็อก `extern` ต้องมีคำว่า `unsafe` นำหน้าเสมอ
// เพื่อย้ำว่า signature ที่เราประกาศเองต้องตรงกับ C ABI จริง ๆ ไม่งั้นเป็น UB!
unsafe extern "C" {
    fn abs(input: c_int) -> c_int;
    fn strlen(s: *const c_char) -> usize;
}

/// Safe wrapper ครอบ C `abs`
fn c_abs(n: i32) -> i32 {
    // SAFETY: `abs` ของ C libc รับ `c_int` ธรรมดา (ยกเว้น i32::MIN ที่ overflow ใน C)
    // เราจึงตรวจ edge case ก่อนเรียกเพื่อรับรองความปลอดภัย 100%
    if n == i32::MIN {
        return i32::MIN;
    }
    unsafe { abs(n as c_int) }
}

/// Safe wrapper ครอบ C `strlen` ด้วย `CString` (รับรองว่ามี `\0` ปิดท้ายเสมอ)
fn c_strlen(text: &str) -> Result<usize, std::ffi::NulError> {
    let c_str = CString::new(text)?;
    // SAFETY: `CString::as_ptr()` รับประกันว่า non-null และมี null terminator `\0` เสมอ
    Ok(unsafe { strlen(c_str.as_ptr()) })
}

// ---------------------------------------------------------------------------
// 2. Export Rust Struct + Functions ให้ภาษา C เรียก (Opaque Handle Pattern)
// ---------------------------------------------------------------------------
// นี่คือ pattern มาตรฐานเวลาเขียน Rust library (`.so` / `.dylib` / `.dll`) ให้ C/Python/Go เรียกใช้:
// - สร้าง struct ด้วย `Box::into_raw(Box::new(...))` -> ได้ `*mut Handle` ส่งให้ฝั่ง C ถือไว้
// - ทุก method รับ `*mut Handle` แล้วตรวจ null ก่อนใช้งาน
// - มีฟังก์ชัน `*_free(*mut Handle)` ที่เรียก `Box::from_raw` เพื่อคืน memory กลับให้ Rust allocator
// - ครอบด้วย `catch_unwind` ป้องกัน panic หลุดข้าม C ABI (ซึ่งเป็น Undefined Behavior!)

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointC {
    pub x: f64,
    pub y: f64,
}

/// Struct ภายใน Rust (ฝั่ง C ไม่ต้องรู้ field ภายใน มองเป็นแค่ opaque pointer `CounterHandle*`)
pub struct CounterHandle {
    value: i64,
}

#[unsafe(no_mangle)]
pub extern "C" fn counter_new(initial: i64) -> *mut CounterHandle {
    let boxed = Box::new(CounterHandle { value: initial });
    Box::into_raw(boxed)
}

/// # Safety
/// - `handle` ต้องเป็น null หรือเป็น pointer ที่สร้างจาก `counter_new` และยังไม่ถูก `counter_free`
#[unsafe(no_mangle)]
pub unsafe extern "C" fn counter_add(handle: *mut CounterHandle, delta: i64) -> c_int {
    // ห้ามให้ panic ข้าม FFI boundary!
    let result = panic::catch_unwind(|| {
        if handle.is_null() {
            return -1;
        }
        // SAFETY: ผู้เรียกต้องส่ง valid exclusive pointer จาก `counter_new`
        let counter = unsafe { &mut *handle };
        counter.value = counter.value.saturating_add(delta);
        0
    });
    result.unwrap_or(-2)
}

/// # Safety
/// - `handle` ต้องเป็น null หรือ valid pointer จาก `counter_new`
#[unsafe(no_mangle)]
pub unsafe extern "C" fn counter_get(handle: *const CounterHandle) -> i64 {
    if handle.is_null() {
        return 0;
    }
    // SAFETY: ผู้เรียกต้องส่ง valid pointer ที่ยังไม่ถูก free
    unsafe { (*handle).value }
}

/// # Safety
/// - `handle` ต้องเป็น null หรือ valid pointer จาก `counter_new` และห้ามถูกเรียก free ซ้ำ (double-free)
#[unsafe(no_mangle)]
pub unsafe extern "C" fn counter_free(handle: *mut CounterHandle) {
    if !handle.is_null() {
        // SAFETY: นำ ownership กลับเข้า Box แล้วปล่อยให้ Drop คืน memory อย่างถูกต้อง
        unsafe {
            drop(Box::from_raw(handle));
        }
    }
}

// ---------------------------------------------------------------------------
// 3. Safe RAII Wrapper ฝั่ง Rust ที่ห่อ C-style FFI Handle
// ---------------------------------------------------------------------------
// เวลาเราต้องใช้ C library (เช่น SQLite, OpenSSL) ใน Rust
// ควรห่อ raw handle ด้วย struct ที่มี `Drop` เพื่อไม่ให้ลืมเรียก `*_free`!

struct SafeCounter {
    raw: *mut CounterHandle,
}

impl SafeCounter {
    fn new(initial: i64) -> Self {
        let raw = counter_new(initial);
        assert!(!raw.is_null(), "counter_new returned null");
        Self { raw }
    }

    fn add(&mut self, delta: i64) -> Result<(), c_int> {
        // SAFETY: `self.raw` ถูกสร้างใน `new()` และเรามี `&mut self` จึงไม่เกิด aliasing
        let code = unsafe { counter_add(self.raw, delta) };
        if code == 0 { Ok(()) } else { Err(code) }
    }

    fn get(&self) -> i64 {
        // SAFETY: `self.raw` ยัง valid จนกว่า `Drop` จะทำงาน
        unsafe { counter_get(self.raw) }
    }
}

impl Drop for SafeCounter {
    fn drop(&mut self) {
        // SAFETY: `self.raw` ถูกสร้างจาก `counter_new` และถูก free ที่นี่เพียงครั้งเดียว
        unsafe { counter_free(self.raw) };
    }
}

// ---------------------------------------------------------------------------
// 4. ตัวอย่างการอ่าน C String literal ด้วย `c"..."` (Rust 1.77+ / Edition 2024)
// ---------------------------------------------------------------------------

fn c_string_literal_demo() {
    // Rust 1.77+ รองรับ `c"..."` literal สร้าง `&'static CStr` ตอน compile time ฟรี!
    let greeting: &CStr = c"Hello from C-ABI!";
    // SAFETY: `greeting` เป็น valid null-terminated CStr
    let len = unsafe { strlen(greeting.as_ptr()) };
    println!(
        "c\"...\" = {:?}, C strlen = {len}",
        greeting.to_str().unwrap()
    );
}

fn main() {
    println!("=== 1. เรียกฟังก์ชัน libc (abs, strlen) ผ่าน Safe Wrapper ===");
    println!("c_abs(-42)         = {}", c_abs(-42));
    println!("c_strlen(\"Rust!\")  = {:?}", c_strlen("Rust!"));
    println!(
        "c_strlen(\"a\\0b\")   = {:?} (NulError ป้องกัน bug!)",
        c_strlen("a\0b")
    );

    println!("\n=== 2. C-String Literal (c\"...\") ===");
    c_string_literal_demo();

    println!("\n=== 3. Opaque Pointer FFI + Safe RAII Wrapper ===");
    let mut counter = SafeCounter::new(10);
    counter.add(5).unwrap();
    counter.add(27).unwrap();
    println!(
        "SafeCounter value = {} (จะถูก free อัตโนมัติตอน drop)",
        counter.get()
    );

    println!("\n=== 4. #[repr(C)] Struct ABI ===");
    let pt = PointC { x: 3.0, y: 4.0 };
    println!(
        "PointC = {pt:?}, size = {} bytes",
        std::mem::size_of::<PointC>()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_libc_wrappers() {
        assert_eq!(c_abs(-123), 123);
        assert_eq!(c_abs(0), 0);
        assert_eq!(c_strlen("hello"), Ok(5));
        assert!(c_strlen("bad\0str").is_err());
    }

    #[test]
    fn test_safe_counter_ffi_lifecycle() {
        let mut c = SafeCounter::new(100);
        assert_eq!(c.get(), 100);
        c.add(-30).unwrap();
        assert_eq!(c.get(), 70);
    }

    #[test]
    fn test_null_safety_in_exported_ffi() {
        // SAFETY: ทดสอบการส่ง null pointer โดยจงใจว่าฟังก์ชันจัดการได้อย่างปลอดภัย
        unsafe {
            assert_eq!(counter_add(std::ptr::null_mut(), 10), -1);
            assert_eq!(counter_get(std::ptr::null()), 0);
            counter_free(std::ptr::null_mut());
        }
    }
}
