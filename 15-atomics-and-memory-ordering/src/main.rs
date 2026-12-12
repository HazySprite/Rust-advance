// บทที่ 15: Atomics และ Memory Ordering (`Relaxed`, `Acquire`, `Release`, `AcqRel`, `SeqCst`)
//
// CPU สมัยใหม่และ Compiler สามารถ **สลับลำดับคำสั่ง (reordering)** เพื่อเพิ่มความเร็วได้!
// ใน single-thread คุณไม่เคยสังเกตเห็น แต่ใน multi-thread มันอาจทำให้ thread B
// เห็น flag ว่า "ข้อมูลพร้อมแล้ว" ทั้งที่ข้อมูลจริงยังเขียนไม่ถึง RAM!
//
// **Memory Ordering** คือคำสั่งบอก Compiler และ CPU ว่าห้าม reorder อะไรข้ามจุดไหน:
// - `Relaxed`: รับประกันแค่ความเป็น atomic ของตัวแปรเดียว ไม่รับประกันลำดับกับตัวแปรอื่น (เหมาะกับ counter/metrics)
// - `Release` (ตอน store) + `Acquire` (ตอน load): สร้าง **Happens-Before** ระหว่าง 2 thread!
//   ทุกการเขียน *ก่อน* Release ใน thread A จะมองเห็นได้ทั้งหมด *หลัง* Acquire ใน thread B!
// - `AcqRel`: ใช้กับ Read-Modify-Write (`fetch_add`, `compare_exchange`) ที่ทำทั้ง Acquire และ Release
// - `SeqCst`: เข้มงวดที่สุด (มีลำดับเหตุการณ์เดียวร่วมกันทั้งระบบ) ช้าสุดแต่เข้าใจง่ายสุด
//
// ในบทนี้เราจะได้เรียนรู้:
// 1. `Relaxed` สำหรับ Lock-Free Metrics / Cancellation Flag
// 2. `Release` / `Acquire` Pair สำหรับส่งผ่านข้อมูลข้าม thread (Happens-Before!)
// 3. Compare-And-Swap (`compare_exchange` / `compare_exchange_weak` / `fetch_update`)
// 4. `Once` / Lazy Initialization แบบ Lock-Free ด้วย Atomic

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::thread;

fn main() {
    println!("=== 1. Ordering::Relaxed สำหรับ Concurrent Counter ===");
    relaxed_counter_demo();

    println!("\n=== 2. Ordering::Release / Acquire (Happens-Before Synchronization) ===");
    acquire_release_demo();

    println!("\n=== 3. Compare-And-Swap (CAS Loop) & fetch_update ===");
    cas_loop_demo();

    println!("\n=== 4. Atomic ID Allocator ป้องกัน Overflow ด้วย CAS ===");
    safe_id_allocator_demo();
}

// ---------------------------------------------------------------------------
// 1. `Relaxed`: เหมาะกับ Counter ที่ไม่ผูกกับข้อมูลอื่น
// ---------------------------------------------------------------------------

fn relaxed_counter_demo() {
    let counter = AtomicUsize::new(0);

    thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                for _ in 0..25_000 {
                    // ไม่สนใจลำดับของข้อมูลอื่น แค่ต้องการนับจำนวนให้ครบไม่หาย -> Relaxed เร็วสุด!
                    counter.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    }); // `thread::scope` join() สร้าง happens-before ให้เราเห็นค่าสุดท้ายแน่นอน

    println!(
        "ผลรวมจาก 4 threads (Relaxed) = {}",
        counter.load(Ordering::Relaxed)
    );
}

// ---------------------------------------------------------------------------
// 2. `Release` / `Acquire` — สร้าง Happens-Before ข้าม Thread
// ---------------------------------------------------------------------------
// ลองจินตนาการว่า Thread A เขียน `DATA` แล้วตั้ง `READY = true` (Release)
// Thread B รอจน `READY == true` (Acquire) แล้วค่อยอ่าน `DATA`
// เนื่องจาก Release จับคู่กับ Acquire -> รับประกัน 100% ว่า Thread B จะเห็นค่า `DATA = 9999`
// แม้ `DATA` จะอ่าน/เขียนด้วย Relaxed ก็ตาม!

fn acquire_release_demo() {
    let data = AtomicU64::new(0);
    let ready = AtomicBool::new(false);

    thread::scope(|s| {
        // Producer
        s.spawn(|| {
            data.store(9999, Ordering::Relaxed);
            // Release: ห้ามย้ายคำสั่งเขียนก่อนหน้านี้ (data.store) ไปทำหลัง ready.store!
            ready.store(true, Ordering::Release);
        });

        // Consumer
        let observed = s
            .spawn(|| {
                // Acquire: ห้ามย้ายคำสั่งอ่านหลังจุดนี้ (data.load) ขึ้นมาทำก่อน ready.load!
                while !ready.load(Ordering::Acquire) {
                    std::hint::spin_loop();
                }
                data.load(Ordering::Relaxed)
            })
            .join()
            .unwrap();

        println!("Consumer อ่าน data หลัง Acquire = {observed} (รับประกัน 9999 เสมอ!)");
    });
}

// ---------------------------------------------------------------------------
// 3. Compare-And-Swap (`compare_exchange_weak` & `fetch_update`)
// ---------------------------------------------------------------------------
// CAS คือคำสั่ง CPU ระดับฮาร์ดแวร์ที่ทำ:
//   "ถ้าค่าปัจจุบัน == expected ให้เปลี่ยนเป็น new แล้วคืน Ok(expected)
//    ถ้าไม่ใช่ ให้คืน Err(ค่าจริงปัจจุบัน)" แบบ atomic ในคำสั่งเดียว!
//
// หมายเหตุ: ใน loop นิยมใช้ `compare_exchange_weak` เพราะบน CPU ARM (เช่น Apple Silicon)
// มันสร้างคำสั่ง machine code ที่เร็วกว่า (LL/SC) แม้จะเกิด spurious failure บ้างแต่ loop จัดการให้อยู่แล้ว

/// อัปเดตค่าสูงสุด (Atomic Max) ด้วย CAS loop แบบเขียนเอง
fn atomic_update_max(target: &AtomicU64, candidate: u64) -> u64 {
    let mut current = target.load(Ordering::Relaxed);
    while candidate > current {
        match target.compare_exchange_weak(
            current,
            candidate,
            Ordering::AcqRel,  // Ordering เมื่อ swap สำเร็จ
            Ordering::Relaxed, // Ordering เมื่อ swap ไม่สำเร็จ (แค่โหลดค่าใหม่มาลองอีกรอบ)
        ) {
            Ok(_) => return candidate,
            Err(actual) => current = actual, // มี thread อื่นแก้ตัดหน้า -> ใช้ค่าล่าสุดลองใหม่
        }
    }
    current
}

fn cas_loop_demo() {
    let peak_latency_ms = AtomicU64::new(0);

    thread::scope(|s| {
        for base in [120_u64, 450, 310, 890] {
            let peak = &peak_latency_ms;
            s.spawn(move || {
                for offset in 0..10 {
                    atomic_update_max(peak, base + offset);
                }
            });
        }
    });

    println!(
        "peak_latency_ms สูงสุดจากทุก thread = {} ms",
        peak_latency_ms.load(Ordering::Acquire)
    );

    // ตัวอย่าง conditional atomic update ด้วย CAS loop (คูณ 2 เฉพาะเมื่อ < 100)
    let score = AtomicU64::new(50);
    let mut cur = score.load(Ordering::Relaxed);
    let prev = loop {
        if cur >= 100 {
            break Err(cur);
        }
        match score.compare_exchange_weak(cur, cur * 2, Ordering::AcqRel, Ordering::Relaxed) {
            Ok(old) => break Ok(old),
            Err(actual) => cur = actual,
        }
    };
    println!(
        "conditional CAS: prev={prev:?}, now={}",
        score.load(Ordering::Relaxed)
    );
}

// ---------------------------------------------------------------------------
// 4. ตัวอย่างจริง: Bounded ID Allocator ด้วย CAS (ป้องกัน Overflow!)
// ---------------------------------------------------------------------------
// ถ้าใช้ `fetch_add(1)` ธรรมดา พอทะลุ limit ค่าจะล้นเลย limit ไปแล้ว!
// แต่ถ้าใช้ `fetch_update` (CAS) เราหยุดไม่ให้เพิ่มค่าเกิน `max_id` ได้อย่างสมบูรณ์แบบ!

struct BoundedIdGen {
    next: AtomicU64,
    max: u64,
}

impl BoundedIdGen {
    fn new(max: u64) -> Self {
        Self {
            next: AtomicU64::new(1),
            max,
        }
    }

    fn allocate(&self) -> Option<u64> {
        let mut cur = self.next.load(Ordering::Relaxed);
        loop {
            if cur > self.max {
                return None;
            }
            match self.next.compare_exchange_weak(
                cur,
                cur + 1,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(allocated) => return Some(allocated),
                Err(actual) => cur = actual,
            }
        }
    }
}

fn safe_id_allocator_demo() {
    let gen_ids = BoundedIdGen::new(5);
    let mut all = Vec::new();
    while let Some(id) = gen_ids.allocate() {
        all.push(id);
    }
    println!(
        "IDs ที่แจกได้ (max=5): {all:?}, ครั้งถัดไป = {:?}",
        gen_ids.allocate()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_atomic_update_max_multithreaded() {
        let max_val = AtomicU64::new(0);
        thread::scope(|s| {
            for t in 0..8_u64 {
                let target = &max_val;
                s.spawn(move || {
                    for i in 0..1000_u64 {
                        atomic_update_max(target, t * 1000 + i);
                    }
                });
            }
        });
        assert_eq!(max_val.load(Ordering::Acquire), 7999);
    }

    #[test]
    fn test_bounded_id_gen_no_duplicates_no_overflow() {
        let gen_ids = BoundedIdGen::new(100);
        let collected = std::sync::Mutex::new(Vec::new());
        thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    while let Some(id) = gen_ids.allocate() {
                        collected.lock().unwrap().push(id);
                    }
                });
            }
        });
        let mut ids = collected.into_inner().unwrap();
        ids.sort_unstable();
        assert_eq!(ids, (1..=100).collect::<Vec<_>>());
    }
}
