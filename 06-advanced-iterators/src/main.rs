// บทที่ 06: Advanced Iterators — สร้าง Iterator & Adapter แบบมืออาชีพ
//
// Iterator ของ Rust ถูกออกแบบให้เป็น zero-cost abstraction ที่ compiler สามารถ
// inline และ vectorize (SIMD) ได้เทียบเท่า C loop แต่ปลอดภัยกว่า
//
// ในบทนี้เราจะได้เรียนรู้:
// 1. `Iterator` + `size_hint()` — ช่วยให้ `.collect::<Vec<_>>()` จองความจุครั้งเดียว (ลด realloc!)
// 2. `DoubleEndedIterator` + `ExactSizeIterator` + `FusedIterator`
// 3. การสร้าง Custom Iterator Adapter ด้วย Extension Trait (เช่น `.running_sum()` และ `.dedup_consecutive()`)
// 4. `FromIterator` และ `Extend` — ทำให้ custom collection ใช้ `.collect()` ได้ทันที
// 5. การ implement `IntoIterator` ทั้ง 3 แบบ (`T`, `&T`, `&mut T`)

use std::iter::FusedIterator;

fn main() {
    println!("=== 1. Custom Bidirectional & ExactSize Iterator (RangeStep) ===");
    range_step_demo();

    println!("\n=== 2. Custom Iterator Adapter (Extension Trait: dedup_consecutive) ===");
    adapter_demo();

    println!("\n=== 3. Custom Collection ที่รองรับ .collect() (FromIterator + Extend) ===");
    from_iterator_demo();

    println!("\n=== 4. IntoIterator ครบทั้ง 3 โหมด (owned, &self, &mut self) ===");
    into_iterator_demo();
}

// ---------------------------------------------------------------------------
// 1. RangeStep: Iterator + DoubleEndedIterator + ExactSizeIterator + FusedIterator
// ---------------------------------------------------------------------------
// การ implement marker/extra traits เหล่านี้ทำให้ iterator ของเราใช้ `.rev()`, `.len()`
// และช่วยให้ `Vec::from_iter` allocate หน่วยความจำพอดีเป๊ะในครั้งเดียว!

#[derive(Debug, Clone)]
struct RangeStep {
    current: i64,
    end: i64, // exclusive
    step: i64,
}

impl RangeStep {
    fn new(start: i64, end: i64, step: i64) -> Self {
        assert!(step > 0, "step ต้องมากกว่า 0");
        // ปรับ `end` ให้ตรงกับตำแหน่งถัดจากตัวสุดท้ายจริง ๆ เพื่อให้ DoubleEndedIterator ทำงานเป๊ะ
        let aligned_end = if start >= end {
            start
        } else {
            let count = ((end - start - 1) / step) + 1;
            start + count * step
        };
        Self {
            current: start,
            end: aligned_end,
            step,
        }
    }

    fn remaining(&self) -> usize {
        if self.current >= self.end {
            0
        } else {
            ((self.end - self.current) / self.step) as usize
        }
    }
}

impl Iterator for RangeStep {
    type Item = i64;

    fn next(&mut self) -> Option<Self::Item> {
        if self.current >= self.end {
            return None;
        }
        let val = self.current;
        self.current += self.step;
        Some(val)
    }

    // size_hint สำคัญมากต่อ performance ของ `.collect()`!
    fn size_hint(&self) -> (usize, Option<usize>) {
        let rem = self.remaining();
        (rem, Some(rem))
    }
}

impl DoubleEndedIterator for RangeStep {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.current >= self.end {
            return None;
        }
        self.end -= self.step;
        Some(self.end)
    }
}

// ExactSizeIterator บอกว่า size_hint() เชื่อถือได้ 100% -> เรียก `.len()` ได้
impl ExactSizeIterator for RangeStep {}

// FusedIterator รับรองว่าเมื่อคืน None แล้ว จะคืน None ตลอดไปไม่กลับมาคืน Some อีก
impl FusedIterator for RangeStep {}

fn range_step_demo() {
    let iter = RangeStep::new(0, 20, 3);
    println!("จำนวนสมาชิกทั้งหมด (.len()): {}", iter.len());
    let forward: Vec<i64> = iter.clone().collect();
    let backward: Vec<i64> = iter.rev().collect();
    println!("เดินหน้า: {forward:?}");
    println!("ย้อนกลับ: {backward:?}");
}

// ---------------------------------------------------------------------------
// 2. Custom Iterator Adapter (สไตล์ `itertools`)
// ---------------------------------------------------------------------------
// สร้าง adapter `DedupConsecutive<I>` ที่กรองค่าซ้ำที่ติดกันแบบ lazy (ไม่ allocate Vec กลางทาง!)

struct DedupConsecutive<I: Iterator> {
    inner: I,
    last: Option<I::Item>,
}

impl<I> Iterator for DedupConsecutive<I>
where
    I: Iterator,
    I::Item: PartialEq + Clone,
{
    type Item = I::Item;

    fn next(&mut self) -> Option<Self::Item> {
        for item in self.inner.by_ref() {
            if self.last.as_ref() != Some(&item) {
                self.last = Some(item.clone());
                return Some(item);
            }
        }
        None
    }
}

// Extension trait เพื่อให้ทุก Iterator เรียก `.dedup_consecutive()` ต่อท้ายใน chain ได้เลย!
trait IteratorExt: Iterator + Sized {
    fn dedup_consecutive(self) -> DedupConsecutive<Self>
    where
        Self::Item: PartialEq + Clone,
    {
        DedupConsecutive {
            inner: self,
            last: None,
        }
    }
}

impl<I: Iterator> IteratorExt for I {}

fn adapter_demo() {
    let raw = [1, 1, 2, 2, 2, 3, 1, 1, 4];
    let cleaned: Vec<i32> = raw.into_iter().dedup_consecutive().collect();
    println!("ต้นฉบับ:        {raw:?}");
    println!("หลัง dedup ติดกัน: {cleaned:?}");
}

// ---------------------------------------------------------------------------
// 3. FromIterator & Extend — รองรับ `.collect()` เข้า Custom Type
// ---------------------------------------------------------------------------
// เราสามารถ collect ตัวเลขเข้า `Stats` เพื่อคำนวณ count/sum/min/max ในรอบเดียว O(1) memory!

#[derive(Debug, Default, PartialEq)]
struct Stats {
    count: usize,
    sum: i64,
    min: Option<i64>,
    max: Option<i64>,
}

impl Stats {
    fn push(&mut self, value: i64) {
        self.count += 1;
        self.sum += value;
        self.min = Some(self.min.map_or(value, |m| m.min(value)));
        self.max = Some(self.max.map_or(value, |m| m.max(value)));
    }

    fn mean(&self) -> Option<f64> {
        (self.count > 0).then(|| self.sum as f64 / self.count as f64)
    }
}

impl Extend<i64> for Stats {
    fn extend<T: IntoIterator<Item = i64>>(&mut self, iter: T) {
        for v in iter {
            self.push(v);
        }
    }
}

impl FromIterator<i64> for Stats {
    fn from_iter<T: IntoIterator<Item = i64>>(iter: T) -> Self {
        let mut stats = Stats::default();
        stats.extend(iter);
        stats
    }
}

fn from_iterator_demo() {
    let mut stats: Stats = [12, 5, 30, 8, 25].into_iter().collect();
    stats.extend([40, 2]);
    println!("Stats = {stats:?}, mean = {:?}", stats.mean());
}

// ---------------------------------------------------------------------------
// 4. IntoIterator ครบ 3 โหมด (`for x in bag`, `for x in &bag`, `for x in &mut bag`)
// ---------------------------------------------------------------------------

struct Bag<T>(Vec<T>);

impl<T> IntoIterator for Bag<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a, T> IntoIterator for &'a Bag<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a, T> IntoIterator for &'a mut Bag<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

fn into_iterator_demo() {
    let mut bag = Bag(vec![10, 20, 30]);

    // 1) &mut bag
    for x in &mut bag {
        *x += 1;
    }
    // 2) &bag
    let borrowed: Vec<i32> = (&bag).into_iter().copied().collect();
    println!("ยืมอ่าน (&bag): {borrowed:?}");
    // 3) owned bag (consume)
    let sum: i32 = bag.into_iter().sum();
    println!("consume (bag) sum = {sum}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_range_step_double_ended_and_exact_size() {
        let mut r = RangeStep::new(1, 10, 2); // 1, 3, 5, 7, 9
        assert_eq!(r.len(), 5);
        assert_eq!(r.next(), Some(1));
        assert_eq!(r.next_back(), Some(9));
        assert_eq!(r.len(), 3);
        let rest: Vec<i64> = r.collect();
        assert_eq!(rest, vec![3, 5, 7]);
    }

    #[test]
    fn test_dedup_consecutive() {
        let res: Vec<&str> = ["a", "a", "b", "a", "a", "c"]
            .into_iter()
            .dedup_consecutive()
            .collect();
        assert_eq!(res, vec!["a", "b", "a", "c"]);
    }

    #[test]
    fn test_stats_from_iterator() {
        let s: Stats = [10, 20, 30].into_iter().collect();
        assert_eq!(s.count, 3);
        assert_eq!(s.sum, 60);
        assert_eq!(s.min, Some(10));
        assert_eq!(s.max, Some(30));
        assert_eq!(s.mean(), Some(20.0));
    }
}
