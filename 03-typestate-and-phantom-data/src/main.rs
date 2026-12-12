// บทที่ 03: Type-State Pattern, Zero-Sized Types (ZST) และ PhantomData
//
// แนวคิดหลักของ Advanced Rust: "Make illegal states unrepresentable"
// แทนที่จะเช็ค `if !self.authenticated { return Err(...) }` ตอน runtime
// เราใช้ Type System บังคับให้เรียก method ผิดลำดับไม่ได้ตั้งแต่ตอน compile!
//
// ในบทนี้เราจะได้เรียนรู้:
// 1. Zero-Sized Types (ZST) — Type ที่กินหน่วยความจำ 0 bytes ตอน runtime
// 2. `PhantomData<T>` — บอก compiler ว่า struct ผูกกับ type `T` โดยไม่ต้องเก็บค่าจริง
// 3. Type-State Pattern — State machine ที่ตรวจสอบตอน compile time (Zero-Cost!)
// 4. Compile-Time Units / Dimensions — ป้องกันบวก Meters กับ Seconds ผิดหน่วย

use std::marker::PhantomData;
use std::mem::size_of;
use std::ops::Add;

fn main() {
    println!("=== 1. Zero-Sized Types (ZST) ===");
    zst_demo();

    println!("\n=== 2. Type-State Pattern (Order Lifecycle) ===");
    typestate_order_demo();

    println!("\n=== 3. Type-State Builder (บังคับ field ที่จำเป็นตอน compile) ===");
    typestate_builder_demo();

    println!("\n=== 4. Compile-Time Units ด้วย PhantomData ===");
    units_demo();
}

// ---------------------------------------------------------------------------
// 1. Zero-Sized Types (ZST)
// ---------------------------------------------------------------------------
// Unit struct ที่ไม่มี field กินขนาด 0 bytes ตอน runtime
// Compiler จะลบออกหมดตอน generate machine code = zero-cost abstraction แท้จริง

struct EmptyMarker;

fn zst_demo() {
    println!(
        "size_of::<()>()                  = {} bytes",
        size_of::<()>()
    );
    println!(
        "size_of::<EmptyMarker>()         = {} bytes",
        size_of::<EmptyMarker>()
    );
    println!(
        "size_of::<PhantomData<String>>() = {} bytes",
        size_of::<PhantomData<String>>()
    );
    // ตัวอย่างการใช้งานจริงใน std: HashSet<T> ถูกสร้างบน HashMap<T, ()> โดย value กิน 0 bytes!
}

// ---------------------------------------------------------------------------
// 2. Type-State Pattern: Order State Machine
// ---------------------------------------------------------------------------
// ลำดับสถานะที่ถูกต้อง: Draft -> Submitted -> Paid -> Shipped
// ถ้ายังเป็น Draft จะเรียก `.ship()` ไม่ได้เลย (ไม่มี method นั้นใน type Draft!)
// และแต่ละ transition consume `self` (move) จึงไม่สามารถใช้ state เก่าซ้ำได้!

struct Draft;
struct Submitted;
struct Paid;
struct Shipped;

struct Order<State> {
    id: u64,
    items: Vec<String>,
    total_thb: u64,
    tracking_code: Option<String>,
    // เก็บ State ไว้ในระดับ Type System เท่านั้น (0 bytes!)
    _state: PhantomData<State>,
}

impl Order<Draft> {
    fn new(id: u64) -> Self {
        Self {
            id,
            items: Vec::new(),
            total_thb: 0,
            tracking_code: None,
            _state: PhantomData,
        }
    }

    // เพิ่มสินค้าได้เฉพาะตอนเป็น Draft เท่านั้น
    fn add_item(&mut self, name: &str, price_thb: u64) {
        self.items.push(name.to_string());
        self.total_thb += price_thb;
    }

    // เปลี่ยนสถานะ Draft -> Submitted (consume self เพื่อปิดไม่ให้แก้ Draft ต่อได้)
    fn submit(self) -> Result<Order<Submitted>, &'static str> {
        if self.items.is_empty() {
            return Err("ไม่สามารถยืนยันคำสั่งซื้อที่ไม่มีสินค้าได้");
        }
        Ok(Order {
            id: self.id,
            items: self.items,
            total_thb: self.total_thb,
            tracking_code: None,
            _state: PhantomData,
        })
    }
}

impl Order<Submitted> {
    fn pay(self, amount_thb: u64) -> Result<Order<Paid>, &'static str> {
        if amount_thb < self.total_thb {
            return Err("ยอดเงินไม่เพียงพอ");
        }
        Ok(Order {
            id: self.id,
            items: self.items,
            total_thb: self.total_thb,
            tracking_code: None,
            _state: PhantomData,
        })
    }
}

impl Order<Paid> {
    fn ship(self, tracking: impl Into<String>) -> Order<Shipped> {
        Order {
            id: self.id,
            items: self.items,
            total_thb: self.total_thb,
            tracking_code: Some(tracking.into()),
            _state: PhantomData,
        }
    }
}

impl Order<Shipped> {
    fn tracking_code(&self) -> &str {
        self.tracking_code.as_deref().unwrap_or("")
    }
}

// Method ที่ใช้ได้กับ *ทุก* state
impl<State> Order<State> {
    fn id(&self) -> u64 {
        self.id
    }

    fn total_thb(&self) -> u64 {
        self.total_thb
    }
}

fn typestate_order_demo() {
    let mut draft = Order::new(1001);
    draft.add_item("คีย์บอร์ด Mechanical", 3_500);
    draft.add_item("หนังสือ Rust", 1_200);

    // draft.ship("TH123"); // ❌ Compile Error! Draft ไม่มี method `ship`!

    let submitted = draft.submit().expect("submit ต้องผ่าน");
    // draft.add_item(...); // ❌ Compile Error! `draft` ถูก move ไปแล้ว!

    let paid = submitted.pay(4_700).expect("จ่ายเงินต้องผ่าน");
    let shipped = paid.ship("TH-998877");

    println!(
        "Order #{} จัดส่งแล้ว! ยอด {} บาท | Tracking: {}",
        shipped.id(),
        shipped.total_thb(),
        shipped.tracking_code()
    );
    println!(
        "ขนาด Order<Draft> == Order<Shipped> == {} bytes (State กิน 0 bytes!)",
        size_of::<Order<Draft>>()
    );
}

// ---------------------------------------------------------------------------
// 3. Type-State Builder (บังคับ Required Fields ตอน Compile Time)
// ---------------------------------------------------------------------------
// Builder ธรรมดาต้องคืน Result หรือ panic ใน .build() ถ้าลืมตั้งค่า url
// แต่ Type-State Builder ทำให้เรียก .build() ไม่ได้จนกว่าจะตั้งค่าครบ!

struct Missing;
struct Provided;

struct RequestConfig {
    url: String,
    timeout_ms: u64,
}

struct RequestBuilder<UrlState> {
    url: Option<String>,
    timeout_ms: u64,
    _url_state: PhantomData<UrlState>,
}

impl RequestBuilder<Missing> {
    fn new() -> Self {
        Self {
            url: None,
            timeout_ms: 5_000,
            _url_state: PhantomData,
        }
    }

    fn url(self, url: impl Into<String>) -> RequestBuilder<Provided> {
        RequestBuilder {
            url: Some(url.into()),
            timeout_ms: self.timeout_ms,
            _url_state: PhantomData,
        }
    }
}

impl<UrlState> RequestBuilder<UrlState> {
    fn timeout_ms(mut self, ms: u64) -> Self {
        self.timeout_ms = ms;
        self
    }
}

// มี `.build()` เฉพาะตอนที่ UrlState == Provided เท่านั้น!
impl RequestBuilder<Provided> {
    fn build(self) -> RequestConfig {
        RequestConfig {
            url: self.url.expect("Type-state รับรองว่า url ถูกตั้งค่าแล้ว"),
            timeout_ms: self.timeout_ms,
        }
    }
}

fn typestate_builder_demo() {
    // RequestBuilder::new().build(); // ❌ Compile Error! ลืมเรียก .url(...)
    let config = RequestBuilder::new()
        .timeout_ms(2_500)
        .url("https://api.rust-lang.org")
        .build();
    println!(
        "RequestConfig: url={}, timeout={}ms",
        config.url, config.timeout_ms
    );
}

// ---------------------------------------------------------------------------
// 4. Compile-Time Units ด้วย PhantomData
// ---------------------------------------------------------------------------
// ป้องกันบักระดับ NASA (Mars Climate Orbiter ชนดาวอังคารเพราะสลับหน่วยลอนดอน/เมตริก!)

struct Meters;
struct Seconds;

// หมายเหตุ: Implement Clone/Copy เองแทน #[derive(Copy)] เพื่อให้ใช้ได้แม้ Unit ไม่ได้ derive Copy!
#[derive(Debug, PartialEq)]
struct Quantity<Unit> {
    value: f64,
    _unit: PhantomData<Unit>,
}

impl<Unit> Clone for Quantity<Unit> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Unit> Copy for Quantity<Unit> {}

impl<Unit> Quantity<Unit> {
    fn new(value: f64) -> Self {
        Self {
            value,
            _unit: PhantomData,
        }
    }
}

// บวกกันได้เฉพาะ Quantity ที่มี Unit เดียวกันเท่านั้น!
impl<Unit> Add for Quantity<Unit> {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Quantity::new(self.value + rhs.value)
    }
}

fn speed_mps(distance: Quantity<Meters>, time: Quantity<Seconds>) -> f64 {
    distance.value / time.value
}

fn units_demo() {
    let d1 = Quantity::<Meters>::new(100.0);
    let d2 = Quantity::<Meters>::new(50.0);
    let total_distance = d1 + d2;
    let elapsed = Quantity::<Seconds>::new(15.0);

    // let bad = d1 + elapsed; // ❌ Compile Error! บวก Meters กับ Seconds ไม่ได้!
    println!(
        "ระยะทางรวม {} m ใน {} s = ความเร็ว {:.2} m/s",
        total_distance.value,
        elapsed.value,
        speed_mps(total_distance, elapsed)
    );
    println!(
        "size_of::<Quantity<Meters>>() = {} bytes (เท่ากับ f64 ล้วน!)",
        size_of::<Quantity<Meters>>()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_order_lifecycle() {
        let draft = Order::new(1);
        assert!(draft.submit().is_err());

        let mut draft = Order::new(2);
        draft.add_item("Book", 500);
        let submitted = draft.submit().unwrap();
        let paid = submitted.pay(500).unwrap();
        let shipped = paid.ship("TRACK-01");
        assert_eq!(shipped.tracking_code(), "TRACK-01");
        assert_eq!(shipped.total_thb(), 500);
    }

    #[test]
    fn test_typestate_builder() {
        let cfg = RequestBuilder::new().url("https://example.com").build();
        assert_eq!(cfg.url, "https://example.com");
        assert_eq!(cfg.timeout_ms, 5_000);
    }

    #[test]
    fn test_units_zero_overhead() {
        assert_eq!(size_of::<Quantity<Meters>>(), size_of::<f64>());
        let sum = Quantity::<Meters>::new(12.5) + Quantity::<Meters>::new(7.5);
        assert_eq!(sum.value, 20.0);
    }
}
