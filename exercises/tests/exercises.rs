use std::borrow::Cow;
use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, Wake, Waker};
use std::thread;

use exercises::*;

#[test]
fn test_ex01_split_kv() {
    assert_eq!(
        ex01_split_kv("host = localhost"),
        Some(("host", "localhost"))
    );
    assert_eq!(ex01_split_kv("key=a=b"), Some(("key", "a=b")));
    assert_eq!(ex01_split_kv("  port = 8080  "), Some(("port", "8080")));
    assert_eq!(ex01_split_kv("no_equals"), None);
    assert_eq!(ex01_split_kv("   = value"), None);
}

#[test]
fn test_ex02_gat_pair_windows() {
    let data = [10, 20, 30, 40];
    let mut iter = PairWindows::new(&data);
    assert_eq!(iter.next_window(), Some(&[10, 20][..]));
    assert_eq!(iter.next_window(), Some(&[20, 30][..]));
    assert_eq!(iter.next_window(), Some(&[30, 40][..]));
    assert_eq!(iter.next_window(), None);

    let short = [1];
    let mut short_iter = PairWindows::new(&short);
    assert_eq!(short_iter.next_window(), None);
}

#[test]
fn test_ex03_typestate_document() {
    let empty_doc = Document::new("Title");
    assert!(empty_doc.publish().is_err());

    let mut doc = Document::new("Rust Advance");
    doc.set_body("Type-state works!");
    let published = doc.publish().expect("publish must succeed");
    assert_eq!(published.render(), "# Rust Advance\nType-state works!");
}

#[test]
fn test_ex04_const_generic_fixed_stack() {
    let mut stack = FixedStack::<String, 2>::new();
    assert!(stack.is_empty());
    assert!(stack.push("first".into()).is_ok());
    assert!(stack.push("second".into()).is_ok());
    assert_eq!(stack.push("third".into()), Err("third".into()));
    assert_eq!(stack.len(), 2);
    assert_eq!(stack.pop().as_deref(), Some("second"));
    assert_eq!(stack.pop().as_deref(), Some("first"));
    assert_eq!(stack.pop(), None);
}

#[test]
fn test_ex05_compose() {
    let f = ex05_compose(|s: &str| s.trim().len(), |n: usize| n * 10);
    assert_eq!(f("  rust  "), 40);
    assert_eq!(f(""), 0);
}

#[test]
fn test_ex06_fibonacci_iterator() {
    let first_eight: Vec<u64> = Fibonacci::new().take(8).collect();
    assert_eq!(first_eight, vec![0, 1, 1, 2, 3, 5, 8, 13]);
}

#[test]
fn test_ex07_cow_collapse_spaces() {
    let clean = ex07_collapse_spaces("hello rust world");
    assert!(
        matches!(clean, Cow::Borrowed("hello rust world")),
        "ต้องคืน Cow::Borrowed เมื่อไม่มีช่องว่างซ้ำ!"
    );

    let messy = ex07_collapse_spaces("hello   rust    world");
    assert_eq!(messy, Cow::<str>::Owned("hello rust world".into()));
}

#[test]
fn test_ex08_memo_square_interior_mutability() {
    let memo = MemoSquare::new();
    assert_eq!(memo.square(5), 25);
    assert_eq!(memo.hits(), 0);
    assert_eq!(memo.square(5), 25);
    assert_eq!(memo.square(5), 25);
    assert_eq!(memo.hits(), 2);
    assert_eq!(memo.square(-4), 16);
    assert_eq!(memo.hits(), 2);
}

#[test]
fn test_ex09_swap_pair_raw_pointers() {
    let mut items = vec!["a".to_string(), "b".to_string(), "c".to_string()];
    assert!(ex09_swap_pair(&mut items, 0, 2).is_ok());
    assert_eq!(items, vec!["c", "b", "a"]);

    assert!(ex09_swap_pair(&mut items, 1, 1).is_ok());
    assert_eq!(items, vec!["c", "b", "a"]);

    assert!(ex09_swap_pair(&mut items, 0, 5).is_err());
}

#[test]
fn test_ex10_scoped_threads_parallel_sum() {
    let nums: Vec<i64> = (1..=10_000).collect();
    assert_eq!(ex10_parallel_sum(&nums, 4), 50_005_000);
    assert_eq!(ex10_parallel_sum(&[], 4), 0);
    assert_eq!(ex10_parallel_sum(&[42], 0), 42);
}

#[test]
fn test_ex11_atomic_max_multithreaded() {
    let tracker = AtomicMax::new(0);
    thread::scope(|s| {
        for base in [100_u64, 500, 900, 300] {
            let t = &tracker;
            s.spawn(move || {
                for offset in 0..50 {
                    t.observe(base + offset);
                }
            });
        }
    });
    assert_eq!(tracker.get(), 949);
}

#[test]
fn test_ex12_countdown_future_and_waker() {
    struct CountingWaker(AtomicUsize);
    impl Wake for CountingWaker {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
        fn wake_by_ref(self: &Arc<Self>) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    let wake_counter = Arc::new(CountingWaker(AtomicUsize::new(0)));
    let waker = Waker::from(Arc::clone(&wake_counter));
    let mut cx = Context::from_waker(&waker);

    let mut fut = pin!(CountdownFuture::new(3, 99));
    assert_eq!(fut.as_mut().poll(&mut cx), Poll::Pending);
    assert_eq!(fut.as_mut().poll(&mut cx), Poll::Pending);
    assert_eq!(fut.as_mut().poll(&mut cx), Poll::Pending);
    assert_eq!(fut.as_mut().poll(&mut cx), Poll::Ready(99));
    assert_eq!(wake_counter.0.load(Ordering::Relaxed), 3);
}
