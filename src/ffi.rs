//! Checked interface to the C++ analysis kernel.

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SignalResult {
    pub onset: usize,
    pub follower: usize,
    pub group: usize,
    pub status: i32,
    pub kind: i32,
    pub lag: i32,
    pub median: f64,
    pub scale: f64,
    pub slope: f64,
}

extern "C" {
    fn ts_lagged_correlation(
        x: *const f64,
        y: *const f64,
        n: usize,
        max_lag: usize,
        correlation: *mut f64,
        lag: *mut i32,
    ) -> i32;
    fn ts_analyze(
        time: *const f64,
        signals: *const *const f64,
        signal_count: usize,
        count: usize,
        baseline_end: usize,
        trip: *mut usize,
        out: *mut SignalResult,
    ) -> i32;
}

pub fn correlation(x: &[f64], y: &[f64], max_lag: usize) -> Result<f64, String> {
    if x.len() != y.len() || x.len() < 3 || max_lag >= x.len() {
        return Err("invalid follower correlation window".into());
    }
    let mut value = 0.0;
    let mut lag = 0;
    let rc = unsafe {
        ts_lagged_correlation(
            x.as_ptr(),
            y.as_ptr(),
            x.len(),
            max_lag,
            &mut value,
            &mut lag,
        )
    };
    if rc == 0 && value.is_finite() {
        Ok(value)
    } else {
        Err("could not calculate follower correlation".into())
    }
}

pub fn analyze(
    time: &[f64],
    signals: &[&[f64]],
    baseline_end: usize,
    trip: Option<usize>,
) -> Result<(usize, Vec<SignalResult>), String> {
    if signals.is_empty() || signals.iter().any(|signal| signal.len() != time.len()) {
        return Err("signals must have the same number of samples as timestamps".into());
    }
    let pointers: Vec<_> = signals.iter().map(|signal| signal.as_ptr()).collect();
    let mut results = vec![SignalResult::default(); signals.len()];
    let mut trip_index = trip.unwrap_or(usize::MAX);
    // All slices remain alive for the call and each has the length passed to C.
    let status = unsafe {
        ts_analyze(
            time.as_ptr(),
            pointers.as_ptr(),
            pointers.len(),
            time.len(),
            baseline_end,
            &mut trip_index,
            results.as_mut_ptr(),
        )
    };
    match status {
        0 => Ok((trip_index, results)),
        2 => Err(
            "trip could not be estimated or fewer than 200 baseline samples are available".into(),
        ),
        _ => {
            Err("analysis kernel rejected the recording or encountered an arithmetic error".into())
        }
    }
}
