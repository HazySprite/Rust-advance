use std::collections::HashMap;
use std::sync::RwLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const NUM_SHARDS: usize = 16;

/// ป้องกัน False Sharing บน CPU Cache Line (บท 08, 16)
#[repr(align(64))]
struct CachePaddedAtomic(AtomicU64);

impl CachePaddedAtomic {
    const fn new(v: u64) -> Self {
        Self(AtomicU64::new(v))
    }
}

/// Lock-Free Metrics ของ Server (บท 15, 16)
pub struct Metrics {
    gets: CachePaddedAtomic,
    sets: CachePaddedAtomic,
    dels: CachePaddedAtomic,
    hits: CachePaddedAtomic,
    misses: CachePaddedAtomic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MetricsSnapshot {
    pub gets: u64,
    pub sets: u64,
    pub dels: u64,
    pub hits: u64,
    pub misses: u64,
}

impl Metrics {
    const fn new() -> Self {
        Self {
            gets: CachePaddedAtomic::new(0),
            sets: CachePaddedAtomic::new(0),
            dels: CachePaddedAtomic::new(0),
            hits: CachePaddedAtomic::new(0),
            misses: CachePaddedAtomic::new(0),
        }
    }

    pub fn snapshot(&self) -> MetricsSnapshot {
        MetricsSnapshot {
            gets: self.gets.0.load(Ordering::Relaxed),
            sets: self.sets.0.load(Ordering::Relaxed),
            dels: self.dels.0.load(Ordering::Relaxed),
            hits: self.hits.0.load(Ordering::Relaxed),
            misses: self.misses.0.load(Ordering::Relaxed),
        }
    }
}

struct Entry {
    value: String,
    expires_at: Option<Instant>,
}

impl Entry {
    fn is_expired(&self, now: Instant) -> bool {
        self.expires_at.is_some_and(|deadline| now >= deadline)
    }
}

/// Sharded Concurrent Key-Value Store (16 `RwLock` shards เพื่อลด Lock Contention!)
///
/// แทนที่จะมี `Mutex<HashMap>` ตัวเดียวทั้ง server ซึ่งทุก thread ต้องต่อคิวรอกัน
/// เราแบ่ง key ออกเป็น 16 shards ด้วย FNV-1a hash + ใช้ `RwLock` เพื่อให้หลาย reader อ่านพร้อมกันได้!
pub struct ShardedStore {
    shards: [RwLock<HashMap<String, Entry>>; NUM_SHARDS],
    metrics: Metrics,
}

impl ShardedStore {
    pub fn new() -> Self {
        Self {
            shards: std::array::from_fn(|_| RwLock::new(HashMap::new())),
            metrics: Metrics::new(),
        }
    }

    /// เลือก shard index จาก key แบบ deterministic และเร็ว (const-friendly FNV-1a)
    fn shard_index(key: &str) -> usize {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for b in key.bytes() {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        (hash as usize) & (NUM_SHARDS - 1)
    }

    pub fn set(&self, key: String, value: String, ttl: Option<Duration>) {
        self.metrics.sets.0.fetch_add(1, Ordering::Relaxed);
        let expires_at = ttl.map(|d| Instant::now() + d);
        let shard = &self.shards[Self::shard_index(&key)];
        let mut map = shard.write().unwrap_or_else(|e| e.into_inner());
        map.insert(key, Entry { value, expires_at });
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.metrics.gets.0.fetch_add(1, Ordering::Relaxed);
        let shard = &self.shards[Self::shard_index(key)];
        let now = Instant::now();

        // Fast path: ถือ read lock (อ่านพร้อมกันหลาย thread ได้!)
        let expired = {
            let map = shard.read().unwrap_or_else(|e| e.into_inner());
            match map.get(key) {
                Some(entry) if !entry.is_expired(now) => {
                    self.metrics.hits.0.fetch_add(1, Ordering::Relaxed);
                    return Some(entry.value.clone());
                }
                Some(_) => true, // เจอ key แต่หมดอายุแล้ว -> ต้องลบแบบ lazy
                None => false,
            }
        };

        // Lazy expiration cleanup: ขอ write lock เฉพาะเมื่อเจอ key ที่หมดอายุจริง ๆ
        if expired {
            let mut map = shard.write().unwrap_or_else(|e| e.into_inner());
            if map.get(key).is_some_and(|e| e.is_expired(now)) {
                map.remove(key);
            }
        }

        self.metrics.misses.0.fetch_add(1, Ordering::Relaxed);
        None
    }

    pub fn del(&self, key: &str) -> bool {
        self.metrics.dels.0.fetch_add(1, Ordering::Relaxed);
        let shard = &self.shards[Self::shard_index(key)];
        let mut map = shard.write().unwrap_or_else(|e| e.into_inner());
        map.remove(key).is_some()
    }

    pub fn keys(&self) -> Vec<String> {
        let now = Instant::now();
        let mut result = Vec::new();
        for shard in &self.shards {
            let map = shard.read().unwrap_or_else(|e| e.into_inner());
            for (k, entry) in map.iter() {
                if !entry.is_expired(now) {
                    result.push(k.clone());
                }
            }
        }
        result.sort();
        result
    }

    pub fn metrics(&self) -> MetricsSnapshot {
        self.metrics.snapshot()
    }
}

impl Default for ShardedStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn test_store_set_get_del_and_ttl() {
        let store = ShardedStore::new();
        store.set("lang".into(), "rust".into(), None);
        assert_eq!(store.get("lang").as_deref(), Some("rust"));

        // ทดสอบ TTL หมดอายุทันที (Duration::ZERO)
        store.set("temp".into(), "gone".into(), Some(Duration::ZERO));
        thread::sleep(Duration::from_millis(2));
        assert_eq!(store.get("temp"), None);

        assert!(store.del("lang"));
        assert!(!store.del("lang"));

        let snap = store.metrics();
        assert_eq!(snap.sets, 2);
        assert_eq!(snap.gets, 2);
        assert_eq!(snap.hits, 1);
        assert_eq!(snap.misses, 1);
        assert_eq!(snap.dels, 2);
    }
}
