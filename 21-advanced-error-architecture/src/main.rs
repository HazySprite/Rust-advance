// บทที่ 21: Advanced Error Architecture — Error Chains, Context, Backtrace และ Library vs App Design
//
// ในโปรเจคขนาดใหญ่ การเลือกโครงสร้าง Error ให้เหมาะกับแต่ละเลเยอร์สำคัญมาก:
// - **Library / Domain Layer**: ใช้ Structured Error Enum (เหมือนที่ `thiserror` ช่วย generate)
//   เพื่อให้ผู้เรียก `match` แยกกรณีได้ (เช่น Retry ได้ไหม? เป็น 400 หรือ 500?)
// - **Application / Top-Level Layer**: ใช้ Context-Enriched Error Chain (แนวคิดของ `anyhow`)
//   เพื่อแนบข้อความบริบท ("อ่าน config ของ tenant X ไม่สำเร็จ") + เก็บ `source()` chain ครบถ้วน!
//
// ในบทนี้เราจะได้เรียนรู้:
// 1. การ implement `std::error::Error` + `source()` เพื่อสร้าง Error Chain ที่ไล่ย้อน root cause ได้
// 2. การสร้าง `ResultExt::with_context(...)` แบบ `anyhow` ด้วยตัวเอง (Zero-Dependency!)
// 3. การพิมพ์ Error Report ที่ไล่ `source()` ทีละชั้น + `std::backtrace::Backtrace`
// 4. การออกแบบ `is_retryable()` และ Error Boundary Mapping ระหว่าง Storage -> Service -> API

use std::backtrace::Backtrace;
use std::error::Error;
use std::fmt;
use std::io;
use std::num::ParseIntError;

fn main() {
    println!("=== 1. Structured Domain Error + source() Chain ===");
    structured_error_demo();

    println!("\n=== 2. Context-Enriched Error Chain (แนวคิด anyhow::Context) ===");
    context_chain_demo();

    println!("\n=== 3. Backtrace Capture (ลองรันพร้อม RUST_BACKTRACE=1) ===");
    backtrace_demo();
}

// ---------------------------------------------------------------------------
// 1. Structured Domain Error (สำหรับ Library / Service Layer)
// ---------------------------------------------------------------------------
// กฎสำคัญ:
// - `Display` ไม่ควรพิมพ์ error ของ `source()` ซ้ำถ้าระบบจะเดินตาม `source()` chain อยู่แล้ว
// - implement `From<LowerError>` เพื่อให้ `?` แปลงข้ามเลเยอร์ได้อย่างลื่นไหล
// - มี method เชิง business เช่น `is_retryable()` เพื่อแยก transient error ออกจาก permanent error

#[derive(Debug)]
pub enum ConfigError {
    Io { path: String, source: io::Error },
    InvalidPort { raw: String, source: ParseIntError },
    MissingField(&'static str),
}

impl ConfigError {
    pub fn is_retryable(&self) -> bool {
        match self {
            ConfigError::Io { source, .. } => matches!(
                source.kind(),
                io::ErrorKind::Interrupted | io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
            ),
            ConfigError::InvalidPort { .. } | ConfigError::MissingField(_) => false,
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Io { path, .. } => write!(f, "ไม่สามารถอ่านไฟล์ config ที่ '{path}'"),
            ConfigError::InvalidPort { raw, .. } => write!(f, "ค่า port ไม่ถูกต้อง: '{raw}'"),
            ConfigError::MissingField(field) => write!(f, "ไม่พบฟิลด์ที่จำเป็น: '{field}'"),
        }
    }
}

impl Error for ConfigError {
    // คืนต้นเหตุชั้นล่าง (root cause) เพื่อให้ logger/reporter ไล่ chain ลงไปได้ครบ!
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            ConfigError::Io { source, .. } => Some(source),
            ConfigError::InvalidPort { source, .. } => Some(source),
            ConfigError::MissingField(_) => None,
        }
    }
}

/// พิมพ์ Error พร้อมเดินตาม `source()` chain ลงไปจนถึงต้นเหตุจริง
fn format_error_chain(err: &dyn Error) -> String {
    let mut out = format!("Error: {err}");
    let mut current = err.source();
    let mut level = 1;
    while let Some(cause) = current {
        out.push_str(&format!("\n  Caused by #{level}: {cause}"));
        current = cause.source();
        level += 1;
    }
    out
}

fn parse_port_config(raw: &str) -> Result<u16, ConfigError> {
    if raw.trim().is_empty() {
        return Err(ConfigError::MissingField("PORT"));
    }
    raw.trim()
        .parse::<u16>()
        .map_err(|source| ConfigError::InvalidPort {
            raw: raw.to_string(),
            source,
        })
}

fn structured_error_demo() {
    let err = parse_port_config("not_a_number").unwrap_err();
    println!("{}", format_error_chain(&err));
    println!("is_retryable? {}", err.is_retryable());
}

// ---------------------------------------------------------------------------
// 2. Context-Enriched Error (สร้าง `with_context` สไตล์ `anyhow` เอง!)
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct ContextError {
    context: String,
    source: Box<dyn Error + Send + Sync + 'static>,
}

impl fmt::Display for ContextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.context)
    }
}

impl Error for ContextError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.source.as_ref())
    }
}

type AppError = Box<dyn Error + Send + Sync + 'static>;
type AppResult<T> = Result<T, AppError>;

trait ResultContextExt<T> {
    fn with_context<C, F>(self, f: F) -> AppResult<T>
    where
        C: Into<String>,
        F: FnOnce() -> C;
}

impl<T, E> ResultContextExt<T> for Result<T, E>
where
    E: Into<AppError>,
{
    fn with_context<C, F>(self, f: F) -> AppResult<T>
    where
        C: Into<String>,
        F: FnOnce() -> C,
    {
        self.map_err(|e| {
            Box::new(ContextError {
                context: f().into(),
                source: e.into(),
            }) as AppError
        })
    }
}

fn boot_service(service_name: &str, raw_port: &str) -> AppResult<u16> {
    let port = parse_port_config(raw_port)
        .with_context(|| format!("โหลดการตั้งค่าของ service '{service_name}' ล้มเหลว"))?;
    Ok(port)
}

fn context_chain_demo() {
    let res =
        boot_service("payment-gateway", "99999").with_context(|| "ไม่สามารถสตาร์ทระบบ production ได้");

    if let Err(err) = res {
        println!("{}", format_error_chain(err.as_ref()));
    }
}

// ---------------------------------------------------------------------------
// 3. `std::backtrace::Backtrace`
// ---------------------------------------------------------------------------
// `Backtrace::capture()` จะจับ stack trace เฉพาะเมื่อตั้ง `RUST_BACKTRACE=1` (ราคาถูกเมื่อปิด!)
// ส่วน `Backtrace::force_capture()` จะจับเสมอแม้ไม่ได้ตั้ง env var (ระวังเรื่อง latency บน hot path)

#[derive(Debug)]
struct TracedError {
    message: String,
    backtrace: Backtrace,
}

impl TracedError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            backtrace: Backtrace::capture(),
        }
    }
}

fn backtrace_demo() {
    let err = TracedError::new("database connection pool exhausted");
    println!(
        "TracedError: '{}' | backtrace status = {:?}",
        err.message,
        err.backtrace.status()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_source_chain_depth() {
        let err = boot_service("auth", "abc")
            .with_context(|| "startup failed")
            .unwrap_err();
        let report = format_error_chain(err.as_ref());
        assert!(report.contains("startup failed"));
        assert!(report.contains("โหลดการตั้งค่าของ service 'auth' ล้มเหลว"));
        assert!(report.contains("ค่า port ไม่ถูกต้อง: 'abc'"));
        assert!(report.contains("Caused by #3:"));
    }

    #[test]
    fn test_retryable_classification() {
        let timeout_err = ConfigError::Io {
            path: "a.toml".into(),
            source: io::Error::new(io::ErrorKind::TimedOut, "timed out"),
        };
        assert!(timeout_err.is_retryable());
        assert!(!ConfigError::MissingField("HOST").is_retryable());
    }
}
