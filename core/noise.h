#ifndef TRIPSLEUTH_CORE_NOISE_H
#define TRIPSLEUTH_CORE_NOISE_H
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
/* Compute scale from sorted finite values and their median absolute deviation.
   Returns NaN for invalid input or arithmetic overflow. */
double ts_scale_sorted(const double *values, size_t count, double mad);
/* Rolling 30-sample scale detector. Missing readings break the window and run. */
typedef struct {
    double values[30], baseline_scale;
    size_t count, filled, next, run, onset;
    int direction, run_direction, triggered;
} ts_rolling_noise;
int ts_rolling_noise_init(ts_rolling_noise *s, double baseline_scale);
int ts_rolling_noise_feed(ts_rolling_noise *s, double sample);
#ifdef __cplusplus
}
#endif
#endif
