#include "../core/tripsleuth_core.h"
#include "../core/freeze.h"
#include "../core/noise.h"
#include "../ml/tripsleuth_ml.h"
#include <cassert>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <vector>
int main() {
    ts_cusum s{}; assert(ts_cusum_init(&s, 0, 1, .5, 5)==0);
    for (int i=0;i<4;++i) assert(ts_cusum_feed(&s,0)==0);
    for (int i=0;i<3;++i) assert(ts_cusum_feed(&s,3)==0);
    assert(s.crossed && s.onset==3 && s.direction==1 && s.maximum>5);
    ts_cusum falling{}; assert(ts_cusum_init(&falling,0,1,.5,5)==0);
    assert(ts_cusum_feed(&falling,0)==0);
    for (int i=0;i<3;++i) assert(ts_cusum_feed(&falling,-3)==0);
    assert(falling.crossed && falling.direction==-1 && falling.onset==0);
    ts_cusum gap{}; assert(ts_cusum_init(&gap,0,1,.5,5)==0);
    ts_cusum_feed(&gap,3); ts_cusum_gap(&gap);
    for (int i=0;i<3;++i) ts_cusum_feed(&gap,3);
    assert(gap.crossed && gap.onset==0);
    ts_cusum after_gap{}; assert(ts_cusum_init(&after_gap,0,1,.5,5)==0);
    assert(ts_cusum_feed(&after_gap,0)==0 && ts_cusum_gap(&after_gap)==0);
    for (int i=0;i<3;++i) assert(ts_cusum_feed(&after_gap,3)==0);
    assert(after_gap.crossed && after_gap.onset==0);
    auto count=s.count; assert(ts_cusum_feed(&s,std::numeric_limits<double>::quiet_NaN())!=0 && s.count==count);
    s.count=std::numeric_limits<size_t>::max(); assert(ts_cusum_feed(&s,0)!=0 && s.count==std::numeric_limits<size_t>::max());
    double v[]={0,1,-1,2,-2,1,-1,0}; ts_baseline b{};
    assert(ts_fit_baseline(v,8,&b)==0 && b.count==8 && b.mad>0 && b.difference_mad>0);
    double with_gap[]={0,1,std::numeric_limits<double>::quiet_NaN(),10,11};
    assert(ts_fit_baseline(with_gap,5,&b)==0 && b.count==4 && b.difference_count==2);
    double times[]={0,1,3,6,10,15,21};
    double drift[]={10,12,16,22,30,40,52}; double fitted_slope=0;
    assert(ts_fit_detrended_baseline(times,drift,7,&b,&fitted_slope)==0 && fitted_slope==2 && b.scale==0 && b.median==10);
    double bad_times[]={0,1,3,3,10,15,21};
    assert(ts_fit_detrended_baseline(bad_times,drift,7,&b,&fitted_slope)==1);
    double constant[]={1,1,1,1}; assert(ts_fit_baseline(constant,4,&b)==0 && b.scale==0);
    double quantized[]={0,0,0,0,1,0,0}; assert(ts_fit_baseline(quantized,7,&b)==0 && b.mad==0 && b.scale>=0.5);
    double irregular[]={0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,1,2.1}; assert(ts_fit_baseline(irregular,22,&b)==0 && b.scale<0.5);
    std::vector<double> gaps(1000,0);
    for (int i=1;i<=8;++i) gaps.push_back(i);
    gaps.push_back(9.1); assert(ts_fit_baseline(gaps.data(),gaps.size(),&b)==0 && b.scale<0.5);
    gaps.pop_back(); gaps.push_back(9); gaps.push_back(10.1);
    assert(ts_fit_baseline(gaps.data(),gaps.size(),&b)==0 && b.scale>=0.5);
    std::vector<double> guard_t(200), guard_v(200);
    for (int i=0;i<200;++i) { guard_t[i]=i; guard_v[i]=(i%2 ? 1.0 : -1.0); }
    int restless=0; assert(ts_split_guard(guard_t.data(),guard_v.data(),200,&restless)==0 && !restless);
    for (int i=100;i<200;++i) guard_v[i]+=20;
    assert(ts_split_guard(guard_t.data(),guard_v.data(),200,&restless)==0 && restless);
    double x[]={0,2,1,4,0,3,1,5}; double y[]={9,0,2,1,4,0,3,1}; double r=0; int lag=0;
    assert(ts_lagged_correlation(x,y,8,2,&r,&lag)==0 && r>.999 && lag==1);
    double c[]={1,.9,.1,.9,1,.2,.1,.2,1}; size_t groups[3];
    assert(ts_cluster(c,3,.3,groups)==0 && groups[0]==groups[1] && groups[2]!=groups[0]);
    double chain[]={1,.9,.1,.9,1,.9,.1,.9,1};
    assert(ts_cluster(chain,3,.2,groups)==0 && groups[0]==groups[1] && groups[1]==groups[2]);
    size_t onset[]={9,1,5}, order[3]; assert(ts_rank(onset,3,order)==0 && order[0]==1 && order[1]==2 && order[2]==0);
    ts_rolling_noise quiet{}; assert(ts_rolling_noise_init(&quiet, 1)==0);
    for (int i=0;i<38;++i) assert(ts_rolling_noise_feed(&quiet,0)==0);
    assert(!quiet.triggered);
    assert(ts_rolling_noise_feed(&quiet,0)==0 && quiet.triggered && quiet.direction==-1 && quiet.onset==29);
    ts_rolling_noise noisy{}; assert(ts_rolling_noise_init(&noisy,1)==0);
    for (int i=0;i<39;++i) assert(ts_rolling_noise_feed(&noisy,i%2 ? 10 : -10)==0);
    assert(noisy.triggered && noisy.direction==1 && noisy.onset==29);
    ts_rolling_noise missing{}; assert(ts_rolling_noise_init(&missing,1)==0);
    for (int i=0;i<35;++i) assert(ts_rolling_noise_feed(&missing,0)==0);
    assert(ts_rolling_noise_feed(&missing,std::numeric_limits<double>::quiet_NaN())==0);
    for (int i=0;i<38;++i) assert(ts_rolling_noise_feed(&missing,0)==0);
    assert(!missing.triggered);
    assert(ts_rolling_noise_feed(&missing,0)==0 && missing.triggered && missing.onset==65);
    assert(ts_rolling_noise_init(&missing,0)!=0);
    ts_constant_change cc{}; assert(ts_constant_change_init(&cc, 1)==TS_FREEZE_OK);
    assert(ts_constant_change_feed(&cc,std::numeric_limits<double>::quiet_NaN())==TS_FREEZE_OK && !cc.triggered);
    assert(ts_constant_change_feed(&cc,2)==TS_FREEZE_OK && cc.triggered && cc.onset==1);
    ts_freeze f{}; assert(ts_freeze_init(&f,2)==TS_FREEZE_OK);
    for (int i=0;i<20;++i) assert(ts_freeze_feed(&f,1)==TS_FREEZE_OK && !f.triggered);
    assert(ts_freeze_feed(&f,1)==TS_FREEZE_OK && f.triggered && f.onset==0);
    assert(ts_freeze_init(&f,5)==TS_FREEZE_OK);
    for (int i=0;i<25;++i) assert(ts_freeze_feed(&f,1)==TS_FREEZE_OK && !f.triggered);
    assert(ts_freeze_feed(&f,1)==TS_FREEZE_OK && f.triggered);
    assert(ts_freeze_init(&f,2)==TS_FREEZE_OK);
    ts_freeze_feed(&f,1); ts_freeze_feed(&f,1); ts_freeze_feed(&f,std::numeric_limits<double>::quiet_NaN()); ts_freeze_feed(&f,1); assert(!f.triggered);
    assert(ts_freeze_init(&f,0)==TS_FREEZE_INVALID);
    assert(ts_constant_change_init(&cc,std::numeric_limits<double>::infinity())==TS_FREEZE_INVALID);

    constexpr size_t n=7200, tags=40, trip=6000, baseline=3600;
    std::vector<double> scene_time(n);
    std::vector<std::vector<double>> scene(tags,std::vector<double>(n));
    std::vector<const double *> columns(tags);
    for (size_t i=0;i<n;++i) {
        scene_time[i]=static_cast<double>(i);
        for (size_t j=0;j<tags;++j) scene[j][i]=j>=29 ? 0.0 : static_cast<double>((i+j)%2 ? 1 : -1);
        if (i>=5160) scene[0][i]-=(i-5160)*0.08;
        if (i>=5460) scene[1][i]+=(i-5460)*0.08;
        if (i>=5640) scene[2][i]*=10;
        if (i>=5820) scene[3][i]=0;
        for (size_t j=4;j<16;++j) if (i>=trip) scene[j][i]+=20;
        scene[16][i]+=i*0.001;
        if (i>=2000) scene[17][i]+=20;
    }
    for (size_t j=0;j<tags;++j) columns[j]=scene[j].data();
    std::vector<ts_result> found(tags);
    size_t selected_trip=trip;
    assert(ts_analyze(scene_time.data(),columns.data(),tags,n,baseline,&selected_trip,found.data())==0);
    assert(found[0].status==1 && found[0].kind==1 && found[0].onset>=5100 && found[0].onset<=5220);
    assert(found[1].status==1 && found[1].kind==1 && found[1].onset>=5400 && found[1].onset<=5520);
    assert(found[2].status==1 && found[2].kind==2 && found[2].onset>=5610 && found[2].onset<=5670);
    assert(found[3].status==1 && found[3].kind==3 && found[3].onset>=5790 && found[3].onset<=5850);
    assert(found[0].onset<found[1].onset && found[1].onset<found[2].onset && found[2].onset<found[3].onset);
    assert(found[1].follower==0 && found[1].group==found[0].group);
    double follower_correlation=0; int follower_lag=0;
    const size_t first=found[0].onset, length=trip-first+1;
    const size_t max_lag=std::min(found[1].onset-first+60, length-1);
    assert(ts_lagged_correlation(scene[0].data()+first,scene[1].data()+first,length,max_lag,&follower_correlation,&follower_lag)==0 && follower_correlation>=.8);
    assert(found[2].follower==std::numeric_limits<size_t>::max());
    for (size_t j=4;j<16;++j) assert(found[j].status==5 && found[j].onset==trip);
    assert(found[16].status==0 && found[17].status==2);
    for (size_t j=18;j<29;++j) assert(found[j].status==0);
    for (size_t j=29;j<tags;++j) assert(found[j].status==4);
    // The demo's seeded broadband vibration can cross level CUSUM before noise confirms.
    std::vector<double> vibration(n);
    unsigned long long seed=0x20260614ULL;
    for (size_t i=0;i<n;++i) for (size_t j=0;j<tags;++j) {
        seed=seed*6364136223846793005ULL+1;
        if (j==2) {
            double random=static_cast<double>(static_cast<unsigned int>(seed>>32))/4294967295.0-.5;
            vibration[i]=100.0+random*(i>=5640 ? 10.0 : 1.0);
        }
    }
    const double *vibration_column[]={vibration.data()}; ts_result vibration_result{};
    size_t vibration_trip=trip;
    assert(ts_analyze(scene_time.data(),vibration_column,1,n,baseline,&vibration_trip,&vibration_result)==0);
    assert(vibration_result.status==1 && vibration_result.kind==2 && vibration_result.onset>=5610 && vibration_result.onset<=5670);
    std::vector<double> shifted(n);
    for (size_t i=0;i<n;++i) shifted[i]=vibration[i<5640 ? i : i-3000] + (i>=5640 ? 2*vibration_result.scale : 0);
    const double *shift_column[]={shifted.data()}; ts_result shift_result{};
    size_t shift_trip=trip;
    assert(ts_analyze(scene_time.data(),shift_column,1,n,baseline,&shift_trip,&shift_result)==0);
    assert(shift_result.status==1 && shift_result.kind==1);
    selected_trip=std::numeric_limits<size_t>::max();
    assert(ts_analyze(scene_time.data(),columns.data(),tags,n,0,&selected_trip,found.data())==0);
    assert(selected_trip>=trip-2 && selected_trip<=trip+2);
    // A wide recording of independent seeded noise must not produce early findings.
    {
        constexpr size_t signals=2000, samples=700, trip_at=600, base_end=360;
        std::vector<double> t(samples);
        std::vector<std::vector<double>> data(signals,std::vector<double>(samples));
        std::vector<const double *> ptrs(signals);
        std::vector<ts_result> results(signals);
        unsigned long long state=0x123456789abcdefULL;
        for (size_t i=0;i<samples;++i) {
            t[i]=static_cast<double>(i);
            for (size_t j=0;j<signals;++j) {
                state=state*6364136223846793005ULL+1;
                data[j][i]=static_cast<double>(static_cast<unsigned int>(state>>32))/4294967295.0-0.5;
                if (j<100 && i>=trip_at) data[j][i]+=20;
            }
        }
        for (size_t j=0;j<signals;++j) ptrs[j]=data[j].data();
        size_t selected=trip_at;
        assert(ts_analyze(t.data(),ptrs.data(),signals,samples,base_end,&selected,results.data())==0);
        size_t ranked=0, restless_count=0;
        for (const auto &result:results) { ranked+=result.status==1; restless_count+=result.status==2; }
        assert(ranked==0 && restless_count<=signals/100);
    }
    if (std::getenv("TRIPSLEUTH_BENCH")) {
        constexpr size_t bench_signals=5000, bench_samples=2000;
        std::vector<double> bench_time(bench_samples), bench_values(bench_samples);
        for (size_t i=0;i<bench_samples;++i) { bench_time[i]=static_cast<double>(i); bench_values[i]=i%2 ? 1.0 : -1.0; }
        std::vector<const double *> bench_columns(bench_signals,bench_values.data());
        std::vector<ts_result> bench_results(bench_signals);
        size_t bench_trip=1800;
        const auto started=std::chrono::steady_clock::now();
        assert(ts_analyze(bench_time.data(),bench_columns.data(),bench_signals,bench_samples,1000,&bench_trip,bench_results.data())==0);
        const std::chrono::duration<double> elapsed=std::chrono::steady_clock::now()-started;
        std::printf("5000 signals x 2000 samples: %.3f s\n",elapsed.count());
    }
    return 0;
}
