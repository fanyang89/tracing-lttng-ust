#undef LTTNG_UST_TRACEPOINT_PROVIDER
#define LTTNG_UST_TRACEPOINT_PROVIDER rust_tracing
#undef LTTNG_UST_TRACEPOINT_INCLUDE
#define LTTNG_UST_TRACEPOINT_INCLUDE "rust_tracing.h"

#if !defined(RUST_TRACING_H) || defined(LTTNG_UST_TRACEPOINT_HEADER_MULTI_READ)
#define RUST_TRACING_H
#include <stdint.h>
#include <lttng/tracepoint.h>

#define META_ARGS uint64_t, span_id, uint64_t, parent_id, const char *, name, \
                  const char *, target, const char *, level
#define DATA_ARGS META_ARGS, const char *, fields_json
#define META_FIELDS \
    lttng_ust_field_integer(uint64_t, span_id, span_id) \
    lttng_ust_field_integer(uint64_t, parent_id, parent_id) \
    lttng_ust_field_string(name, name) \
    lttng_ust_field_string(target, target) \
    lttng_ust_field_string(level, level)

LTTNG_UST_TRACEPOINT_EVENT_CLASS(rust_tracing, data,
    LTTNG_UST_TP_ARGS(DATA_ARGS),
    LTTNG_UST_TP_FIELDS(META_FIELDS lttng_ust_field_string(fields_json, fields_json)))
LTTNG_UST_TRACEPOINT_EVENT_CLASS(rust_tracing, lifecycle,
    LTTNG_UST_TP_ARGS(META_ARGS), LTTNG_UST_TP_FIELDS(META_FIELDS))

#define DATA_EVENT(e) LTTNG_UST_TRACEPOINT_EVENT_INSTANCE( \
    rust_tracing, data, rust_tracing, e, LTTNG_UST_TP_ARGS(DATA_ARGS))
#define LIFE_EVENT(e) LTTNG_UST_TRACEPOINT_EVENT_INSTANCE( \
    rust_tracing, lifecycle, rust_tracing, e, LTTNG_UST_TP_ARGS(META_ARGS))
DATA_EVENT(event)
DATA_EVENT(span_new)
DATA_EVENT(span_record)
LIFE_EVENT(span_enter)
LIFE_EVENT(span_exit)
LIFE_EVENT(span_close)
#endif

#include <lttng/tracepoint-event.h>
