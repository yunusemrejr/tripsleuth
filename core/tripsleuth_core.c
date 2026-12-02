#include "tripsleuth_core.h"
#include <math.h>
#include <stdint.h>
#include <string.h>
int ts_cusum_init(ts_cusum *s, double median, double scale, double k, double h) {
    if (!s || !isfinite(median) || !isfinite(scale) || !isfinite(k) || k < 0 || !isfinite(h) || h <= 0 || scale <= 0) return 1;
    memset(s, 0, sizeof(*s));
    s->median = median; s->scale = scale; s->k = k; s->h = h;
    return 0;
}
int ts_cusum_gap(ts_cusum *s) {
    if (!s || !isfinite(s->scale) || s->scale <= 0 || s->count == SIZE_MAX) return 1;
    ++s->count;
    return 0;
}
int ts_cusum_feed(ts_cusum *s, double sample) {
    double z, p, n;
    if (!s || !isfinite(sample) || !isfinite(s->scale) || s->scale <= 0 || s->count == SIZE_MAX) return 1;
    z = (sample - s->median) / s->scale;
    if (!isfinite(z)) return 1;
    p = s->positive + z - s->k;
    n = s->negative - z - s->k;
    if (!isfinite(p) || !isfinite(n)) return 1;
    if (p <= 0) { s->positive = 0; s->positive_start = s->count; }
    else s->positive = p;
    if (n <= 0) { s->negative = 0; s->negative_start = s->count; }
    else s->negative = n;
    if (s->positive > s->maximum) s->maximum = s->positive;
    if (s->negative > s->maximum) s->maximum = s->negative;
    if (!s->crossed && (s->positive > s->h || s->negative > s->h)) {
        s->crossed = 1;
        s->direction = s->positive > s->h ? 1 : -1;
        s->onset = s->direction > 0 ? s->positive_start : s->negative_start;
    }
    ++s->count;
    return 0;
}
