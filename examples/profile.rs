use std::{
    fmt,
    io::{self, BufRead, Write},
    sync::{
        atomic::{AtomicUsize, Ordering::Relaxed},
        Arc,
    },
};
use tracing::{field, info, info_span};
use tracing_lttng_ust::LttngLayer;
use tracing_subscriber::prelude::*;

#[derive(Default)]
struct Counter(AtomicUsize);

impl fmt::Debug for Counter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fetch_add(1, Relaxed).fmt(f)
    }
}

fn interval(work: &tracing::Span, phase: &str, counter: &Counter) {
    let _entered = work.enter();
    info!(target: "profile", phase, bytes = 42, ?counter);
}

fn run(phase: &str) -> usize {
    let counter = Arc::new(Counter::default());
    let request = info_span!(parent: None, "request", phase, status = field::Empty);
    let _entered = request.enter();
    let work = info_span!("work");
    interval(&work, phase, &counter);
    {
        let work = work.clone();
        let phase = phase.to_owned();
        let counter = counter.clone();
        std::thread::spawn(move || interval(&work, &phase, &counter))
            .join()
            .unwrap();
    }
    info!(target: "profile", parent: &work, phase, kind = "explicit");
    info!(target: "profile", parent: None, phase, kind = "root");
    request.record("status", 200);
    counter.0.load(Relaxed)
}

fn main() -> io::Result<()> {
    tracing::subscriber::set_global_default(tracing_subscriber::registry().with(LttngLayer::new()))
        .unwrap();
    for line in io::stdin().lock().lines() {
        let phase = line?;
        println!("done {phase} {}", run(&phase));
        io::stdout().flush()?;
    }
    Ok(())
}
