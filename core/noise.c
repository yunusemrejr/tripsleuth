#include "noise.h"
#include <math.h>
#include <string.h>
#include <stdint.h>
static void sort30(double *v) {
    size_t i, j;
    for (i = 1; i < 30; ++i) {
        double x = v[i];
        for (j = i; j > 0 && v[j - 1] > x; --j) v[j] = v[j - 1];
        v[j] = x;
    }
}

double ts_scale_sorted(const double *values, size_t count, double mad) {
    double mean=0, mean_dev=0, step=INFINITY; size_t gaps=0, aligned=0, i;
    if (!values || !count || !isfinite(mad) || mad<0) return NAN;
    for (i=0;i<count;++i) {
        if (!isfinite(values[i]) || (i && values[i]<values[i-1])) return NAN;
        mean+=values[i]/count;
        if (i && values[i]>values[i-1]) step=fmin(step,values[i]-values[i-1]);
    }
    for (i=0;i<count;++i) {
        mean_dev+=fabs(values[i]-mean)/count;
        if (i && values[i]>values[i-1] && isfinite(step)) {
            double multiple=(values[i]-values[i-1])/step;
            ++gaps;
            if (isfinite(multiple) && fabs(multiple-round(multiple))<=1e-6*multiple) ++aligned;
        }
    }
    if (!isfinite(step) || (double)aligned<.9*(double)gaps) step=0;
    double result=fmax(1.4826*mad,fmax(1.253*mean_dev,step/2));
    return isfinite(result) ? result : NAN;
}

int ts_rolling_noise_init(ts_rolling_noise *s, double baseline_scale) {
    if (!s || !isfinite(baseline_scale) || baseline_scale <= 0) return 1;
    memset(s, 0, sizeof(*s));
    s->baseline_scale = baseline_scale;
    return 0;
}

int ts_rolling_noise_feed(ts_rolling_noise *s, double sample) {
    double sorted[30], deviations[30], center, scale;
    size_t i;
    int direction;
    if (!s || !isfinite(s->baseline_scale) || s->baseline_scale <= 0 ||
        s->count == SIZE_MAX || s->filled > 30 || s->next >= 30) return 1;
    ++s->count;
    if (!isfinite(sample)) { s->filled = s->next = s->run = 0; s->run_direction = 0; return 0; }
    s->values[s->next] = sample;
    s->next = (s->next + 1) % 30;
    if (s->filled < 30) ++s->filled;
    if (s->filled < 30) return 0;
    memcpy(sorted, s->values, sizeof sorted);
    sort30(sorted);
    center = sorted[14] / 2 + sorted[15] / 2;
    for (i = 0; i < 30; ++i) deviations[i] = fabs(sorted[i] - center);
    sort30(deviations);
    scale=ts_scale_sorted(sorted,30,deviations[14]/2+deviations[15]/2);
    if (!isfinite(scale)) return 2;
    direction = scale > 3 * s->baseline_scale ? 1 : (scale < s->baseline_scale / 3 ? -1 : 0);
    if (direction == 0) { s->run = 0; s->run_direction = 0; }
    else {
        if (s->run_direction != direction) s->run = 0;
        s->run_direction = direction;
        ++s->run;
        if (!s->triggered && s->run >= 10) {
            s->triggered = 1; s->direction = direction; s->onset = s->count - s->run;
        }
    }
    return 0;
}
