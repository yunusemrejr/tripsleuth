#ifndef TRIPSLEUTH_ML_H
#define TRIPSLEUTH_ML_H
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct { double median, mad, difference_median, difference_mad; size_t count, difference_count; double scale, difference_scale; } ts_baseline;
/* Non-finite values are skipped; differences do not bridge gaps. 2: too little data. */
int ts_fit_baseline(const double *values, size_t count, ts_baseline *out);
/* Time must be finite and strictly increasing. Trend is relative to time[0].
   Slope is zero unless the fitted change exceeds the detrended scale.
   Returns 0 on success, 1 on invalid input/arithmetic, 2 on insufficient data. */
int ts_fit_detrended_baseline(const double *time, const double *values, size_t count, ts_baseline *out, double *slope);
/* Fit the first half, run the detectors over the second. restless=1 if any fires.
   0 success, 1 invalid input/arithmetic, 2 insufficient data. */
int ts_split_guard(const double *time, const double *values, size_t count, int *restless);
/* Positive lag means y follows x. */
int ts_lagged_correlation(const double *x, const double *y, size_t n, size_t max_lag, double *absolute_r, int *lag);
/* Row-major correlation matrix; group IDs are lowest member indices. */
int ts_cluster(const double *absolute_correlations, size_t n, double cutoff, size_t *groups);
int ts_rank(const size_t *onsets, size_t n, size_t *order);

/* Each signal is an array of count values aligned to time. baseline_end is
   exclusive, or zero for the first 60% before the trip. *trip_index is
   inclusive, or SIZE_MAX to estimate it; on success it receives the index.
   Missing values are non-finite.
   Status: 0 no departure, 1 departure, 2 restless, 3 insufficient baseline,
   4 constant and unchanged, 5 moved with shutdown. Kind: 0 none, 1 level,
   2 noise, 3 freeze. Detectors run through two median steps after trip;
   onsets at or after trip minus one median step are consequences.
   onset, follower and group are indices; SIZE_MAX means none. lag is samples.
   Returns 0 on success, 1 on invalid input or arithmetic/allocation failure,
   2 if a trip cannot be estimated or the baseline is too short. */
typedef struct {
    size_t onset, follower, group;
    int status, kind, lag;
    double median, scale, slope;
} ts_result;
int ts_analyze(const double *time, const double *const *signals, size_t signal_count,
               size_t count, size_t baseline_end, size_t *trip_index, ts_result *out);
#ifdef __cplusplus
}
#endif
#endif
