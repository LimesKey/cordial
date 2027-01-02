//! Where a stuck thread is can be read from another one, past code glibc knows
//! nothing of, without disturbing a wait (ADR-078).
#![allow(unsafe_code)]

use std::ffi::{c_int, c_void};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use cordial_host_core::startup_watch::thread_stack;
use cordial_runtime::crash_handler::thread_places;

type Call = extern "C" fn(*const c_void);

/// Machine code in a file that no loader has mapped, as the engine's is to glibc. It
/// calls the function in its first argument with its second, and has no unwind table.
fn unknown_code() -> extern "C" fn(Call, *const c_void) {
    #[cfg(target_arch = "x86_64")]
    // sub rsp, 8; mov rax, rdi; mov rdi, rsi; call rax; add rsp, 8; ret
    let code: [u8; 17] =
        [0x48, 0x83, 0xec, 8, 0x48, 0x89, 0xf8, 0x48, 0x89, 0xf7, 0xff, 0xd0, 0x48, 0x83, 0xc4, 8, 0xc3];
    #[cfg(target_arch = "aarch64")]
    // str x30, [sp, #-16]!; mov x8, x0; mov x0, x1; blr x8; ldr x30, [sp], #16; ret
    let code = [0xf81f_0ffeu32, 0xaa00_03e8, 0xaa01_03e0, 0xd63f_0100, 0xf841_07fe, 0xd65f_03c0].map(u32::to_le_bytes);
    #[cfg(target_arch = "aarch64")]
    let code = code.as_flattened();
    // SAFETY: a new file is mapped, and the code in it has the signature returned.
    unsafe {
        let fd = libc::memfd_create(c"unknown.so".as_ptr(), 0);
        assert_eq!(libc::write(fd, code.as_ptr().cast(), code.len()), code.len() as isize);
        let at = libc::mmap(std::ptr::null_mut(), 4096, libc::PROT_READ | libc::PROT_EXEC, libc::MAP_PRIVATE, fd, 0);
        assert_ne!(at, libc::MAP_FAILED, "{}", std::io::Error::last_os_error());
        std::mem::transmute::<*mut c_void, extern "C" fn(Call, *const c_void)>(at)
    }
}

extern "C" fn wait(until: *const c_void) {
    // SAFETY: the receiver outlives the thread this runs on.
    let _ = unsafe { &*until.cast::<mpsc::Receiver<()>>() }.recv();
}

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn spin(_: *const c_void) {
    while !STOP.load(Ordering::Relaxed) {
        std::hint::spin_loop();
    }
}

fn run<T: Send + 'static>(call: Call, until: T, prepare: fn()) -> (u32, std::thread::JoinHandle<()>) {
    let code = unknown_code();
    let (tx, rx) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        prepare();
        // SAFETY: takes nothing and cannot fail.
        tx.send(unsafe { libc::gettid() } as u32).unwrap();
        code(call, std::ptr::from_ref(&until).cast());
    });
    let tid = rx.recv().unwrap();
    std::thread::sleep(Duration::from_millis(200));
    (tid, thread)
}

/// Whether `places` go through the unknown code and on to what called it.
fn past_the_unknown(places: &[String]) -> bool {
    let at = places.iter().position(|p| p.contains("unknown.so"));
    at.is_some_and(|at| places[at + 1..].iter().any(|p| p.contains("stuck_thread")))
}

fn no_signals() {
    // SAFETY: a set that is filled before use, and only this thread's mask.
    unsafe {
        let mut all: libc::sigset_t = std::mem::zeroed();
        libc::sigfillset(&mut all);
        libc::pthread_sigmask(libc::SIG_BLOCK, &all, std::ptr::null_mut());
    }
}

/// One test, as two captures must not run at once.
#[test]
fn a_stuck_thread_says_where_it_is() {
    // Waiting, and deaf to signals, so that the answer cannot have come from one.
    let (go, until) = mpsc::channel::<()>();
    let (tid, thread) = run(wait, until, no_signals);
    let places = thread_places(tid, 90).expect("a waiting thread can be read");
    println!("waiting: {places:#?}");
    assert!(past_the_unknown(&places), "{places:#?}");
    assert_eq!(thread_places(tid, 3).unwrap().len(), 4);
    assert!(places.iter().all(|p| !p.contains("0x") || p.contains("+0x")), "a bare address: {places:#?}");
    drop(go);
    thread.join().unwrap();
    assert!(thread_places(tid, 20).is_none(), "a thread that is gone");

    // The control: the unwinder gets no further than the unknown code.
    let (go, until) = mpsc::channel::<()>();
    let (tid, thread) = run(wait, until, || ());
    let unwound = thread_stack(i64::from(tid)).unwrap();
    println!("unwound: {unwound:#?}");
    assert!(unwound.iter().any(|f| f.contains("unknown.so")) && !past_the_unknown(&unwound), "{unwound:#?}");
    assert!(past_the_unknown(&thread_places(tid, 90).unwrap()));
    drop(go);
    thread.join().unwrap();

    // Spinning, which takes a signal. It goes on as if nothing had happened.
    let (tid, thread) = run(spin, (), || ());
    let places = thread_places(tid, 90).expect("a spinning thread answers");
    println!("spinning: {places:#?}");
    assert!(places[0].contains("stuck_thread") && past_the_unknown(&places), "{places:#?}");

    // Not if the program has a use of its own for the signal.
    extern "C" fn theirs(_: c_int) {}
    // SAFETY: a handler that does nothing.
    unsafe { libc::signal(libc::SIGUSR2, theirs as *const () as usize) };
    assert!(thread_places(tid, 20).is_none());
    // SAFETY: back to what it was.
    unsafe { libc::signal(libc::SIGUSR2, libc::SIG_DFL) };
    STOP.store(true, Ordering::Relaxed);
    thread.join().unwrap();
}
