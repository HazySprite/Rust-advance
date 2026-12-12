//! # Capstone Project: Mini Concurrent Key-Value TCP Server
//!
//! โปรเจครวมทุกแนวคิดจาก **Rust Advance**:
//! - Zero-Copy Protocol Parser (`protocol::parse_command`)
//! - 16-Shard Concurrent `RwLock` Storage + TTL + Lock-Free Cache-Padded Metrics (`store::ShardedStore`)
//! - Custom `ThreadPool` พร้อม Graceful Shutdown ผ่าน RAII `Drop` (`pool::ThreadPool`)
//! - Structured `Error` Architecture (`error::ServerError`)
//! - Multi-Client TCP Server (`server::start_server`)

pub mod error;
pub mod pool;
pub mod protocol;
pub mod server;
pub mod store;
