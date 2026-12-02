#include "freeze.h"

#include <math.h>
#include <stdint.h>

ts_freeze_status ts_freeze_init(ts_freeze *f, size_t baseline_max_run) {
    if (!f || baseline_max_run < 1 || baseline_max_run > SIZE_MAX / 5) return TS_FREEZE_INVALID;
    f->baseline_max_run = baseline_max_run * 5 < 20 ? 20 : baseline_max_run * 5;
    f->count = 0;
    f->run_length = 0;
    f->run_start = 0;
    f->run_value = 0.0;
    f->triggered = 0;
    f->onset = 0;
    f->trigger_index = 0;
    return TS_FREEZE_OK;
}

ts_freeze_status ts_freeze_feed(ts_freeze *f, double sample) {
    size_t index;

    if (!f) return TS_FREEZE_INVALID;
    if (f->count == SIZE_MAX) return TS_FREEZE_OVERFLOW;

    index = f->count;

    if (!isfinite(sample)) {
        /* A nonfinite sample is never identical to its neighbours, so it ends the run. */
        f->run_length = 0;
    } else if (f->run_length > 0 && sample == f->run_value) {
        f->run_length += 1;
    } else {
        f->run_value = sample;
        f->run_start = index;
        f->run_length = 1;
    }

    if (!f->triggered && f->run_length > f->baseline_max_run) {
        f->triggered = 1;
        f->onset = f->run_start;
        f->trigger_index = index;
    }

    f->count = index + 1;
    return TS_FREEZE_OK;
}

ts_freeze_status ts_constant_change_init(ts_constant_change *c, double baseline) {
    if (!c || !isfinite(baseline)) return TS_FREEZE_INVALID;
    c->baseline = baseline;
    c->count = 0;
    c->triggered = 0;
    c->onset = 0;
    return TS_FREEZE_OK;
}

ts_freeze_status ts_constant_change_feed(ts_constant_change *c, double sample) {
    size_t index;

    if (!c) return TS_FREEZE_INVALID;
    if (c->count == SIZE_MAX) return TS_FREEZE_OVERFLOW;

    index = c->count;

    if (!c->triggered && isfinite(sample) && sample != c->baseline) {
        c->triggered = 1;
        c->onset = index;
    }

    c->count = index + 1;
    return TS_FREEZE_OK;
}
