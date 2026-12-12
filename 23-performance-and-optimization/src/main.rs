// บทที่ 23: Performance Engineering & Optimization ใน Rust
//
// Rust เปิดทางให้เขียนโค้ดระดับความเร็ว C/C++ แต่ต้องเข้าใจว่าคอขวดจริงมักมาจาก:
//   1. Heap Allocations ซ้ำ ๆ ใน hot loop
//   2. CPU Cache Misses (Data-Oriented Design: **SoA vs AoS**)
//   3. Bounds Checks ที่ขัดขวาง auto-vectorization (SIMD)
//   4. การวัดผลที่ผิดพลาด (compiler optimize โค้ดทิ้งถ้าไม่ใช้ `std::hint::black_box`!)
//
// ในบทนี้เราจะได้เรียนรู้:
// 1. **Buffer Reuse** — ใช้ `String::clear()` / `Vec::clear()` แทนการสร้างใหม่ใน loop
// 2. **AoS (Array of Structs) vs SoA (Struct of Arrays)** — จัดข้อมูลให้เข้ากับ CPU L1 Cache
// 3. **Bounds Check Elimination** — Iterator / `chunks_exact` ช่วยให้ compiler ตัดเช็คขอบเขตทิ้ง!
// 4. **Micro-benchmarking ด้วย `std::hint::black_box`** + `#[inline]` / `#[cold]` hints
//    (ลองรันเทียบ `cargo run` กับ `cargo run --release`!)

use std::fmt::Write;
use std::hint::black_box;
use std::time::{Duration, Instant};

fn main() {
    println!("(หมายเหตุ: วัดความเร็วควรรันด้วย `cargo run --release` เพื่อเปิด LLVM optimizations)\n");

    println!("=== 1. Allocation Reuse ใน Hot Loop ===");
    allocation_reuse_demo();

    println!("\n=== 2. Cache Locality: AoS vs SoA (Data-Oriented Design) ===");
    aos_vs_soa_demo();

    println!("\n=== 3. Bounds Check Elimination & Auto-Vectorization Friendly Loops ===");
    bounds_check_demo();

    println!("\n=== 4. #[cold] Path Hint สำหรับ Error Path ===");
    cold_path_demo();
}

/// Micro-benchmark helper ที่ใช้ `black_box` ป้องกัน compiler ลบโค้ดทิ้ง (Dead Code Elimination)
fn bench<T>(label: &str, iterations: u32, mut f: impl FnMut() -> T) -> Duration {
    let start = Instant::now();
    for _ in 0..iterations {
        let out = f();
        black_box(out);
    }
    let elapsed = start.elapsed();
    println!(
        "  {label:<38}: {:>8.3} ms ({iterations} iters)",
        elapsed.as_secs_f64() * 1000.0
    );
    elapsed
}

// ---------------------------------------------------------------------------
// 1. Buffer Reuse vs Per-Iteration Heap Allocation
// ---------------------------------------------------------------------------
// ❌ ช้า: `format!("user_{i}")` จอง heap ใหม่ทุกครั้งในลูป 10,000 รอบ!
// ✅ เร็ว: จอง `String::with_capacity(...)` ครั้งเดียว แล้ว `.clear()` + `write!(&mut buf, ...)`
//    ความจุ (`capacity`) จะไม่ลดลง -> จอง heap แค่ **1 ครั้ง** ตลอด 10,000 รอบ!

fn format_naive(n: usize) -> usize {
    let mut total_bytes = 0;
    for i in 0..n {
        let s = format!("user_{i}_session");
        total_bytes += s.len();
    }
    total_bytes
}

fn format_reuse_buffer(n: usize) -> usize {
    let mut total_bytes = 0;
    let mut buf = String::with_capacity(32);
    for i in 0..n {
        buf.clear(); // รีเซ็ต len เป็น 0 โดยคง capacity เดิมไว้!
        let _ = write!(&mut buf, "user_{i}_session");
        total_bytes += buf.len();
    }
    total_bytes
}

fn allocation_reuse_demo() {
    let n = 5_000;
    assert_eq!(format_naive(n), format_reuse_buffer(n));
    bench(
        "format!() ใหม่ทุกรอบ (alloc เยอะ)",
        20,
        || format_naive(black_box(n)),
    );
    bench("String::clear() + write! (1 alloc)", 20, || {
        format_reuse_buffer(black_box(n))
    });
}

// ---------------------------------------------------------------------------
// 2. Data-Oriented Design: AoS (Array of Structs) vs SoA (Struct of Arrays)
// ---------------------------------------------------------------------------
// สมมติเรามี Particle 50,000 ตัว แต่ละตัวมีฟิลด์ที่ไม่ได้ใช้ใน physics tick (`metadata: [u8; 64]`)
// - แบบ **AoS**: เวลาวนบวกแค่ `x += vx`, CPU ต้องดึง `metadata` 64 bytes ติดเข้ามาใน L1 Cache ด้วย -> Cache pollution!
// - แบบ **SoA**: แยก `xs: Vec<f32>` กับ `vxs: Vec<f32>` ติดกันเป็นแถวแน่น -> ใช้ Cache Line คุ้ม 100% + SIMD friendly!

#[allow(dead_code)]
struct ParticleAoS {
    x: f32,
    vx: f32,
    metadata: [u8; 56], // ข้อมูลที่ไม่ได้ใช้ใน loop คำนวณฟิสิกส์ (เช่น ชื่อ, texture id)
}

struct ParticlesSoA {
    x: Vec<f32>,
    vx: Vec<f32>,
    #[allow(dead_code)]
    metadata: Vec<[u8; 56]>,
}

fn step_aos(particles: &mut [ParticleAoS], dt: f32) {
    for p in particles {
        p.x += p.vx * dt;
    }
}

fn step_soa(particles: &mut ParticlesSoA, dt: f32) {
    // zip สอง slice ที่มีข้อมูลเรียงติดกันแน่น -> LLVM vectorize (SIMD) ได้ง่ายมาก!
    for (x, &vx) in particles.x.iter_mut().zip(&particles.vx) {
        *x += vx * dt;
    }
}

fn aos_vs_soa_demo() {
    let count = 20_000;
    let mut aos: Vec<ParticleAoS> = (0..count)
        .map(|i| ParticleAoS {
            x: i as f32,
            vx: 1.5,
            metadata: [0; 56],
        })
        .collect();

    let mut soa = ParticlesSoA {
        x: (0..count).map(|i| i as f32).collect(),
        vx: vec![1.5; count],
        metadata: vec![[0; 56]; count],
    };

    bench("AoS (struct 64B มี cold metadata ปน)", 50, || {
        step_aos(black_box(&mut aos), 0.016);
        aos[0].x
    });
    bench(
        "SoA (แยก hot fields เรียงติดกัน)",
        50,
        || {
            step_soa(black_box(&mut soa), 0.016);
            soa.x[0]
        },
    );
}

// ---------------------------------------------------------------------------
// 3. Bounds Check Elimination (Iterator / `chunks_exact` vs Indexing)
// ---------------------------------------------------------------------------
// การใช้ `arr[i]` ใน loop อาจทำให้ compiler ต้องใส่คำสั่งตรวจ `i < len` ทุกครั้ง
// แต่การใช้ iterator หรือ `chunks_exact(4)` ทำให้ compiler พิสูจน์ขอบเขตได้ตอน compile
// -> ลบ bounds check ทิ้งและทำ SIMD auto-vectorization ได้เต็มที่!

// ตั้งใจเขียนแบบ index loop เพื่อเปรียบเทียบกับ as_chunks::<4>() (แม้แต่ clippy ยังแนะนำให้ใช้ iterator!)
#[allow(clippy::needless_range_loop)]
fn sum_indexed(data: &[u64]) -> u64 {
    let mut sum = 0;
    for i in 0..data.len() {
        sum += data[i];
    }
    sum
}

fn sum_chunks_exact(data: &[u64]) -> u64 {
    // `as_chunks::<4>()` คืน `(&[[u64; 4]], &[u64])` — แยกเป็น fixed-size array 4 ช่อง
    // ทำให้ compiler ตัด bounds check ออกได้ 100% และ auto-vectorize (SIMD) ได้เต็มที่!
    let (chunks, rem) = data.as_chunks::<4>();
    let mut acc = [0u64; 4];
    for c in chunks {
        acc[0] += c[0];
        acc[1] += c[1];
        acc[2] += c[2];
        acc[3] += c[3];
    }
    acc.iter().sum::<u64>() + rem.iter().sum::<u64>()
}

fn bounds_check_demo() {
    let data: Vec<u64> = (0..20_000).collect();
    assert_eq!(sum_indexed(&data), sum_chunks_exact(&data));

    bench("sum_indexed (for i in 0..len)", 50, || {
        sum_indexed(black_box(&data))
    });
    bench("sum_chunks_exact(4) (ILP/SIMD)", 50, || {
        sum_chunks_exact(black_box(&data))
    });
}

// ---------------------------------------------------------------------------
// 4. `#[inline]` และ `#[cold]` Hints
// ---------------------------------------------------------------------------
// - `#[cold]`: บอก compiler ว่า branch นี้แทบไม่เคยเกิดขึ้น (เช่น error path)
//   compiler จะย้ายโค้ดนั้นออกไปจาก hot instruction cache (I-cache) ทำให้ happy path เร็วขึ้น!

#[cold]
#[inline(never)]
fn handle_slow_error(code: u32) -> Result<u64, String> {
    Err(format!("เกิดข้อผิดพลาดที่พบได้ยาก (code={code})"))
}

#[inline]
fn fast_validate(value: u32) -> Result<u64, String> {
    if value < 10_000 {
        Ok(u64::from(value) * 2)
    } else {
        handle_slow_error(value)
    }
}

fn cold_path_demo() {
    println!("fast_validate(42)    = {:?}", fast_validate(42));
    println!("fast_validate(99999) = {:?}", fast_validate(99_999));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_optimizations_preserve_exact_results() {
        assert_eq!(format_naive(50), format_reuse_buffer(50));
        let nums: Vec<u64> = (1..=103).collect();
        assert_eq!(sum_indexed(&nums), sum_chunks_exact(&nums));
        assert_eq!(fast_validate(21), Ok(42));
        assert!(fast_validate(20_000).is_err());
    }
}
