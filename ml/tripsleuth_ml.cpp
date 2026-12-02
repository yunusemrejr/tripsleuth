#include "tripsleuth_ml.h"
#include "../core/tripsleuth_core.h"
#include "../core/noise.h"
#include "../core/freeze.h"
#include <algorithm>
#include <cmath>
#include <limits>
#include <numeric>
#include <vector>
namespace {
// Level confirmation after a noise change: samples looked at, and how many
// standard errors of their median the shift must exceed.
const size_t LEVEL_CONFIRM_SAMPLES=120;
const double LEVEL_CONFIRM_ERRORS=4.0;
// Confirm persistent departures before the boundary, not a transient CUSUM crossing.
constexpr size_t PERSIST_SAMPLES=120, NOISE_SAMPLES=30;
constexpr double PERSIST_ERRORS=6.0, MEDIAN_ERROR_FACTOR=1.2533, NOISE_RATIO=3.0;
double median(std::vector<double> v) {
    const size_t mid = v.size()/2;
    std::nth_element(v.begin(), v.begin()+mid, v.end());
    double hi = v[mid];
    if (v.size()%2) return hi;
    return *std::max_element(v.begin(), v.begin()+mid)/2 + hi/2;
}
double mad(const std::vector<double>& v, double center) {
    std::vector<double> deviations; deviations.reserve(v.size());
    for (double x : v) deviations.push_back(std::fabs(x-center));
    return median(deviations);
}
double scale(std::vector<double> values, double raw_mad) {
    std::sort(values.begin(), values.end());
    return ts_scale_sorted(values.data(),values.size(),raw_mad);
}
bool persistent_level(const double *t, const double *v, size_t begin, size_t end, double slope, const ts_baseline &b) {
    std::vector<double> samples; samples.reserve(PERSIST_SAMPLES);
    for (size_t i=end; i>begin && samples.size()<PERSIST_SAMPLES;) {
        --i; if (std::isfinite(v[i])) samples.push_back(v[i]-slope*(t[i]-t[0]));
    }
    if (samples.empty()) return false;
    const double shift=std::fabs(median(samples)-b.median);
    return shift>=b.scale && shift>=PERSIST_ERRORS*MEDIAN_ERROR_FACTOR*b.scale/std::sqrt(static_cast<double>(samples.size())) && (b.scale>0 || shift>0);
}
bool persistent_noise(const double *t, const double *v, size_t begin, size_t end, double slope, double baseline_scale) {
    if (end-begin<NOISE_SAMPLES) return false;
    std::vector<double> samples; samples.reserve(NOISE_SAMPLES);
    for (size_t i=end-NOISE_SAMPLES;i<end;++i) {
        if (!std::isfinite(v[i])) return false;
        samples.push_back(v[i]-slope*(t[i]-t[0]));
    }
    const double center=median(samples), actual=scale(samples,mad(samples,center));
    return actual>NOISE_RATIO*baseline_scale || actual<baseline_scale/NOISE_RATIO;
}
}
extern "C" int ts_fit_baseline(const double *v, size_t n, ts_baseline *out) {
    if (!v || !out) return 1;
    try {
        std::vector<double> values, diffs;
        for (size_t i=0; i<n; ++i) {
            if (!std::isfinite(v[i])) continue;
            values.push_back(v[i]);
            if (i && std::isfinite(v[i-1])) {
                double d=v[i]-v[i-1]; if (!std::isfinite(d)) return 1; diffs.push_back(d);
            }
        }
        if (values.size()<3 || diffs.size()<2) return 2;
        ts_baseline b{}; b.count=values.size(); b.difference_count=diffs.size();
        b.median=median(values); b.mad=mad(values,b.median);
        b.difference_median=median(diffs); b.difference_mad=mad(diffs,b.difference_median);
        b.scale=scale(values,b.mad);
        b.difference_scale=scale(diffs,b.difference_mad);
        if (!std::isfinite(b.scale) || !std::isfinite(b.difference_scale)) return 1;
        *out=b;
        return 0;
    } catch (...) { return 1; }
}
extern "C" int ts_fit_detrended_baseline(const double *t, const double *v, size_t n, ts_baseline *out, double *slope) {
    if (!t || !v || !out || !slope || n < 3) return 1;
    try {
        for (size_t i=0;i<n;++i) if (!std::isfinite(t[i]) || (i && t[i]<=t[i-1])) return 1;
        std::vector<size_t> finite;
        for (size_t i=0;i<n;++i) if (std::isfinite(v[i])) finite.push_back(i);
        if (finite.size()<3) return 2;
        const size_t count=std::min(finite.size(), size_t{512});
        std::vector<double> slopes; slopes.reserve(count*(count-1)/2);
        for (size_t i=0;i<count;++i) for (size_t j=i+1;j<count;++j) {
            size_t a=finite[i*(finite.size()-1)/(count-1)], b=finite[j*(finite.size()-1)/(count-1)];
            double s=(v[b]-v[a])/(t[b]-t[a]);
            if (!std::isfinite(s)) return 1;
            slopes.push_back(s);
        }
        double candidate=median(slopes);
        std::vector<double> detrended(n);
        for (size_t i=0;i<n;++i) {
            detrended[i]=std::isfinite(v[i]) ? v[i]-candidate*(t[i]-t[0]) : v[i];
            if (std::isfinite(v[i]) && !std::isfinite(detrended[i])) return 1;
        }
        ts_baseline fit{}; int rc=ts_fit_baseline(detrended.data(),n,&fit);
        if (rc) return rc;
        if (std::fabs(candidate*(t[n-1]-t[0])) <= fit.scale) {
            candidate=0; rc=ts_fit_baseline(v,n,&fit); if (rc) return rc;
        }
        *out=fit; *slope=candidate; return 0;
    } catch (...) { return 1; }
}
extern "C" int ts_split_guard(const double *t, const double *v, size_t n, int *restless) {
    if (!t || !v || !restless || n<2) return 1;
    size_t mid=n/2; if (mid<30 || n-mid<40) return 2;
    ts_baseline b{}; double slope=0;
    int rc=ts_fit_detrended_baseline(t,v,mid,&b,&slope); if (rc) return rc;
    for (size_t i=mid;i<n;++i) if (!std::isfinite(t[i]) || t[i]<=t[i-1]) return 1;
    size_t longest=0, run=0; double prev=0;
    for (size_t i=0;i<mid;++i) {
        if (!std::isfinite(v[i])) {run=0; continue;}
        run=(run && v[i]==prev) ? run+1 : 1; prev=v[i]; longest=std::max(longest,run);
    }
    if (!longest) return 2;
    ts_freeze freeze{}; ts_constant_change constant{}; ts_cusum level{}; ts_rolling_noise noise{};
    if (ts_freeze_init(&freeze,longest)!=0) return 1;
    if (b.scale==0) { if (ts_constant_change_init(&constant,b.median)!=0) return 1; }
    else if (ts_cusum_init(&level,b.median,b.scale,.5,8)!=0 || ts_rolling_noise_init(&noise,b.scale)!=0) return 1;
    for (size_t i=mid;i<n;++i) {
        double x=std::isfinite(v[i]) ? v[i]-slope*(t[i]-t[0]) : v[i];
        if (std::isfinite(v[i]) && !std::isfinite(x)) return 1;
        if (b.scale==0) { if (ts_constant_change_feed(&constant,x)!=0) return 1; }
        else {
            if ((std::isfinite(x) ? ts_cusum_feed(&level,x) : ts_cusum_gap(&level))!=0 || ts_rolling_noise_feed(&noise,x)!=0 || ts_freeze_feed(&freeze,v[i])!=0) return 1;
        }
    }
    const bool level_held=persistent_level(t,v,mid,n,slope,b);
    const bool noise_held=b.scale>0 && persistent_noise(t,v,mid,n,slope,b.scale);
    *restless=b.scale==0 ? (constant.triggered && level_held) : ((level.crossed && level_held) || (noise.triggered && noise_held) || freeze.triggered);
    return 0;
}
extern "C" int ts_lagged_correlation(const double *x, const double *y, size_t n, size_t max_lag, double *r, int *lag) {
    if (!x || !y || !r || !lag || n<3 || max_lag>=n || max_lag>static_cast<size_t>(std::numeric_limits<int>::max()-1) || n>static_cast<size_t>(std::numeric_limits<long long>::max())) return 1;
    double best=-1; int bestlag=0;
    for (int l=-static_cast<int>(max_lag); l<=static_cast<int>(max_lag); ++l) {
        double sx=0,sy=0; size_t count=0;
        for (size_t i=0; i<n; ++i) {
            if ((l<0 && i<static_cast<size_t>(-l)) || (l>0 && i>=n-static_cast<size_t>(l))) continue;
            size_t j=l<0 ? i-static_cast<size_t>(-l) : i+static_cast<size_t>(l);
            if (!std::isfinite(x[i]) || !std::isfinite(y[j])) continue;
            sx+=x[i]; sy+=y[j]; ++count;
        }
        if (count<3) continue;
        double mx=sx/count,my=sy/count,xx=0,yy=0,xy=0;
        for (size_t i=0; i<n; ++i) {
            if ((l<0 && i<static_cast<size_t>(-l)) || (l>0 && i>=n-static_cast<size_t>(l))) continue;
            size_t j=l<0 ? i-static_cast<size_t>(-l) : i+static_cast<size_t>(l);
            if (!std::isfinite(x[i]) || !std::isfinite(y[j])) continue;
            double a=x[i]-mx,b=y[j]-my; xx+=a*a; yy+=b*b; xy+=a*b;
        }
        if (!(xx>0) || !(yy>0)) continue;
        double q=std::fabs((xy/std::sqrt(xx))/std::sqrt(yy));
        if (std::isfinite(q) && (q>best || (q==best && std::abs(l)<std::abs(bestlag)))) { best=std::min(q,1.0); bestlag=l; }
    }
    if (best<0) return 2;
    *r=best; *lag=bestlag; return 0;
}
extern "C" int ts_cluster(const double *corr, size_t n, double cutoff, size_t *groups) {
    if (!corr || !groups || !std::isfinite(cutoff) || cutoff<0 || cutoff>1 || (n && n>std::numeric_limits<size_t>::max()/n)) return 1;
    try {
        for (size_t i=0;i<n;++i) for (size_t j=0;j<n;++j) if (!std::isfinite(corr[i*n+j]) || corr[i*n+j]<0 || corr[i*n+j]>1 || std::fabs(corr[i*n+j]-corr[j*n+i])>1e-12) return 1;
        std::iota(groups,groups+n,0);
        for (size_t i=0;i<n;++i) for (size_t j=i+1;j<n;++j) {
            if (1-corr[i*n+j] > cutoff) continue;
            const size_t a=std::min(groups[i], groups[j]);
            const size_t b=std::max(groups[i], groups[j]);
            if (a != b) for (size_t k=0;k<n;++k) if (groups[k]==b) groups[k]=a;
        }
        return 0;
    } catch (...) { return 1; }
}
extern "C" int ts_rank(const size_t *onsets, size_t n, size_t *order) {
    if (!onsets || !order) return 1;
    try { std::iota(order,order+n,0); std::stable_sort(order,order+n,[onsets](size_t a,size_t b){return onsets[a]<onsets[b];}); return 0; } catch (...) { return 1; }
}

extern "C" int ts_analyze(const double *time, const double *const *signals, size_t signal_count,
                          size_t count, size_t baseline_end, size_t *trip, ts_result *out) {
    if (!time || !signals || !out || !trip || !signal_count || count < 3) return 1;
    for (size_t i=0; i<count; ++i)
        if (!std::isfinite(time[i]) || (i && time[i]<=time[i-1])) return 1;
    try {
        const size_t none=std::numeric_limits<size_t>::max();
        std::vector<ts_result> results(signal_count);
        std::vector<size_t> order;
        std::vector<double> steps;
        steps.reserve(count - 1);
        for (size_t i=1; i<count; ++i) steps.push_back(time[i]-time[i-1]);
        const double step=median(steps);
        if (!std::isfinite(step) || step<=0) return 1;
        size_t trip_index=*trip;
        if (trip_index==none) {
            struct Jump { size_t index; double strength; };
            std::vector<Jump> jumps;
            jumps.reserve(signal_count);
            for (size_t s=0; s<signal_count; ++s) {
                if (!signals[s]) return 1;
                double biggest=0; size_t at=none;
                for (size_t i=1; i<count; ++i) {
                    if (!std::isfinite(signals[s][i]) || !std::isfinite(signals[s][i-1])) continue;
                    double delta=std::fabs(signals[s][i]-signals[s][i-1]);
                    if (!std::isfinite(delta)) return 1;
                    if (delta>biggest) { biggest=delta; at=i; }
                }
                if (at!=none) {
                    ts_baseline fit{};
                    int rc=ts_fit_baseline(signals[s],std::min(count,size_t{200}),&fit);
                    if (rc==1) return 1;
                    if (rc!=0 || fit.scale<=0) continue;
                    double strength=biggest/fit.scale;
                    if (!std::isfinite(strength)) return 1;
                    jumps.push_back({at,strength});
                }
            }
            if (jumps.empty()) return 2;
            std::stable_sort(jumps.begin(),jumps.end(),[](const Jump &a,const Jump &b){ return a.index<b.index; });
            size_t left=0, best_left=0, best_count=0;
            double sum=0, best_sum=-1;
            for (size_t right=0; right<jumps.size(); ++right) {
                sum+=jumps[right].strength;
                while (time[jumps[right].index]-time[jumps[left].index]>5*step) sum-=jumps[left++].strength;
                size_t number=right-left+1;
                if (number>best_count || (number==best_count && sum>best_sum)) {
                    best_count=number; best_sum=sum; best_left=left;
                }
            }
            trip_index=jumps[best_left+(best_count-1)/2].index;
        }
        if (trip_index>=count) return 1;
        if (baseline_end==0) baseline_end=trip_index*3/5;
        if (baseline_end<200 || baseline_end>trip_index) return 2;
        const double end_time=time[trip_index]+2*step;
        size_t search_end=trip_index;
        while (search_end+1<count && time[search_end+1]<=end_time) ++search_end;
        for (size_t s=0; s<signal_count; ++s) {
            if (!signals[s]) return 1;
            const double *v=signals[s];
            ts_result &r=results[s]; r.onset=r.follower=r.group=none;
            size_t finite=0, longest=0, run=0; double prev=0;
            for (size_t i=0;i<baseline_end;++i) {
                if (!std::isfinite(v[i])) { run=0; continue; }
                ++finite; run=(run && v[i]==prev) ? run+1 : 1;
                prev=v[i]; longest=std::max(longest,run);
            }
            if (finite<200) { r.status=3; continue; }
            ts_baseline baseline{}; double slope=0;
            int rc=ts_fit_detrended_baseline(time,v,baseline_end,&baseline,&slope);
            if (rc==2) { r.status=3; continue; }
            if (rc) return 1;
            r.median=baseline.median; r.scale=baseline.scale; r.slope=slope;
            int restless=0; rc=ts_split_guard(time,v,baseline_end,&restless);
            if (rc==2) { r.status=3; continue; }
            if (rc) return 1;
            if (restless) { r.status=2; continue; }
            ts_constant_change constant{}; ts_cusum level{}; ts_rolling_noise noise{}; ts_freeze freeze{};
            size_t level_onset=none;
            if (baseline.scale==0) {
                if (ts_constant_change_init(&constant,baseline.median)) return 1;
            } else if (ts_cusum_init(&level,baseline.median,baseline.scale,.5,8) ||
                       ts_rolling_noise_init(&noise,baseline.scale) || ts_freeze_init(&freeze,longest)) return 1;
            for (size_t i=baseline_end;i<=search_end;++i) {
                double x=std::isfinite(v[i]) ? v[i]-slope*(time[i]-time[0]) : v[i];
                if (std::isfinite(v[i]) && !std::isfinite(x)) return 1;
                if (baseline.scale==0) {
                    if (ts_constant_change_feed(&constant,x)) return 1;
                } else {
                    if ((std::isfinite(x) ? ts_cusum_feed(&level,x) : ts_cusum_gap(&level)) ||
                        ts_rolling_noise_feed(&noise,x) || ts_freeze_feed(&freeze,v[i])) return 1;
                    if (level.crossed && level_onset==none) {
                        const size_t start=baseline_end+level.onset;
                        level_onset=start;
                        if (std::isfinite(v[start]) && std::isfinite(v[i])) {
                            double first=v[start]-slope*(time[start]-time[0]);
                            double total=std::fabs(x-first), largest=0; size_t jump=none;
                            for (size_t k=start+1;k<=i;++k) {
                                if (!std::isfinite(v[k]) || !std::isfinite(v[k-1])) continue;
                                double delta=std::fabs((v[k]-v[k-1])-slope*(time[k]-time[k-1]));
                                if (delta>largest) { largest=delta; jump=k; }
                            }
                            if (jump!=none && largest>=total/2) level_onset=jump;
                        }
                    }
                }
            }
            const bool held_level=persistent_level(time,v,baseline_end,trip_index,slope,baseline);
            const bool held_noise=baseline.scale>0 && persistent_noise(time,v,baseline_end,trip_index,slope,baseline.scale);
            if (baseline.scale==0 && constant.triggered && (baseline_end+constant.onset>=trip_index-1 || held_level)) { r.onset=baseline_end+constant.onset; r.kind=1; }
            if (baseline.scale!=0) {
                const bool level_valid=level.crossed && (level_onset>=trip_index-1 || held_level);
                const bool noise_valid=noise.triggered && held_noise;
                if (level_valid) { r.onset=level_onset; r.kind=1; }
                if (level_valid && noise_valid && noise.direction==1) {
                    // A signal that only got noisier also trips the level CUSUM. The level
                    // counts as moved only when the middle of the next samples left the
                    // baseline by more than the new, larger noise can explain.
                    const size_t window_end=std::min(search_end,level_onset+LEVEL_CONFIRM_SAMPLES);
                    std::vector<double> after;
                    for (size_t k=level_onset;k<=window_end;++k)
                        if (std::isfinite(v[k])) after.push_back(v[k]-slope*(time[k]-time[0]));
                    if (after.size()>=10) {
                        std::sort(after.begin(),after.end());
                        const double middle=after[after.size()/2];
                        std::vector<double> dev(after.size());
                        for (size_t k=0;k<after.size();++k) dev[k]=std::fabs(after[k]-middle);
                        std::sort(dev.begin(),dev.end());
                        const double spread=1.4826*dev[dev.size()/2];
                        const double shift=std::fabs(middle-baseline.median);
                        const double median_error=1.2533*spread/std::sqrt(static_cast<double>(after.size()));
                        if (shift<LEVEL_CONFIRM_ERRORS*median_error || shift<baseline.scale) {
                            r.onset=std::min(level_onset,baseline_end+noise.onset); r.kind=2;
                        }
                    }
                }
                if (noise_valid && baseline_end+noise.onset<r.onset) { r.onset=baseline_end+noise.onset; r.kind=2; }
                if (freeze.triggered && baseline_end+freeze.onset<r.onset) { r.onset=baseline_end+freeze.onset; r.kind=3; }
            }
            if (r.onset!=none && time[r.onset]>=time[trip_index]-step) r.status=5;
            else if (r.onset!=none) { r.status=1; r.group=s; order.push_back(s); }
            else if (baseline.scale==0) r.status=4;
        }
        std::stable_sort(order.begin(),order.end(),[&](size_t a,size_t b){return results[a].onset<results[b].onset;});
        if (!order.empty()) {
            std::vector<size_t> parent(signal_count);
            std::iota(parent.begin(),parent.end(),0);
            const auto root = [&](size_t x) { while (parent[x]!=x) x=parent[x]; return x; };
            const size_t first=results[order[0]].onset;
            const size_t len=trip_index-first+1;
            for (size_t j=1;j<order.size();++j) {
                size_t b=order[j]; double best=.8; int bestlag=0; size_t leader=none;
                if (len<3) continue;
                for (size_t i=0;i<j;++i) {
                    size_t a=order[i]; if (results[a].onset>=results[b].onset) continue;
                    double corr=0; int lag=0;
                    const size_t gap=results[b].onset-results[a].onset;
                    const size_t limit=std::min({gap >= 1740 ? size_t{1800} : gap+60, size_t{1800}, len-1});
                    int rc=ts_lagged_correlation(signals[a]+first,signals[b]+first,len,limit,&corr,&lag);
                    if (rc==1) return 1;
                    if (rc==0 && corr>=.8) {
                        size_t ra=root(a), rb=root(b);
                        if (ra!=rb) parent[std::max(ra,rb)]=std::min(ra,rb);
                        if (corr>=best) { best=corr; bestlag=lag; leader=a; }
                    }
                }
                if (leader!=none) { results[b].follower=leader; results[b].lag=bestlag; }
            }
            for (size_t s : order) results[s].group=root(s);
        }
        std::copy(results.begin(),results.end(),out); *trip=trip_index; return 0;
    } catch (...) { return 1; }
}
