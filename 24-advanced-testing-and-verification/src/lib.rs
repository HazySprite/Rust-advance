//! # Advanced Testing & Verification
//!
//! Crate นี้สาธิตเทคนิคการทดสอบระดับสูงใน Rust:
//! 1. **Compile-Fail Doctests** (` ```compile_fail `) — ยืนยันว่าการใช้ API ผิดประเภทต้อง *compile ไม่ผ่านจริง ๆ*!
//! 2. **Property-Based Testing** (สร้าง mini engine พร้อม deterministic PRNG และ shrinking ใน pure std)
//! 3. **Model-Based / State-Machine Testing** — สุ่มชุดคำสั่งเทียบ implementation จริงกับ reference model
//! 4. **Table-Driven Tests** — เขียนกรณีทดสอบจำนวนมากแบบอ่านง่ายและบอกเคสที่พังชัดเจน

use std::marker::PhantomData;

// ---------------------------------------------------------------------------
// 1. Type-State API ที่ทดสอบด้วย `compile_fail` Doctest!
// ---------------------------------------------------------------------------

/// สถานะของ Token ที่ยังไม่ผ่านการตรวจสิทธิ์
pub struct Unverified;
/// สถานะของ Token ที่ผ่านการตรวจสิทธิ์แล้ว
pub struct Verified;

/// Auth Token แบบ Type-State ที่บังคับให้ต้อง `.verify(...)` ก่อนเรียก `.access_secret()`
///
/// # ตัวอย่างการใช้งานที่ถูกต้อง (Doctest ปกติ)
///
/// ```
/// use advanced_testing_and_verification::AuthToken;
///
/// let token = AuthToken::from_raw("secret-ok");
/// let verified = token.verify("secret-ok").expect("token ถูกต้อง");
/// assert_eq!(verified.access_secret(), "TOP-SECRET-DATA");
/// ```
///
/// # ยืนยันว่าถ้าไม่ `verify()` ก่อน ต้อง Compile ไม่ผ่าน! (`compile_fail` doctest)
///
/// ```compile_fail
/// use advanced_testing_and_verification::AuthToken;
///
/// let token = AuthToken::from_raw("secret-ok");
/// // บรรทัดนี้ต้อง compile ไม่ผ่าน! ถ้าอนาคตมีใครเผลอทำให้ผ่าน -> `cargo test` จะ fail ทันที!
/// let _ = token.access_secret();
/// ```
pub struct AuthToken<State> {
    raw: String,
    _state: PhantomData<State>,
}

impl AuthToken<Unverified> {
    pub fn from_raw(raw: impl Into<String>) -> Self {
        Self {
            raw: raw.into(),
            _state: PhantomData,
        }
    }

    pub fn verify(self, expected: &str) -> Result<AuthToken<Verified>, &'static str> {
        if self.raw == expected {
            Ok(AuthToken {
                raw: self.raw,
                _state: PhantomData,
            })
        } else {
            Err("invalid token")
        }
    }
}

impl AuthToken<Verified> {
    pub fn access_secret(&self) -> &'static str {
        "TOP-SECRET-DATA"
    }
}

// ---------------------------------------------------------------------------
// 2. Run-Length Encoding (RLE) — ตัวอย่างเป้าหมายสำหรับ Property-Based Testing
// ---------------------------------------------------------------------------
// แทนที่จะเขียนแค่ `assert_eq!(rle_encode("aaab"), ...)` ไม่กี่เคส
// เราทดสอบ **Property (สมบัติสากล)**:
//   "สำหรับทุก input `s`: `rle_decode(rle_encode(s)) == s` เสมอ (Round-trip Invariant)!"

pub fn rle_encode(input: &[u8]) -> Vec<(u8, usize)> {
    let mut out = Vec::new();
    let mut iter = input.iter().copied();
    let Some(mut current) = iter.next() else {
        return out;
    };
    let mut count = 1usize;
    for byte in iter {
        if byte == current {
            count += 1;
        } else {
            out.push((current, count));
            current = byte;
            count = 1;
        }
    }
    out.push((current, count));
    out
}

pub fn rle_decode(encoded: &[(u8, usize)]) -> Vec<u8> {
    let mut out = Vec::new();
    for &(byte, count) in encoded {
        for _ in 0..count {
            out.push(byte);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// 3. Mini Property-Based Testing Engine (Deterministic PRNG + Shrinking)
// ---------------------------------------------------------------------------
// นี่คือหลักการเบื้องหลัง crate `proptest` / `quickcheck`:
// - ใช้ seed คงที่เพื่อ reproduce บักได้ 100%
// - เมื่อเจอเคสที่พัง ทำ **Shrinking** (ย่อ input ให้เล็กที่สุดที่ยังพังอยู่) เพื่อให้ debug ง่าย!

pub struct SimpleRng {
    state: u64,
}

impl SimpleRng {
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        // Xorshift64* (เร็วและ deterministic)
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn gen_vec(&mut self, max_len: usize, alphabet_size: u8) -> Vec<u8> {
        let len = (self.next_u64() as usize) % (max_len + 1);
        (0..len)
            .map(|_| b'a' + ((self.next_u64() as u8) % alphabet_size.max(1)))
            .collect()
    }
}

/// ย่อ Vec ที่ทำให้ property พัง ให้ได้ counterexample ที่สั้นที่สุด
pub fn shrink_vec(mut failing: Vec<u8>, property: &impl Fn(&[u8]) -> bool) -> Vec<u8> {
    let mut improved = true;
    while improved && !failing.is_empty() {
        improved = false;
        for i in 0..failing.len() {
            let mut candidate = failing.clone();
            candidate.remove(i);
            if !property(&candidate) {
                failing = candidate;
                improved = true;
                break;
            }
        }
    }
    failing
}

/// รัน property test จำนวน `cases` รอบ พร้อมแจ้ง seed และ minimal counterexample หากพัง
pub fn check_property_bytes(
    seed: u64,
    cases: usize,
    max_len: usize,
    property: impl Fn(&[u8]) -> bool,
) -> Result<(), Vec<u8>> {
    let mut rng = SimpleRng::new(seed);
    for _ in 0..cases {
        let sample = rng.gen_vec(max_len, 4);
        if !property(&sample) {
            let minimal = shrink_vec(sample, &property);
            return Err(minimal);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 4. ตัวอย่าง BoundedStack สำหรับ Model-Based / State-Machine Testing
// ---------------------------------------------------------------------------

pub struct BoundedStack<T> {
    items: Vec<T>,
    capacity: usize,
}

impl<T> BoundedStack<T> {
    pub fn new(capacity: usize) -> Self {
        Self {
            items: Vec::with_capacity(capacity),
            capacity,
        }
    }

    pub fn push(&mut self, val: T) -> bool {
        if self.items.len() >= self.capacity {
            return false;
        }
        self.items.push(val);
        true
    }

    pub fn pop(&mut self) -> Option<T> {
        self.items.pop()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 1) Table-Driven Test
    #[test]
    fn test_rle_table_driven() {
        let cases: &[(&[u8], &[(u8, usize)])] = &[
            (b"", &[]),
            (b"a", &[(b'a', 1)]),
            (b"aaabbc", &[(b'a', 3), (b'b', 2), (b'c', 1)]),
            (b"abab", &[(b'a', 1), (b'b', 1), (b'a', 1), (b'b', 1)]),
        ];
        for (idx, (input, expected)) in cases.iter().enumerate() {
            assert_eq!(
                rle_encode(input),
                *expected,
                "table case #{idx} failed for input {input:?}"
            );
        }
    }

    // 2) Property-Based Test (Round-Trip Invariant + No Zero-Length Runs)
    #[test]
    fn prop_rle_roundtrip_500_cases() {
        let res = check_property_bytes(0xC0FF_EE01, 500, 64, |input| {
            let encoded = rle_encode(input);
            let no_zero_runs = encoded.iter().all(|&(_, count)| count > 0);
            let no_adjacent_same = encoded.windows(2).all(|w| w[0].0 != w[1].0);
            let roundtrip_ok = rle_decode(&encoded) == input;
            no_zero_runs && no_adjacent_same && roundtrip_ok
        });
        assert!(res.is_ok(), "พบ counterexample: {:?}", res.unwrap_err());
    }

    // 3) ทดสอบว่า Shrinking ย่อ counterexample ที่พังให้เหลือสั้นที่สุดจริง!
    #[test]
    fn test_shrinking_finds_minimal_counterexample() {
        // Property ปลอม: "ห้ามมีตัว 'b' ติดกัน 2 ตัว"
        let err =
            check_property_bytes(42, 200, 30, |s| !s.windows(2).any(|w| w == b"bb")).unwrap_err();
        assert_eq!(err, b"bb");
    }

    // 4) State-Machine Model Testing: เทียบ BoundedStack กับ reference Vec model 1,000 คำสั่ง!
    #[test]
    fn test_bounded_stack_matches_reference_model() {
        let cap = 5;
        let mut sut = BoundedStack::new(cap);
        let mut model: Vec<u64> = Vec::new();
        let mut rng = SimpleRng::new(987654321);

        for step in 0..1_000 {
            match rng.next_u64() % 3 {
                0 | 1 => {
                    let val = rng.next_u64() % 100;
                    let sut_ok = sut.push(val);
                    let model_ok = if model.len() < cap {
                        model.push(val);
                        true
                    } else {
                        false
                    };
                    assert_eq!(sut_ok, model_ok, "push mismatch at step {step}");
                }
                _ => {
                    assert_eq!(sut.pop(), model.pop(), "pop mismatch at step {step}");
                }
            }
            assert_eq!(sut.len(), model.len(), "len mismatch at step {step}");
        }
    }
}
