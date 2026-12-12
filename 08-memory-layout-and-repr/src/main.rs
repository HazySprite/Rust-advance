// บทที่ 08: Memory Layout, Alignment, Padding, Niche Optimization และ `#[repr(...)]`
//
// การเข้าใจว่าข้อมูลถูกจัดวางใน RAM จริง ๆ อย่างไร ช่วยให้เราลดการใช้ memory,
// เพิ่ม CPU cache hit rate และคุยกับภาษา C / hardware ได้อย่างถูกต้อง
//
// ในบทนี้เราจะได้เรียนรู้:
// 1. `size_of`, `align_of` และ `offset_of!` — ดูการจัดวาง byte จริงใน struct
// 2. Padding และวิธีที่ `#[repr(Rust)]` สลับลำดับ field อัตโนมัติ vs `#[repr(C)]`
// 3. Niche Optimization — ทำไม `Option<&T>` และ `Option<NonZeroU32>` ถึงไม่เสียแม้แต่ 1 byte!
// 4. `#[repr(transparent)]`, `#[repr(packed)]`, `#[repr(align(N))]` และข้อควรระวัง
// 5. Enum Size Pitfall & การลดขนาด enum ด้วย `Box<T>`

use std::mem::{align_of, offset_of, size_of};
use std::num::NonZeroU32;

fn main() {
    println!("=== 1. Struct Padding & Field Reordering (repr(Rust) vs repr(C)) ===");
    padding_and_repr_demo();

    println!("\n=== 2. Niche Optimization (Null Pointer & NonZero Optimization) ===");
    niche_optimization_demo();

    println!("\n=== 3. repr(transparent), repr(align), และ repr(packed) ===");
    special_repr_demo();

    println!("\n=== 4. Enum Size Trap & การลดขนาดด้วย Box ===");
    enum_size_demo();
}

// ---------------------------------------------------------------------------
// 1. Struct Padding: `#[repr(C)]` vs default `#[repr(Rust)]`
// ---------------------------------------------------------------------------
// ใน `#[repr(C)]` compiler *ห้าม* สลับลำดับ field เพื่อคง ABI เดียวกับ C:
//   a: u8 (offset 0) + [7 bytes padding]
//   b: u64 (offset 8..16)
//   c: u8 (offset 16) + [7 bytes trailing padding เพื่อให้ align 8]
//   รวม = 24 bytes!
// แต่ใน `#[repr(Rust)]` (default) compiler สลับลำดับ field เป็น (b, a, c) -> รวมแค่ 16 bytes!

#[repr(C)]
#[allow(dead_code)]
struct UnoptimizedC {
    a: u8,
    b: u64,
    c: u8,
}

#[allow(dead_code)]
struct DefaultRust {
    a: u8,
    b: u64,
    c: u8,
}

#[repr(C)]
#[allow(dead_code)]
struct OptimizedC {
    b: u64,
    a: u8,
    c: u8,
}

fn padding_and_repr_demo() {
    println!(
        "UnoptimizedC  -> size = {:2}, align = {}, offsets: a={}, b={}, c={}",
        size_of::<UnoptimizedC>(),
        align_of::<UnoptimizedC>(),
        offset_of!(UnoptimizedC, a),
        offset_of!(UnoptimizedC, b),
        offset_of!(UnoptimizedC, c),
    );
    println!(
        "OptimizedC    -> size = {:2}, align = {}, offsets: b={}, a={}, c={}",
        size_of::<OptimizedC>(),
        align_of::<OptimizedC>(),
        offset_of!(OptimizedC, b),
        offset_of!(OptimizedC, a),
        offset_of!(OptimizedC, c),
    );
    println!(
        "DefaultRust   -> size = {:2}, align = {} (compiler สลับ field ให้เอง!)",
        size_of::<DefaultRust>(),
        align_of::<DefaultRust>(),
    );
}

// ---------------------------------------------------------------------------
// 2. Niche Optimization
// ---------------------------------------------------------------------------
// "Niche" คือ bit pattern ที่เป็นไปไม่ได้สำหรับ type นั้น:
// - `&T` และ `Box<T>` ห้ามเป็น null (0) -> Rust เอาค่า 0 มาแทน `None`!
// - `NonZeroU32` ห้ามเป็น 0 -> Rust เอาค่า 0 มาแทน `None`!
// - `bool` ใช้ได้แค่ 0 กับ 1 -> ค่า 2..=255 เป็น niche ทั้งหมด!
// ผลลัพธ์: `Option<&T>` มีขนาดเท่ากับ `&T` เป๊ะ (0 byte overhead)!

fn niche_optimization_demo() {
    println!(
        "size_of::<&u64>()               = {} bytes",
        size_of::<&u64>()
    );
    println!(
        "size_of::<Option<&u64>>()       = {} bytes (Niche!)",
        size_of::<Option<&u64>>()
    );
    println!(
        "size_of::<u32>()                = {} bytes",
        size_of::<u32>()
    );
    println!(
        "size_of::<Option<u32>>()        = {} bytes (ต้องเพิ่ม tag + padding)",
        size_of::<Option<u32>>()
    );
    println!(
        "size_of::<NonZeroU32>()         = {} bytes",
        size_of::<NonZeroU32>()
    );
    println!(
        "size_of::<Option<NonZeroU32>>() = {} bytes (Niche!)",
        size_of::<Option<NonZeroU32>>()
    );
    println!(
        "size_of::<bool>()               = {} byte",
        size_of::<bool>()
    );
    println!(
        "size_of::<Option<bool>>()       = {} byte  (Niche!)",
        size_of::<Option<bool>>()
    );
}

// ---------------------------------------------------------------------------
// 3. `#[repr(transparent)]`, `#[repr(align(N))]`, `#[repr(packed)]`
// ---------------------------------------------------------------------------

// `#[repr(transparent)]` รับประกันว่า ABI และ memory layout เหมือน inner field เป๊ะ
// สำคัญมากเวลาทำ Newtype ที่ต้องส่งข้าม FFI หรือทำ safe pointer cast
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct UserId(u64);

// `#[repr(align(64))]` บังคับ alignment เป็น 64 bytes (= ขนาด 1 CPU cache line)
// ใช้ป้องกัน False Sharing ใน multithreaded counters (ดูเพิ่มเติมในบท 16)
#[repr(align(64))]
#[allow(dead_code)]
struct CachePaddedCounter {
    count: u64,
}

// `#[repr(packed)]` ตัด padding ออกหมด (ใช้กับ binary network packet / hardware register)
// คำเตือน: ห้ามสร้าง reference `&packed.field` โดยตรงเพราะอาจ unaligned (UB!)
// ต้อง copy ค่าออกมาด้วย `{ packed.field }` หรือ `std::ptr::read_unaligned`
#[repr(C, packed)]
#[derive(Clone, Copy)]
struct WireHeader {
    magic: u8,
    length: u32,
    flags: u16,
}

fn special_repr_demo() {
    println!(
        "UserId (repr transparent) -> size = {}, align = {} (เท่ากับ u64)",
        size_of::<UserId>(),
        align_of::<UserId>()
    );
    println!(
        "CachePaddedCounter        -> size = {}, align = {} (1 cache line)",
        size_of::<CachePaddedCounter>(),
        align_of::<CachePaddedCounter>()
    );
    println!(
        "WireHeader (packed)       -> size = {}, align = {} (1+4+2 = 7 bytes เป๊ะ!)",
        size_of::<WireHeader>(),
        align_of::<WireHeader>()
    );

    let hdr = WireHeader {
        magic: 0xAB,
        length: 1024,
        flags: 0x0001,
    };
    // ใช้ block `{ hdr.length }` เพื่อ copy ค่าออกมาโดยไม่สร้าง unaligned reference
    let magic = hdr.magic;
    let length = { hdr.length };
    let flags = { hdr.flags };
    println!("WireHeader decoded safely -> magic=0x{magic:X}, len={length}, flags={flags}");
}

// ---------------------------------------------------------------------------
// 4. Enum Size Trap & การลดขนาดด้วย `Box<T>`
// ---------------------------------------------------------------------------
// ขนาดของ Enum = ขนาดของ variant ที่ใหญ่ที่สุด + discriminant tag + padding!
// ถ้ามี variant หนึ่งใหญ่ผิดปกติ จะทำให้ *ทุก* instance ของ enum นั้นกิน memory เท่าตัวใหญ่สุด

#[allow(dead_code, clippy::large_enum_variant)]
enum EventUnboxed {
    Ping,
    ErrorCode(u32),
    HugePayload([u8; 512]), // ทำให้แม้แต่ EventUnboxed::Ping กิน >512 bytes!
}

#[allow(dead_code)]
enum EventBoxed {
    Ping,
    ErrorCode(u32),
    HugePayload(Box<[u8; 512]>), // ย้าย payload ใหญ่ไป heap -> ทุก variant เหลือแค่ 16 bytes!
}

fn enum_size_demo() {
    println!(
        "size_of::<EventUnboxed>() = {} bytes (เปลืองมากเวลาเก็บ Ping ใน Vec!)",
        size_of::<EventUnboxed>()
    );
    println!(
        "size_of::<EventBoxed>()   = {} bytes (ลดขนาดลงกว่า 30 เท่า!)",
        size_of::<EventBoxed>()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_layout_guarantees() {
        assert_eq!(size_of::<UnoptimizedC>(), 24);
        assert_eq!(size_of::<OptimizedC>(), 16);
        assert_eq!(size_of::<DefaultRust>(), 16);
        assert_eq!(size_of::<Option<&u64>>(), size_of::<&u64>());
        assert_eq!(size_of::<Option<NonZeroU32>>(), size_of::<u32>());
        assert_eq!(size_of::<Option<bool>>(), 1);
        assert_eq!(size_of::<WireHeader>(), 7);
        assert_eq!(align_of::<CachePaddedCounter>(), 64);
        assert!(size_of::<EventBoxed>() < size_of::<EventUnboxed>() / 10);
    }
}
