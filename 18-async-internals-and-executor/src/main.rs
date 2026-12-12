// บทที่ 18: Async Internals — `Future`, `Waker` และสร้าง Async Executor จากศูนย์ (ไม่ใช้ Tokio!)
//
// ใน Rust-101 เราใช้ `#[tokio::main]` แล้วทุกอย่างก็ทำงานได้เหมือนเวทมนตร์
// ในบทนี้เราจะเปิดฝากระโปรงดูว่าใต้ `async`/`.await` ทำงานอย่างไรจริง ๆ:
// 1. `async fn` ถูก compiler แปลงเป็น **State Machine** ที่ implement `Future`
// 2. Rust ใช้โมเดล **Poll-based** (lazy): Future จะไม่ทำอะไรเลยจนกว่า Executor จะเรียก `.poll()`
// 3. ถ้ายังไม่พร้อม Future จะเก็บ **`Waker`** ไว้ แล้วคืน `Poll::Pending`
// 4. เมื่อ I/O หรือ Timer เสร็จ -> เรียก **`waker.wake()`** เพื่อปลุก Executor ให้กลับมา poll อีกรอบ!
//
// ในบทนี้เราจะได้สร้างทุกชิ้นด้วยมือใน Pure Standard Library (0 dependencies):
// - `block_on(future)`: รัน Future ตัวเดียวจนจบด้วย `thread::park` / `unpark`
// - `TimerFuture`: Custom `Future` ที่ปลุกด้วย `Waker` เมื่อครบเวลา
// - `YieldNow`: Custom `Future` ที่ยอมคืนคิวให้ task อื่นทำงานก่อน 1 รอบ
// - `MiniExecutor` + `Spawner`: Runtime ที่รันหลาย `async` tasks พร้อมกันแบบ concurrent!

use std::future::Future;
use std::pin::{Pin, pin};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};
use std::thread;
use std::time::{Duration, Instant};

fn main() {
    println!("=== 1. block_on ด้วยมือ (Thread Park/Unpark Waker) ===");
    block_on_demo();

    println!("\n=== 2. Mini Async Executor รันหลาย Tasks พร้อมกัน (Timer + Yield) ===");
    mini_executor_demo();
}

// ---------------------------------------------------------------------------
// 1. Custom `TimerFuture` — เขียน `impl Future` เอง!
// ---------------------------------------------------------------------------
// แสดงให้เห็นวงจรชีวิตของ `Poll::Pending` -> เก็บ `Waker` -> ปลุก -> `Poll::Ready`

struct TimerState {
    completed: bool,
    waker: Option<Waker>,
}

pub struct TimerFuture {
    shared: Arc<Mutex<TimerState>>,
}

impl TimerFuture {
    pub fn new(duration: Duration) -> Self {
        let shared = Arc::new(Mutex::new(TimerState {
            completed: false,
            waker: None,
        }));

        let thread_shared = Arc::clone(&shared);
        thread::spawn(move || {
            thread::sleep(duration);
            let waker_to_wake = {
                let mut state = thread_shared.lock().unwrap();
                state.completed = true;
                // ดึง Waker ออกมาแล้วปล่อย lock *ก่อน* เรียก .wake() เพื่อป้องกัน deadlock!
                state.waker.take()
            };
            if let Some(waker) = waker_to_wake {
                waker.wake();
            }
        });

        Self { shared }
    }
}

impl Future for TimerFuture {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut state = self.shared.lock().unwrap();
        if state.completed {
            Poll::Ready(())
        } else {
            // บันทึก Waker ล่าสุดเสมอ (เพราะ task อาจย้ายไปถูก poll โดย executor/waker อื่น)
            state.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

// ---------------------------------------------------------------------------
// 2. `YieldNow` Future — คืนสิทธิ์ให้ Task อื่นวิ่งก่อน 1 รอบแล้วค่อยกลับมาทำต่อ
// ---------------------------------------------------------------------------

struct YieldNow {
    yielded: bool,
}

fn yield_now() -> YieldNow {
    YieldNow { yielded: false }
}

impl Future for YieldNow {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.yielded {
            Poll::Ready(())
        } else {
            self.yielded = true;
            // ปลุกตัวเองเข้าท้ายคิวทันที เพื่อสลับให้ task อื่นใน executor ได้รันก่อน!
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    }
}

// ---------------------------------------------------------------------------
// 3. `block_on` — Mini Single-Future Runtime ด้วย `thread::park` + `Wake`
// ---------------------------------------------------------------------------

struct ThreadWaker {
    thread: thread::Thread,
}

impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.thread.unpark();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.thread.unpark();
    }
}

pub fn block_on<F: Future>(future: F) -> F::Output {
    let waker = Waker::from(Arc::new(ThreadWaker {
        thread: thread::current(),
    }));
    let mut cx = Context::from_waker(&waker);
    // ปักหมุด future ลงบน stack ด้วย `pin!` (ไม่ต้อง Box!)
    let mut fut = pin!(future);

    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(output) => return output,
            // นอนรอจนกว่า waker.wake() จะเรียก unpark() -> ไม่กิน CPU 100%!
            Poll::Pending => thread::park(),
        }
    }
}

fn block_on_demo() {
    let start = Instant::now();
    let answer = block_on(async {
        println!("  [block_on] เริ่มรอ TimerFuture 30ms...");
        TimerFuture::new(Duration::from_millis(30)).await;
        println!(
            "  [block_on] ตื่นแล้วหลังผ่านไป {}ms!",
            start.elapsed().as_millis()
        );
        42
    });
    println!("block_on คืนค่า: {answer}");
}

// ---------------------------------------------------------------------------
// 4. `MiniExecutor` + `Spawner` — Multi-Task Cooperative Runtime
// ---------------------------------------------------------------------------
// โครงสร้างเหมือน Tokio/smol ฉบับย่อสุด ๆ:
// - `Task` ห่อ `Pin<Box<dyn Future<Output = ()> + Send>>` ไว้ใน `Mutex`
// - `Task` implement `std::task::Wake`: เมื่อถูก wake -> ส่ง `Arc<Task>` เข้า Ready Queue (`mpsc`)
// - `MiniExecutor::run()` ดึง `Arc<Task>` จาก Queue มา `.poll()` ทีละตัวจนกว่าทุก Task จะจบ!

type BoxFuture = Pin<Box<dyn Future<Output = ()> + Send + 'static>>;

struct Task {
    future: Mutex<Option<BoxFuture>>,
    task_sender: SyncSender<Arc<Task>>,
}

impl Wake for Task {
    fn wake(self: Arc<Self>) {
        // โคลน sender ออกมาก่อนส่ง `self` เข้าไปเพื่อไม่ให้ borrow self ค้างอยู่ขณะ move self
        let sender = self.task_sender.clone();
        let _ = sender.send(self);
    }

    fn wake_by_ref(self: &Arc<Self>) {
        let _ = self.task_sender.send(Arc::clone(self));
    }
}

#[derive(Clone)]
pub struct Spawner {
    task_sender: SyncSender<Arc<Task>>,
}

impl Spawner {
    pub fn spawn(&self, future: impl Future<Output = ()> + Send + 'static) {
        let task = Arc::new(Task {
            future: Mutex::new(Some(Box::pin(future))),
            task_sender: self.task_sender.clone(),
        });
        self.task_sender.send(task).expect("ready queue เต็ม");
    }
}

pub struct MiniExecutor {
    ready_queue: Receiver<Arc<Task>>,
}

impl MiniExecutor {
    pub fn new() -> (Self, Spawner) {
        const MAX_QUEUED_TASKS: usize = 1024;
        let (task_sender, ready_queue) = mpsc::sync_channel(MAX_QUEUED_TASKS);
        (Self { ready_queue }, Spawner { task_sender })
    }

    /// รันทุก task จนกว่า Spawner ทั้งหมดจะถูก drop และไม่มี task ค้างในระบบ
    pub fn run(&self) {
        while let Ok(task) = self.ready_queue.recv() {
            let mut slot = task.future.lock().unwrap();
            if let Some(mut future) = slot.take() {
                let waker = Waker::from(Arc::clone(&task));
                let mut cx = Context::from_waker(&waker);
                if future.as_mut().poll(&mut cx).is_pending() {
                    // ยังไม่เสร็จ -> ใส่คืนเข้า slot รอ waker ปลุกรอบหน้า
                    *slot = Some(future);
                }
            }
        }
    }
}

fn mini_executor_demo() {
    let (executor, spawner) = MiniExecutor::new();
    let start = Instant::now();

    spawner.spawn(async move {
        println!("  [Task A] เริ่มทำงาน (t={}ms)", start.elapsed().as_millis());
        TimerFuture::new(Duration::from_millis(40)).await;
        println!("  [Task A] เสร็จแล้ว! (t={}ms)", start.elapsed().as_millis());
    });

    spawner.spawn(async move {
        println!("  [Task B] เริ่มทำงาน (t={}ms)", start.elapsed().as_millis());
        yield_now().await;
        println!(
            "  [Task B] หลัง yield_now 1 รอบ -> รอ 20ms (t={}ms)",
            start.elapsed().as_millis()
        );
        TimerFuture::new(Duration::from_millis(20)).await;
        println!(
            "  [Task B] เสร็จก่อน Task A! (t={}ms)",
            start.elapsed().as_millis()
        );
    });

    // สำคัญ: ต้อง drop `spawner` เพื่อให้ `ready_queue.recv()` จบ loop เมื่อทุก task เสร็จสิ้น!
    drop(spawner);
    executor.run();
    println!(
        "ทุก Task เสร็จพร้อมกันภายใน ~{}ms (วิ่งแบบ concurrent ไม่ใช่ 40+20=60ms!)",
        start.elapsed().as_millis()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_block_on_async_composition() {
        let value = block_on(async {
            yield_now().await;
            TimerFuture::new(Duration::from_millis(10)).await;
            10 + 32
        });
        assert_eq!(value, 42);
    }

    #[test]
    fn test_mini_executor_runs_multiple_tasks_concurrently() {
        let (executor, spawner) = MiniExecutor::new();
        let log = Arc::new(Mutex::new(Vec::new()));

        let log1 = Arc::clone(&log);
        spawner.spawn(async move {
            TimerFuture::new(Duration::from_millis(30)).await;
            log1.lock().unwrap().push("slow");
        });

        let log2 = Arc::clone(&log);
        spawner.spawn(async move {
            TimerFuture::new(Duration::from_millis(5)).await;
            log2.lock().unwrap().push("fast");
        });

        drop(spawner);
        executor.run();

        let entries = log.lock().unwrap();
        assert_eq!(*entries, vec!["fast", "slow"]);
    }
}
