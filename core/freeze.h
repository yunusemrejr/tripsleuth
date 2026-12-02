#ifndef TS_FREEZE_H
#define TS_FREEZE_H

/*
 * Freeze detection: a sensor that stops moving.
 *
 * A freeze candidate is a run of identical readings longer than any run in
 * the baseline. Quantisation, slow signals and repeated values can also cause
 * long runs; a candidate does not establish a stuck transmitter.
 *
 * Two detectors are provided:
 *
 *   ts_freeze            Streaming. The caller says how long a run may be
 *                        before it counts as a freeze (the baseline, learned
 *                        from known-good data). It fires on the first run
 *                        that is longer than that, and reports where the run
 *                        started (the onset).
 *
 *   ts_constant_change   Streaming. The caller gives the one value the signal
 *                        is expected to hold. It fires on the first sample
 *                        that is not that value and reports where that
 *                        happened.
 *
 * Shared rules:
 *   - Samples are counted from 0 in the order they are fed. Indices refer to
 *     that count, including nonfinite samples.
 *   - "Identical" means C's == on doubles, so 0.0 and -0.0 are identical.
 *   - A nonfinite sample (NaN, +Inf, -Inf) is never identical to anything. In
 *     ts_freeze it breaks the current run, so two finite runs separated by a
 *     NaN are not one run. It is not an error. Dropouts are normal data.
 *   - Each detector fires once. After it fires its onset and trigger index
 *     stay fixed; further samples are counted but do not change the result.
 *   - No memory is allocated and no global state is used. The caller owns
 *     the structs and must not copy a struct mid-stream and feed both copies.
 *
 * Return codes: every feed and init function returns a ts_freeze_status.
 * Check it. TS_FREEZE_OK (0) means the call did what it says. A nonzero
 * value means the call was refused and the struct was not changed, so the
 * stream can be retried or stopped with no hidden state.
 */

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef enum {
    TS_FREEZE_OK = 0,        /* accepted */
    TS_FREEZE_INVALID = 1,   /* NULL pointer, or a parameter out of range */
    TS_FREEZE_OVERFLOW = 2   /* the sample count would exceed SIZE_MAX */
} ts_freeze_status;

/*
 * Streaming freeze detector.
 *
 * Usage:
 *   ts_freeze f;
 *   ts_freeze_init(&f, 50);            // runs of 50 identical values are normal
 *   for each sample x: ts_freeze_feed(&f, x);
 *   if (f.triggered) report f.onset;   // first index of the stuck run
 *
 * The public fields are read-only for the caller. Change them only through
 * the functions below.
 */
typedef struct {
    size_t baseline_max_run; /* trigger threshold: max(20, 5 times baseline run) */
    size_t count;            /* samples fed so far */
    size_t run_length;       /* length of the current run; 0 after a nonfinite sample */
    size_t run_start;        /* index of the first sample of the current run */
    double run_value;        /* value of the current run; meaningful when run_length > 0 */
    int triggered;           /* 1 once a run longer than the baseline has been seen */
    size_t onset;            /* first index of the run that triggered; valid when triggered */
    size_t trigger_index;    /* index of the sample at which the run became too long */
} ts_freeze;

/*
 * Set up a freeze detector.
 *   baseline_max_run: longest identical run in a nonconstant baseline.
 *   A run longer than max(20, 5 * baseline_max_run) triggers.
 *   Must be >= 1 and no more than SIZE_MAX / 5.
 */
ts_freeze_status ts_freeze_init(ts_freeze *f, size_t baseline_max_run);

/*
 * Feed one sample. Returns TS_FREEZE_OK, or an error with f unchanged.
 * Trigger happens when the run exceeds the stored threshold. The onset is
 * the first index of that run, earlier than trigger_index by that threshold.
 */
ts_freeze_status ts_freeze_feed(ts_freeze *f, double sample);

/*
 * Streaming first-change detector for a signal that should stay constant.
 *
 * Usage:
 *   ts_constant_change c;
 *   ts_constant_change_init(&c, 12.5);
 *   for each sample x: ts_constant_change_feed(&c, x);
 *   if (c.triggered) report c.onset;   // index of the first changed sample
 *
 * A nonfinite sample is missing and does not count as a change.
 * The baseline itself must be finite.
 */
typedef struct {
    double baseline;   /* the expected constant value; finite */
    size_t count;      /* samples fed so far */
    int triggered;     /* 1 once a sample differs from the baseline */
    size_t onset;      /* index of the first differing sample; valid when triggered */
} ts_constant_change;

ts_freeze_status ts_constant_change_init(ts_constant_change *c, double baseline);
ts_freeze_status ts_constant_change_feed(ts_constant_change *c, double sample);

#ifdef __cplusplus
}
#endif

#endif /* TS_FREEZE_H */
