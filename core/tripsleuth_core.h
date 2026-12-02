#ifndef TRIPSLEUTH_CORE_H
#define TRIPSLEUTH_CORE_H
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct {
    double median, scale, k, h, positive, negative, maximum;
    size_t count, positive_start, negative_start, onset;
    int crossed, direction;
} ts_cusum;
/* Scale is the fitted positive baseline scale. Onset is the index of the
   last zero of the triggering sum before its first threshold crossing. */
int ts_cusum_init(ts_cusum *s, double median, double scale, double k, double h);
int ts_cusum_feed(ts_cusum *s, double sample);
/* Record a missing sample without changing the sums or last-zero indices. */
int ts_cusum_gap(ts_cusum *s);
#ifdef __cplusplus
}
#endif
#endif
