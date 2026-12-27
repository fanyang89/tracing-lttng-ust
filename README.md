# tracing-lttng-ust

Forward Rust `tracing` events and span callbacks to [LTTng-UST](https://lttng.org/).
Enable or disable recording in a running process with the `lttng` CLI. The layer
does not install a subscriber, start a daemon, or manage recording sessions.

## Add the layer

Build on Linux with stable Rust, a C compiler, `pkg-config`, and the LTTng-UST
development files. Check the required version with:

```sh
pkg-config --atleast-version=2.14 lttng-ust
```

For an application next to this checkout, add these dependencies to `Cargo.toml`:

```toml
[dependencies]
tracing = "0.1"
tracing-subscriber = "0.3"
tracing-lttng-ust = { path = "../tracing-lttng-ust" }
```

If you already have a subscriber, add `.with(LttngLayer::new())` before installing
it. Keep any existing layers and `tracing` calls. For a new application:

```rust
use tracing_lttng_ust::LttngLayer;
use tracing_subscriber::prelude::*;

fn main() {
    let subscriber = tracing_subscriber::registry().with(LttngLayer::new());
    tracing::subscriber::set_global_default(subscriber).unwrap();

    let _request = tracing::info_span!("request", id = 7).entered();
    tracing::info!(bytes = 42, "sent response");
}
```

A disabled probe skips span lookup and field formatting in this layer. It does
not disable other layers or eliminate the cost of creating `tracing` values.
Events filtered out by the subscriber cannot be recovered by LTTng.

## Record a running process

Use LTTng tools and Babeltrace 2 as the same non-root user. In one terminal,
start the example and leave it waiting for input:

```sh
cargo run --release --example profile
```

In another terminal, create a session and start recording:

```sh
lttng create rust-prof --output="$PWD/rust-prof-trace"
lttng enable-event -u 'rust_tracing:*'
lttng add-context -u -t vpid -t vtid
lttng start rust-prof
```

Type `during` in the first terminal and press Enter. `done during 2` means the
example formatted its debug field twice, once per thread. Run
`lttng disable-event -u 'rust_tracing:*'` in the second terminal, then type
`off` in the first. Expect `done off 0` if no other session enables the probe.
Repeat the `enable-event` command to resume without restarting the process.

Press Ctrl-D in the first terminal, then stop and read the trace in the second:

```sh
lttng stop rust-prof
lttng destroy rust-prof
babeltrace2 "$PWD/rust-prof-trace"
```

If LTTng defaults to CTF 2 and Babeltrace is older than 2.1, add
`--trace-format=ctf-1.8` to `lttng create`.

## Interpret the trace

All `rust_tracing` probes carry `span_id`, `parent_id`, `name`, `target`, and
`level`. The last three describe the event itself or the span being updated.
`level` is uppercase payload text, not the native LTTng log level. For example,
to select only INFO events, use `lttng enable-event -u 'rust_tracing:event'
--filter='level == "INFO"'` instead of the wildcard rule.

| Probe | Meaning | `fields_json` |
| --- | --- | --- |
| `event` | A `tracing` event | Event fields and message, if present |
| `span_new` | Span created | Initial fields |
| `span_record` | Span fields updated | Only values recorded in this call |
| `span_enter` | Thread entered the span | Absent |
| `span_exit` | Thread exited the span | Absent |
| `span_close` | Span closed | Absent |

`fields_json` is a JSON object. Strings, booleans, 64-bit integers, and finite
floats retain their types. Bytes become arrays of numbers. Larger integer types,
non-finite floats, errors, and debug values become strings. Enabling a probe
does not replay earlier fields.

For an event, `span_id` is its associated span, including an explicit parent;
`parent_id` is that span's direct parent. A root event has two zero IDs.
For a span callback, the IDs identify the span and its direct parent. Zero means
absent. Correlate live IDs only within one process and one subscriber registry.

- Pair `span_enter` and `span_exit` with a stack per `(vpid, vtid, span_id)`.
  A span can be entered more than once and on different threads.
- Pair `span_new` and `span_close` across threads to measure span lifetime,
  including time outside entered intervals. Neither measurement is CPU time.
- Leave unmatched intervals incomplete if recording starts late, stops early,
  or loses events.

## Test

Run as a non-root user with Python 3 and no other session enabling
`rust_tracing:*`. The integration test starts a private `lttng-sessiond`,
toggles recording in one live process, checks the decoded trace, and prints
entered intervals and lifetimes in nanoseconds.

```sh
cargo test --lib
cargo build --release --example profile
python3 tests/session.py target/release/examples/profile
```
