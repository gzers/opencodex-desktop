//! Process-local admission for immutable startup storage bindings.
//! A successful binding save latches admission closed until process restart.
//! No waiting, cancellation, filesystem work or lock inversion under the mutex.
use crate::errors::{AppError, AppResult};
use std::collections::BTreeMap;
use std::panic::Location;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Writer {
    Operation(&'static str),
    Site(&'static Location<'static>),
}

pub(crate) enum Busy {
    Frozen,
    Writers(BTreeMap<Writer, usize>),
}

impl std::fmt::Display for Busy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Frozen => f.write_str("binding frozen"),
            Self::Writers(writers) => {
                for (index, (writer, count)) in writers.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    match writer {
                        Writer::Operation(name) => f.write_str(name)?,
                        Writer::Site(site) => {
                            let file = std::path::Path::new(site.file())
                                .file_name()
                                .and_then(|name| name.to_str())
                                .unwrap_or("unknown");
                            write!(f, "{file}:{}", site.line())?;
                        }
                    }
                    write!(f, " x{count}")?;
                }
                Ok(())
            }
        }
    }
}

#[derive(Default)]
struct State {
    active: BTreeMap<Writer, usize>,
    frozen: bool,
}
#[derive(Default)]
pub(crate) struct WriterGate(Mutex<State>, #[cfg(test)] tokio::sync::Notify);
impl WriterGate {
    #[track_caller]
    pub(crate) fn admit(self: &Arc<Self>) -> AppResult<Admission> {
        self.admit_writer(Writer::Site(Location::caller()))
    }
    pub(crate) fn admit_operation(
        self: &Arc<Self>,
        operation: &'static str,
    ) -> AppResult<Admission> {
        self.admit_writer(Writer::Operation(operation))
    }
    fn admit_writer(self: &Arc<Self>, writer: Writer) -> AppResult<Admission> {
        let mut state = self.0.lock().map_err(|_| closed())?;
        if state.frozen {
            return Err(closed());
        }
        *state.active.entry(writer).or_default() += 1;
        Ok(Admission(self.clone(), writer))
    }
    pub(crate) fn freeze(self: &Arc<Self>) -> AppResult<Option<BindingSave>> {
        Ok(self.try_binding_save()?.ok())
    }
    pub(crate) fn try_binding_save(self: &Arc<Self>) -> AppResult<Result<BindingSave, Busy>> {
        let mut state = self.0.lock().map_err(|_| closed())?;
        if state.frozen {
            return Ok(Err(Busy::Frozen));
        }
        if !state.active.is_empty() {
            return Ok(Err(Busy::Writers(state.active.clone())));
        }
        state.frozen = true;
        Ok(Ok(BindingSave {
            gate: self.clone(),
            committed: false,
        }))
    }
    pub(crate) fn frozen(&self) -> bool {
        self.0.lock().map_or(true, |state| state.frozen)
    }
    /// Test observers await the real final admission drop without repeatedly
    /// taking the same mutex needed by that drop. Production has no notifier.
    #[cfg(test)]
    pub(crate) async fn wait_until_idle_for_test(&self) -> AppResult<()> {
        loop {
            let notified = self.1.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let idle = { self.0.lock().map_err(|_| closed())?.active.is_empty() };
            if idle {
                return Ok(());
            }
            notified.await;
        }
    }
}
pub(crate) fn global() -> Arc<WriterGate> {
    static GATE: OnceLock<Arc<WriterGate>> = OnceLock::new();
    GATE.get_or_init(|| Arc::new(WriterGate::default())).clone()
}
fn closed() -> AppError {
    AppError::FileSystem {
        operation: "storage binding".into(),
        detail: "数据目录绑定正在切换或已保存；请重启管理器后再执行写入。".into(),
    }
}
pub(crate) struct Admission(Arc<WriterGate>, Writer);
impl Drop for Admission {
    fn drop(&mut self) {
        if let Ok(mut state) = self.0 .0.lock() {
            let count = state.active.get_mut(&self.1).expect("admitted writer");
            *count -= 1;
            if *count == 0 {
                state.active.remove(&self.1);
            }
            #[cfg(test)]
            {
                let idle = state.active.is_empty();
                drop(state);
                if idle {
                    self.0 .1.notify_waiters();
                }
            }
        }
    }
}
pub(crate) struct BindingSave {
    gate: Arc<WriterGate>,
    committed: bool,
}
impl BindingSave {
    pub(crate) fn permits(&self, gate: &Arc<WriterGate>) -> bool {
        Arc::ptr_eq(&self.gate, gate) && !self.committed
    }
    /// Only latch once the binding is persisted and differs from startup services.
    pub(crate) fn commit(mut self) {
        self.committed = true;
    }
}
impl Drop for BindingSave {
    fn drop(&mut self) {
        if !self.committed {
            if let Ok(mut state) = self.gate.0.lock() {
                state.frozen = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refusal_identifies_writers_at_decision_time_even_after_they_finish() {
        let gate = Arc::new(WriterGate::default());
        let first = gate.admit_operation("query").unwrap();
        let second = gate.admit_operation("query").unwrap();
        let other = gate.admit_operation("save").unwrap();
        let snapshot = gate.try_binding_save().unwrap().err().unwrap();
        drop(first);
        drop(other);
        assert_eq!(
            gate.try_binding_save().unwrap().err().unwrap().to_string(),
            "query x1"
        );
        drop(second);
        assert_eq!(snapshot.to_string(), "query x2, save x1");
        let binding = gate.try_binding_save().unwrap().ok().unwrap();
        assert_eq!(
            gate.try_binding_save().unwrap().err().unwrap().to_string(),
            "binding frozen"
        );
        drop(binding);
        assert!(gate.freeze().unwrap().is_some());
    }
    #[test]
    fn busy_save_refuses_without_stopping_or_releasing_existing_writer() {
        let gate = Arc::new(WriterGate::default());
        let worker = gate.admit().unwrap();
        assert!(gate.freeze().unwrap().is_none());
        assert!(!gate.frozen());
        drop(worker);
        let binding = gate.freeze().unwrap().unwrap();
        assert!(gate.admit().is_err());
        drop(binding); // Validation failure or panic restores admission.
        assert!(gate.admit().is_ok());
    }
    #[test]
    fn persisted_binding_stays_closed_until_a_new_process_gate() {
        let gate = Arc::new(WriterGate::default());
        gate.freeze().unwrap().unwrap().commit();
        assert!(gate.frozen());
        assert!(gate.admit().is_err());
        assert!(gate.freeze().unwrap().is_none());
        assert!(Arc::new(WriterGate::default()).admit().is_ok());
    }
    #[test]
    fn racing_admission_and_binding_save_never_overlap() {
        for _ in 0..100 {
            let gate = Arc::new(WriterGate::default());
            let barrier = Arc::new(std::sync::Barrier::new(2));
            let worker_gate = gate.clone();
            let worker_barrier = barrier.clone();
            let worker = std::thread::spawn(move || {
                worker_barrier.wait();
                worker_gate.admit()
            });
            barrier.wait();
            let save = gate.freeze().unwrap();
            let admission = worker.join().unwrap();
            assert!(!(save.is_some() && admission.is_ok()));
        }
    }

    #[test]
    fn idle_observer_wakes_after_final_admission_without_releasing_it() {
        use std::future::Future;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::task::{Context, Poll, Wake, Waker};

        struct Counter(AtomicUsize);
        impl Wake for Counter {
            fn wake(self: Arc<Self>) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }

        let gate = Arc::new(WriterGate::default());
        let first = gate.admit().unwrap();
        let last = gate.admit().unwrap();
        let counter = Arc::new(Counter(AtomicUsize::new(0)));
        let waker = Waker::from(counter.clone());
        let mut context = Context::from_waker(&waker);
        let mut idle = std::pin::pin!(gate.wait_until_idle_for_test());
        assert!(matches!(idle.as_mut().poll(&mut context), Poll::Pending));
        drop(first);
        assert_eq!(counter.0.load(Ordering::SeqCst), 0);
        assert!(gate.freeze().unwrap().is_none());
        drop(last);
        assert!(counter.0.load(Ordering::SeqCst) > 0);
        assert!(matches!(
            idle.as_mut().poll(&mut context),
            Poll::Ready(Ok(()))
        ));
        assert!(gate.freeze().unwrap().is_some());
    }
}
