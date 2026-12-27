//! Forward tracing callbacks to the system LTTng-UST provider `rust_tracing`.
mod ffi;
mod fields;

use std::cell::Cell;
use tracing_core::{
    span::{Attributes, Id, Record},
    Event, Subscriber,
};
use tracing_subscriber::{
    layer::{Context, Layer},
    registry::{LookupSpan, SpanRef},
};

/// An event's IDs identify its associated span and that span's parent.
/// Zero means absent. Only correlate live IDs within one process and registry.
/// Field updates are deltas; enabling a probe does not replay earlier values.
#[derive(Default)]
pub struct LttngLayer;

impl LttngLayer {
    pub const fn new() -> Self {
        Self
    }
}

thread_local! { static ACTIVE: Cell<bool> = const { Cell::new(false) }; }
struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        ACTIVE.set(false);
    }
}

fn forward(enabled: bool, emit: impl FnOnce()) {
    if !enabled || ACTIVE.replace(true) {
        return;
    }
    let _guard = Guard;
    emit();
}

fn ids<'a, S: LookupSpan<'a>>(span: &SpanRef<'a, S>) -> (u64, u64) {
    (
        span.id().into_u64(),
        span.parent().map_or(0, |p| p.id().into_u64()),
    )
}

macro_rules! lifecycle {
    ($method:ident, $probe:ident, $ty:ty) => {
        fn $method(&self, id: $ty, ctx: Context<'_, S>) {
            forward(ffi::$probe::enabled(), || {
                if let Some(span) = ctx.span(&id) {
                    ffi::$probe::emit(ids(&span), span.metadata());
                }
            });
        }
    };
}

impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for LttngLayer {
    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        forward(ffi::event::enabled(), || {
            let pair = ctx.event_span(event).as_ref().map(ids).unwrap_or_default();
            ffi::event::emit(pair, event.metadata(), fields::json(|v| event.record(v)));
        });
    }

    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        forward(ffi::span_new::enabled(), || {
            if let Some(span) = ctx.span(id) {
                ffi::span_new::emit(
                    ids(&span),
                    span.metadata(),
                    fields::json(|v| attrs.record(v)),
                );
            }
        });
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, ctx: Context<'_, S>) {
        forward(ffi::span_record::enabled(), || {
            if let Some(span) = ctx.span(id) {
                ffi::span_record::emit(
                    ids(&span),
                    span.metadata(),
                    fields::json(|v| values.record(v)),
                );
            }
        });
    }

    lifecycle!(on_enter, span_enter, &Id);
    lifecycle!(on_exit, span_exit, &Id);
    lifecycle!(on_close, span_close, Id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fmt,
        sync::{
            atomic::{AtomicUsize, Ordering::Relaxed},
            Arc,
        },
    };
    use tracing_subscriber::prelude::*;

    struct Count(Arc<AtomicUsize>);
    impl<S: Subscriber> Layer<S> for Count {
        fn on_event(&self, _: &Event<'_>, _: Context<'_, S>) {
            self.0.fetch_add(1, Relaxed);
        }
    }
    impl fmt::Debug for Count {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            self.0.fetch_add(1, Relaxed).fmt(f)
        }
    }

    #[test]
    fn disabled_does_not_format_or_filter_other_layers() {
        let seen = Arc::new(AtomicUsize::new(0));
        let formatted = Count(Arc::new(AtomicUsize::new(0)));
        let sub = tracing_subscriber::registry()
            .with(LttngLayer::new())
            .with(Count(seen.clone()));
        tracing::subscriber::with_default(sub, || tracing::info!(?formatted));
        assert_eq!(seen.load(Relaxed), 1);
        assert_eq!(formatted.0.load(Relaxed), 0);
    }

    #[test]
    fn nested_forwarding_is_scoped() {
        forward(true, || forward(true, || panic!("recursive write")));
        let mut emitted = false;
        forward(true, || emitted = true);
        assert!(emitted);
    }
}
