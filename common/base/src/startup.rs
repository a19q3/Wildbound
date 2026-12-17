//! Opt-in, process-relative Orun startup measurements. No account, room,
//! endpoint or ticket values are accepted as event fields.
use std::{
    io::{self, Write},
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
    time::Instant,
};

struct Trace {
    role: &'static str,
    start: Instant,
    server_chunk: AtomicBool,
    client_chunk: AtomicBool,
    frame: AtomicBool,
    district: AtomicUsize,
    body: AtomicUsize,
    fallback: AtomicUsize,
}

static TRACE: OnceLock<Trace> = OnceLock::new();

/// Call once at main entry. A measurement covers one launch per process.
pub fn launch(role: &'static str) {
    let start = Instant::now();
    if std::env::var_os("WILDBOUND_STARTUP_TRACE").as_deref() == Some("1".as_ref()) {
        TRACE.get_or_init(|| Trace {
            role,
            start,
            server_chunk: false.into(),
            client_chunk: false.into(),
            frame: false.into(),
            district: 0.into(),
            body: 0.into(),
            fallback: 0.into(),
        });
        mark("main");
    }
}

impl Trace {
    fn emit(&self, name: &'static str, extra: std::fmt::Arguments<'_>) {
        let _ = writeln!(
            io::stderr().lock(),
            "wildbound-startup role={} elapsed_us={} event={}{}",
            self.role,
            self.start.elapsed().as_micros(),
            name,
            extra,
        );
    }
}

pub fn mark(name: &'static str) {
    if let Some(trace) = TRACE.get() {
        trace.emit(name, format_args!(""));
    }
}

#[must_use]
pub struct Phase(Option<(&'static str, Instant)>);

pub fn phase(name: &'static str) -> Phase { Phase(TRACE.get().map(|_| (name, Instant::now()))) }

impl Drop for Phase {
    fn drop(&mut self) {
        if let (Some(trace), Some((name, start))) = (TRACE.get(), self.0) {
            trace.emit(
                name,
                format_args!(" duration_us={}", start.elapsed().as_micros()),
            );
        }
    }
}

/// Count generator dispatches, including fallback attempts later cancelled.
pub enum ChunkSource {
    District,
    Body,
    Fallback,
}

pub fn generated(source: ChunkSource, [x, y]: [i32; 2]) {
    if let Some(t) = TRACE.get() {
        let counter = match source {
            ChunkSource::District => &t.district,
            ChunkSource::Body => {
                if t.body.load(Relaxed) < 128 {
                    t.emit("body_chunk", format_args!(" x={x} y={y}"));
                }
                &t.body
            },
            ChunkSource::Fallback => &t.fallback,
        };
        counter.fetch_add(1, Relaxed);
    }
}

pub fn chunk_inserted(server: bool) {
    if let Some(t) = TRACE.get() {
        let (seen, event) = if server {
            (&t.server_chunk, "first_server_chunk")
        } else {
            (&t.client_chunk, "first_client_chunk")
        };
        if !seen.load(Relaxed) && !seen.swap(true, Relaxed) {
            mark(event);
        }
    }
}

pub fn report_chunks() {
    if let Some(t) = TRACE.get() {
        t.emit(
            "chunks",
            format_args!(
                " district={} body={} fallback={}",
                t.district.load(Relaxed),
                t.body.load(Relaxed),
                t.fallback.load(Relaxed)
            ),
        );
    }
}

pub fn waiting_for_frame() -> bool { TRACE.get().is_some_and(|t| !t.frame.load(Relaxed)) }

pub fn first_control_frame() {
    if let Some(t) = TRACE.get()
        && !t.frame.swap(true, Relaxed)
    {
        mark("first_control_frame");
        report_chunks();
    }
}
