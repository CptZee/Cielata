//! Only read-only provider GETs enter this queue. Mutations and player control
//! stay independent of slow catalogs.
use super::{Job, Reply, egui, fetch};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock, mpsc},
};
type Client = (mpsc::Sender<Reply>, egui::Context, std::sync::Weak<()>);
type Pending = Arc<Mutex<HashMap<String, Vec<Client>>>>;
struct Pool {
    pending: Pending,
    tx: mpsc::SyncSender<String>,
}
impl Pool {
    fn new(count: usize, capacity: usize, load: fn(&str) -> Reply) -> Self {
        let pending = Pending::default();
        let (tx, rx) = mpsc::sync_channel::<String>(capacity);
        let rx = Arc::new(Mutex::new(rx));
        for n in 0..count {
            let (rx, pending) = (rx.clone(), pending.clone());
            std::thread::Builder::new()
                .name(format!("provider-{n}"))
                .spawn(move || {
                    loop {
                        let Ok(url) = rx.lock().unwrap().recv() else {
                            break;
                        };
                        {
                            let mut jobs = pending.lock().unwrap();
                            if jobs.get(&url).is_none_or(|list| {
                                list.iter().all(|(_, _, alive)| alive.strong_count() == 0)
                            }) {
                                jobs.remove(&url);
                                continue;
                            }
                        }
                        let result = std::panic::catch_unwind(|| load(&url))
                            .unwrap_or_else(|_| Err("Provider request interrupted".into()));
                        let mut clients = pending.lock().unwrap().remove(&url).unwrap_or_default();
                        // Avoid copying the common single-subscriber response.
                        clients.retain(|(_, _, alive)| alive.strong_count() > 0);
                        if let Some((tx, ctx, _)) = clients.pop() {
                            for (other, context, _) in clients {
                                if other.send(result.clone()).is_ok() {
                                    context.request_repaint();
                                }
                            }
                            if tx.send(result).is_ok() {
                                ctx.request_repaint();
                            }
                        }
                    }
                })
                .expect("provider worker");
        }
        Self { pending, tx }
    }
    fn submit(&self, ctx: &egui::Context, url: String) -> Job {
        let (tx, rx) = mpsc::channel();
        let mut pending = self.pending.lock().unwrap();
        let clients = pending.entry(url.clone()).or_default();
        if clients.is_empty() && self.tx.try_send(url.clone()).is_err() {
            pending.remove(&url);
            return Job {
                _interest: None,
                rx,
                result: Some(Err("Providers are busy. Try again shortly.".into())),
            };
        }
        let alive = Arc::new(());
        clients.push((tx, ctx.clone(), Arc::downgrade(&alive)));
        Job {
            _interest: Some(alive),
            rx,
            result: None,
        }
    }
}
pub(super) fn start(ctx: &egui::Context, url: String) -> Job {
    static POOL: OnceLock<Pool> = OnceLock::new();
    POOL.get_or_init(|| Pool::new(5, 96, fetch))
        .submit(ctx, url)
}
#[test]
fn coalesces_only_concurrent_reads() {
    use std::sync::atomic::{AtomicUsize, Ordering::*};
    use std::time::Duration;
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    static GATE: Mutex<()> = Mutex::new(());
    let gate = GATE.lock().unwrap();
    let pool = Pool::new(1, 3, |_| {
        let _lock = GATE.lock().unwrap();
        Ok(CALLS.fetch_add(1, SeqCst).into())
    });
    let c = egui::Context::default();
    let first = pool.submit(&c, "a".into());
    let second = pool.submit(&c, "a".into());
    let third = pool.submit(&c, "b".into());
    drop(gate);
    let read = |j: Job| j.rx.recv_timeout(Duration::from_secs(3)).unwrap().unwrap();
    assert_eq!(read(first), read(second));
    assert_eq!(read(third), 1);
    assert_eq!(read(pool.submit(&c, "a".into())), 2);
}

#[test]
fn abandoned_requests_do_not_run() {
    use std::sync::atomic::{AtomicBool, Ordering::*};
    use std::time::Duration;
    static STARTED: AtomicBool = AtomicBool::new(false);
    static UNWANTED: AtomicBool = AtomicBool::new(false);
    static GATE: Mutex<()> = Mutex::new(());
    let gate = GATE.lock().unwrap();
    let pool = Pool::new(1, 2, |url| {
        if url == "first" {
            STARTED.store(true, SeqCst);
            drop(GATE.lock().unwrap());
        }
        if url == "obsolete" {
            UNWANTED.store(true, SeqCst);
        }
        Ok(url.into())
    });
    let ctx = egui::Context::default();
    let first = pool.submit(&ctx, "first".into());
    for _ in 0..1000 {
        if STARTED.load(SeqCst) {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(STARTED.load(SeqCst));
    drop(pool.submit(&ctx, "obsolete".into()));
    let last = pool.submit(&ctx, "last".into());
    assert!(
        pool.submit(&ctx, "overflow".into())
            .result
            .unwrap()
            .is_err()
    );
    drop(gate);
    for j in [first, last] {
        assert!(j.rx.recv_timeout(Duration::from_secs(3)).unwrap().is_ok());
    }
    assert!(!UNWANTED.load(SeqCst));
}
