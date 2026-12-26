//! A cancellable deadline wait. Tokio's millisecond timer wheel is too coarse
//! for 1 ms CAN cycles. Windows uses one sleeping high-resolution timer thread;
//! Linux registers a nonblocking monotonic timerfd with Tokio's I/O reactor.
//! macOS uses one sleeping worker with a replaceable monotonic deadline.
use tokio::time::Instant;

#[cfg(all(target_os = "linux", not(test)))]
use linux as platform;
#[cfg(all(target_os = "macos", not(test)))]
use macos as platform;
#[cfg(all(windows, not(test)))]
use windows as platform;

pub struct DeadlineTimer {
    #[cfg(not(test))]
    native: Option<platform::Timer>,
}

impl DeadlineTimer {
    pub fn new() -> Self {
        Self {
            // Scheduler unit tests deliberately retain Tokio's virtual clock.
            // Native timers have separate real-clock tests on each platform.
            #[cfg(not(test))]
            native: platform::Timer::new().ok(),
        }
    }

    pub async fn sleep_until(&mut self, deadline: Instant) {
        #[cfg(not(test))]
        if let Some(timer) = &mut self.native {
            if timer.wait(deadline.into_std()).await.is_ok() {
                return;
            }
            // Unsupported kernels and native failures retain ordinary
            // async timing. No spin loop and no global timer-resolution change.
            self.native = None;
        }
        tokio::time::sleep_until(deadline).await;
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        io,
        os::fd::{AsRawFd, FromRawFd, OwnedFd},
        ptr,
        time::{Duration, Instant},
    };
    use tokio::io::unix::AsyncFd;

    pub(super) struct Timer(AsyncFd<OwnedFd>);

    impl Timer {
        pub(super) fn new() -> io::Result<Self> {
            // SAFETY: A private monotonic timer, nonblocking and not inherited by exec.
            let fd = unsafe {
                libc::timerfd_create(
                    libc::CLOCK_MONOTONIC,
                    libc::TFD_NONBLOCK | libc::TFD_CLOEXEC,
                )
            };
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: timerfd_create transferred ownership of a new valid descriptor.
            Ok(Self(AsyncFd::new(unsafe { OwnedFd::from_raw_fd(fd) })?))
        }

        fn arm(&self, remaining: Duration) -> io::Result<()> {
            let spec = libc::itimerspec {
                it_interval: libc::timespec {
                    tv_sec: 0,
                    tv_nsec: 0,
                },
                it_value: libc::timespec {
                    tv_sec: remaining.as_secs() as _,
                    tv_nsec: remaining.subsec_nanos() as libc::c_long,
                },
            };
            // SAFETY: Owned timerfd, initialized timespec, no previous-value output.
            if unsafe {
                libc::timerfd_settime(self.0.get_ref().as_raw_fd(), 0, &spec, ptr::null_mut())
            } < 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        pub(super) async fn wait(&mut self, deadline: Instant) -> io::Result<()> {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(());
            }
            self.arm(remaining)?;
            // This guard also disarms on cancellation when RX or a command wins
            // the select. A cancelled expiry cannot satisfy a subsequent wait.
            struct Disarm<'a>(&'a Timer);
            impl Drop for Disarm<'_> {
                fn drop(&mut self) {
                    let _ = self.0.arm(Duration::ZERO);
                }
            }
            let _disarm = Disarm(self);
            loop {
                let mut ready = self.0.readable().await?;
                let result = ready.try_io(|fd| {
                    let mut expirations = 0u64;
                    // SAFETY: Valid nonblocking descriptor and an 8-byte writable buffer.
                    let count = unsafe {
                        libc::read(
                            fd.get_ref().as_raw_fd(),
                            (&mut expirations as *mut u64).cast(),
                            size_of::<u64>(),
                        )
                    };
                    if count < 0 {
                        Err(io::Error::last_os_error())
                    } else if count as usize != size_of::<u64>() {
                        Err(io::Error::other("Short timerfd read"))
                    } else {
                        Ok(())
                    }
                });
                match result {
                    Ok(Err(error)) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Ok(result) => return result,
                    Err(_) => continue, // Stale readiness: try_io clears the reactor flag.
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[tokio::test]
        async fn native_wait_cancels_rearms_and_never_finishes_early() {
            let mut timer = Timer::new().unwrap();
            let start = Instant::now();
            assert!(
                tokio::time::timeout(
                    Duration::from_millis(2),
                    timer.wait(start + Duration::from_secs(1))
                )
                .await
                .is_err()
            );
            for _ in 0..20 {
                let deadline = Instant::now() + Duration::from_micros(500);
                tokio::time::timeout(Duration::from_secs(1), timer.wait(deadline))
                    .await
                    .unwrap()
                    .unwrap();
                assert!(Instant::now() >= deadline);
            }
            // Leave an expired unread timer behind, cancel its waiter, then rearm.
            {
                let wait = timer.wait(Instant::now() + Duration::from_micros(100));
                tokio::pin!(wait);
                std::future::poll_fn(|cx| {
                    assert!(wait.as_mut().poll(cx).is_pending());
                    std::task::Poll::Ready(())
                })
                .await;
                std::thread::sleep(Duration::from_millis(2));
            }
            let deadline = Instant::now() + Duration::from_millis(2);
            timer.wait(deadline).await.unwrap();
            assert!(Instant::now() >= deadline);
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::{
        ffi::c_void,
        future::Future,
        io,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        pin::Pin,
        ptr,
        sync::{Arc, Mutex},
        task::{Context, Poll, Waker},
        thread::{self, JoinHandle},
        time::Instant,
    };

    type Handle = *mut c_void;
    const INFINITE: u32 = u32::MAX;
    const WAIT_FAILED: u32 = u32::MAX;
    const CREATE_WAITABLE_TIMER_HIGH_RESOLUTION: u32 = 2;
    const TIMER_ACCESS: u32 = 0x0010_0002; // SYNCHRONIZE | TIMER_MODIFY_STATE

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateWaitableTimerExW(
            attributes: *const c_void,
            name: *const u16,
            flags: u32,
            access: u32,
        ) -> Handle;
        fn CreateEventW(
            attributes: *const c_void,
            manual_reset: i32,
            initial: i32,
            name: *const u16,
        ) -> Handle;
        fn SetEvent(event: Handle) -> i32;
        fn SetWaitableTimer(
            timer: Handle,
            due: *const i64,
            period: i32,
            callback: Option<unsafe extern "system" fn(*mut c_void, u32, u32)>,
            context: *mut c_void,
            resume: i32,
        ) -> i32;
        fn CancelWaitableTimer(timer: Handle) -> i32;
        fn WaitForMultipleObjects(
            count: u32,
            handles: *const Handle,
            all: i32,
            milliseconds: u32,
        ) -> u32;
    }

    fn own(handle: Handle) -> io::Result<OwnedHandle> {
        if handle.is_null() {
            Err(io::Error::last_os_error())
        } else {
            // SAFETY: Only successful creation results enter here, with unique ownership.
            Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
        }
    }

    #[derive(Default)]
    struct State {
        deadline: Option<Instant>,
        waker: Option<Waker>,
        stopped: bool,
        error: Option<String>,
    }

    struct Shared {
        state: Mutex<State>,
        changed: OwnedHandle,
    }

    impl Shared {
        fn notify(&self) {
            // SAFETY: The event remains owned for the entire worker lifetime.
            unsafe {
                SetEvent(self.changed.as_raw_handle());
            }
        }
    }

    pub(super) struct Timer {
        shared: Arc<Shared>,
        thread: Option<JoinHandle<()>>,
    }

    impl Timer {
        pub(super) fn new() -> io::Result<Self> {
            // SAFETY: Unnamed, non-inheritable auto-reset synchronization objects.
            let native = own(unsafe {
                CreateWaitableTimerExW(
                    ptr::null(),
                    ptr::null(),
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_ACCESS,
                )
            })?;
            let changed = own(unsafe { CreateEventW(ptr::null(), 0, 0, ptr::null()) })?;
            let shared = Arc::new(Shared {
                state: Mutex::default(),
                changed,
            });
            let worker = Arc::clone(&shared);
            let thread = thread::Builder::new()
                .name("CAN deadline timer".into())
                .spawn(move || {
                    if let Err(error) = run(&worker, &native) {
                        let waker = {
                            let mut state = worker.state.lock().unwrap();
                            state.error = Some(error.to_string());
                            state.waker.take()
                        };
                        if let Some(waker) = waker {
                            waker.wake();
                        }
                    }
                })?;
            Ok(Self {
                shared,
                thread: Some(thread),
            })
        }

        pub(super) fn wait(&mut self, deadline: Instant) -> Wait<'_> {
            Wait {
                timer: self,
                deadline,
            }
        }
    }

    impl Drop for Timer {
        fn drop(&mut self) {
            self.shared.state.lock().unwrap().stopped = true;
            self.shared.notify();
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    pub(super) struct Wait<'a> {
        timer: &'a mut Timer,
        deadline: Instant,
    }

    impl Future for Wait<'_> {
        type Output = io::Result<()>;

        fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
            let mut state = self.timer.shared.state.lock().unwrap();
            if let Some(error) = &state.error {
                return Poll::Ready(Err(io::Error::other(error.clone())));
            }
            if Instant::now() >= self.deadline {
                return Poll::Ready(Ok(()));
            }
            let rearm = state.deadline != Some(self.deadline);
            state.deadline = Some(self.deadline);
            state.waker = Some(cx.waker().clone());
            if rearm {
                self.timer.shared.notify();
            }
            Poll::Pending
        }
    }

    impl Drop for Wait<'_> {
        fn drop(&mut self) {
            let mut state = self.timer.shared.state.lock().unwrap();
            state.deadline = None;
            state.waker = None;
            self.timer.shared.notify();
        }
    }

    fn run(shared: &Shared, timer: &OwnedHandle) -> io::Result<()> {
        let handles = [shared.changed.as_raw_handle(), timer.as_raw_handle()];
        loop {
            let deadline = {
                let state = shared.state.lock().unwrap();
                if state.stopped {
                    return Ok(());
                }
                state.deadline
            };
            let count = if let Some(deadline) = deadline {
                let now = Instant::now();
                if now >= deadline {
                    let waker = {
                        let mut state = shared.state.lock().unwrap();
                        // An old timer expiry cannot complete a newer wait.
                        if state.deadline == Some(deadline) {
                            state.deadline = None;
                            state.waker.take()
                        } else {
                            None
                        }
                    };
                    if let Some(waker) = waker {
                        waker.wake();
                    }
                    continue;
                }
                // Negative values are relative due times in 100 ns units.
                let ticks = (deadline - now)
                    .as_nanos()
                    .div_ceil(100)
                    .min(i64::MAX as u128) as i64;
                let due = -ticks.max(1);
                // SAFETY: Owned timer, valid due-time pointer; no callback or context.
                if unsafe {
                    SetWaitableTimer(timer.as_raw_handle(), &due, 0, None, ptr::null_mut(), 0)
                } == 0
                {
                    return Err(io::Error::last_os_error());
                }
                2
            } else {
                // SAFETY: The owned timer is valid; no active wait needs its result.
                unsafe {
                    CancelWaitableTimer(timer.as_raw_handle());
                }
                1
            };
            // SAFETY: All handles remain owned until after the worker has joined.
            if unsafe { WaitForMultipleObjects(count, handles.as_ptr(), 0, INFINITE) }
                == WAIT_FAILED
            {
                return Err(io::Error::last_os_error());
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::time::Duration;

        #[tokio::test]
        async fn native_wait_cancels_rearms_and_never_finishes_early() {
            let mut timer = Timer::new().unwrap();
            let start = Instant::now();
            // Cancel a long wait, then reuse the same timer for short deadlines.
            assert!(
                tokio::time::timeout(
                    Duration::from_millis(2),
                    timer.wait(start + Duration::from_secs(1))
                )
                .await
                .is_err()
            );
            for _ in 0..20 {
                let deadline = Instant::now() + Duration::from_micros(500);
                tokio::time::timeout(Duration::from_secs(1), timer.wait(deadline))
                    .await
                    .unwrap()
                    .unwrap();
                assert!(Instant::now() >= deadline);
            }
            // Dropping the timer interrupts its idle wait and joins the thread.
            drop(timer);
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::{
        io,
        sync::{Arc, Condvar, Mutex},
        thread::{self, JoinHandle},
        time::Instant,
    };
    use tokio::sync::oneshot;

    #[derive(Default)]
    struct State {
        next: Option<(Instant, oneshot::Sender<()>)>,
        stopped: bool,
    }

    #[derive(Default)]
    struct Worker {
        state: Mutex<State>,
        changed: Condvar,
    }

    impl Worker {
        fn run(&self) {
            let mut state = self.state.lock().unwrap();
            while !state.stopped {
                if let Some((deadline, _)) = &state.next {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        let (_, wake) = state.next.take().unwrap();
                        drop(state);
                        let _ = wake.send(());
                        state = self.state.lock().unwrap();
                    } else {
                        state = self.changed.wait_timeout(state, left).unwrap().0;
                    }
                } else {
                    state = self.changed.wait(state).unwrap();
                }
            }
        }
    }

    pub(super) struct Timer {
        worker: Arc<Worker>,
        thread: Option<JoinHandle<()>>,
    }

    impl Timer {
        pub(super) fn new() -> io::Result<Self> {
            let worker = Arc::new(Worker::default());
            let timer = worker.clone();
            let thread = thread::Builder::new()
                .name("CAN deadline timer".into())
                .spawn(move || timer.run())?;
            Ok(Self {
                worker,
                thread: Some(thread),
            })
        }

        pub(super) async fn wait(&mut self, deadline: Instant) -> io::Result<()> {
            if deadline <= Instant::now() {
                return Ok(());
            }
            // Dropping the receiver cancels this wait. A busy bus can replace
            // the pending deadline without accumulating work or stale wakes.
            let (wake, ready) = oneshot::channel();
            self.worker.state.lock().unwrap().next = Some((deadline, wake));
            self.worker.changed.notify_one();
            ready.await.map_err(io::Error::other)
        }
    }

    impl Drop for Timer {
        fn drop(&mut self) {
            self.worker.state.lock().unwrap().stopped = true;
            self.worker.changed.notify_one();
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    #[tokio::test]
    async fn cancellation_and_rearming_preserve_the_new_deadline() {
        use std::time::Duration;
        let mut timer = Timer::new().unwrap();
        assert!(
            tokio::time::timeout(
                Duration::from_millis(2),
                timer.wait(Instant::now() + Duration::from_secs(10))
            )
            .await
            .is_err()
        );
        for _ in 0..20 {
            let deadline = Instant::now() + Duration::from_micros(500);
            tokio::time::timeout(Duration::from_secs(1), timer.wait(deadline))
                .await
                .unwrap()
                .unwrap();
            assert!(Instant::now() >= deadline);
        }
    }
}
