# ADR-078: A crash describes itself, and then happens as before

**Status:** proposed, 2026-12-21.
**Related:** [ADR-001](ADR-001-in-process-hooking.md) (no in-process hooking), [ADR-075](ADR-075-one-log-filter.md) (the log this writes into)

## Decision

`cordial-run` handles `SIGSEGV`, `SIGBUS`, `SIGILL`, `SIGFPE`, `SIGTRAP`,
`SIGABRT` and `SIGXCPU`. The handler prints a report to stderr, which the launcher shows on
the crash page and writes to the session file:

- the signal, its code, and the fault address or the process that sent it
- for `SIGXCPU`, whether the thread is realtime, and the limits on processor time
- the thread's name and id, and its registers
- the program counter as `libroblox.so+0x1234`
- up to 24 code addresses found on the stack, in the same form

Then it puts back the action it replaced and queues the same signal again, so
the exit status, the core dump and Rust's "has overflowed its stack" message are
what they were. Every engine thread gets an alternate signal stack, or its own
stack overflow could not be reported.

A Rust panic, in every Cordial program, is followed by its backtrace. Setting
`RUST_BACKTRACE` to anything puts Rust's own behaviour back.

## Why this is not what ADR-001 rejects

It changes nothing the engine does. No engine code or memory is written, no
engine function is replaced, and the handler runs only once the process is
already ending. It never resumes the engine, skips the instruction or retries.
What it reads is the crashing thread's registers and stack and the process's
memory map, all of which are in the core dump the kernel writes anyway.

Three things keep it there, and a change to any of them needs this record changed:

- No plugin, setting or message can reach the handler or supply one.
- It does not return to the engine, unlike `old_cpu`'s `SIGILL` handler, which
  exists to do that and stays in front of this one where it is needed, and the signal
  for [a freeze](#a-freeze-uses-the-same-scan), which notes two registers.
- The engine's own `sigaction` calls are obeyed. If a Roblox build installs a
  crash handler, that one wins and this report is lost. The x86-64 engine
  2.749.0.1427 installed none in 75 seconds signed out: it only set `SIGPIPE`.

## SIGXCPU

The kernel sends it when the process passes the soft `RLIMIT_CPU`, or a realtime thread
runs past the soft `RLIMIT_RTTIME` without sleeping, and prefers the thread running then
([`check_rlimit`](https://github.com/torvalds/linux/blob/master/kernel/time/posix-cpu-timers.c)).
For a realtime limit that is the one at fault; for the process's it need not be. It adds a second to the soft limit at the same time,
which is the value the report shows. A limit that was there when the client started is
logged at the start.

In #758 two things came together. An engine thread named `Main` asks for the highest
`SCHED_FIFO` priority at its start (`libroblox.so+0x20ccb03` in 2.751.0.1608), which Android refuses to every app, and a PC whose user
may use realtime grants it, as CachyOS does to the `audio` group. The threads it starts
inherit it. A report from 0.37.10 had that thread and two workers realtime, and a soft limit
of 50 ms with a hard one of 200 ms. Cordial now refuses the request as Android does, in
`bionic/mod.rs`.

`INFERRED`: the limit came from Firefox, which sets exactly those two on itself when it
plays sound, and a game started from a link inherits them. PipeWire's `module-rt` gives the
soft and hard limit the same value by default, and the kernel then sends `SIGKILL` and no
`SIGXCPU`.

## Why it is written the way it is

The handler can run with any lock held and the heap broken, so it uses no
allocation, no locks and no `tracing`. That is also why it has its own reader of
`/proc/self/maps`: `dladdr` does not know a library that Cordial's own linker
loaded.

The stack is scanned for code addresses rather than unwound. glibc's
`backtrace()` can take the loader's lock, and it stops at the first frame of a library glibc
did not load, as the engine is, because it has no unwind table for it
(`crates/cordial-runtime/tests/stuck_thread.rs`). The scan can list an address
left over from an earlier call, and the report says so.

The report stays in the user's own log until they share it. If they turned on
[log reports](ADR-101-log-reports-are-opt-in-and-filtered.md), it is sent without the
registers. A register can hold up to eight bytes of anything, part of a typed password
included; that was judged a fair price for knowing which pointer was bad.

## A freeze uses the same scan

When nothing has been drawn for 10 seconds with the window in front, `freeze_watch.rs` logs
the same kind of list, once per freeze: 20 addresses for the thread that presents, 20 for the
main thread if its loop stopped too, and 8 for each of up to three others that use half a core
or more. Up to 0.37.10 only spinning threads were asked, after 30 seconds and with
`backtrace()`, and none of 122 log reports had a stack in it.

This reads a stack in a game that may go on, so it does less:

- The freeze watch's own thread reads, through `/proc/self/mem`, which returns an error where
  memory is not mapped. Nothing is read while frames arrive.
- A waiting thread is not touched. `/proc/self/task/<tid>/syscall` has its stack pointer and
  program counter, and the kernel lets a process read its own threads' without asking Yama or
  another security module.
- A running thread has no such line, and gets `SIGUSR2`. The handler notes two registers and
  returns. None is sent if the engine has a handler of its own for it. If the thread starts to
  wait just before the signal arrives, that wait can end early with `EINTR`. One that blocks
  signals, as llvmpipe's do, gives no stack while it runs.
- It takes none of the loader's locks, so a thread stuck while it holds one is still reported.
  That is why no function names of system libraries are given.

An address outside every file is written as what it is, without the number, as these lines go
into log reports whole.

Measured on 2027-01-02. In a Flatpak with Yama's `ptrace_scope` at 1, waiting and spinning threads
were both read. A signed-out client on 2.751.0.1608, in a build changed to treat its OpenGL ES
drawing as stopped, had all its 87 threads read 20 times over, a debug build taking 7 ms for
one. It ran on for 18 seconds and exited with status 0. Not seen yet: a real freeze, Vulkan, and Roblox on
aarch64, where only the test has run. OpenGL ES swaps were not counted then, so stopped drawing
there was not noticed, and an engine that fell back to it after asking for Vulkan was reported as
frozen while it drew. They count now.

## SIGTERM and SIGINT

Not crashes, but a launch ended by one looked the same whoever sent it (#761). From the
start of the process `stop_signal.rs` logs the sender's process id and name, and its
parent's. The names go on a line of their own, with a target that
[log reports](ADR-101-log-reports-are-opt-in-and-filtered.md) leave out, as another
program's name says something about the user's PC. A report has the signal and the
process ids, and the session's log has both lines. Once the pump runs, the signal then ends the client as closing its window does,
with status 0.

Before that it still kills the process, so the launcher shows the crash page. Exiting with
status 0 there would make a launch that somebody else ended look like a button that does
nothing, and would leave the line that explains it unread.

From a Flatpak, a sender outside the sandbox has no process id, and the line says only that.
