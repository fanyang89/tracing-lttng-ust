#define LTTNG_UST_TRACEPOINT_CREATE_PROBES
#define LTTNG_UST_TRACEPOINT_DEFINE
#include "rust_tracing.h"

#define PARAMS uint64_t span_id, uint64_t parent_id, const char *name, \
               const char *target, const char *level
#define VALUES span_id, parent_id, name, target, level
/* LLD can collect UST's pointer section despite its __start/__stop references.
 * Root the section in this object, not via link flags consumers must repeat. */
__attribute__((constructor))
static void keep_tracepoint_table(void)
{
    __asm__ volatile ("" : : "r" (&lttng_ust_tracepoint_ptr_rust_tracing___event));
}

#define WRAP(e, signature, ...) \
    int rust_tracing_##e##_enabled(void) { \
        return lttng_ust_tracepoint_enabled(rust_tracing, e); \
    } \
    void rust_tracing_##e##_emit signature { \
        lttng_ust_do_tracepoint(rust_tracing, e, __VA_ARGS__); \
    }

WRAP(event, (PARAMS, const char *json), VALUES, json)
WRAP(span_new, (PARAMS, const char *json), VALUES, json)
WRAP(span_record, (PARAMS, const char *json), VALUES, json)
WRAP(span_enter, (PARAMS), VALUES)
WRAP(span_exit, (PARAMS), VALUES)
WRAP(span_close, (PARAMS), VALUES)
