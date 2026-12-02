//! File-level orchestration for the analysis kernel.
use crate::ffi::{self, SignalResult};
use plantbench::table::Table;

pub fn human_duration(seconds: f64) -> String {
    if !seconds.is_finite() {
        return "not known".into();
    }
    let total = seconds.abs().round() as u64;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        if m > 0 {
            format!("{h} h {m} min")
        } else {
            format!("{h} h")
        }
    } else if m > 0 {
        if s > 0 {
            format!("{m} min {s} s")
        } else {
            format!("{m} min")
        }
    } else {
        format!("{s} s")
    }
}

fn median(values: impl Iterator<Item = f64>) -> Option<f64> {
    let mut v: Vec<_> = values.filter(|v| v.is_finite()).collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let m = v.len() / 2;
    Some(if v.len() % 2 == 0 {
        v[m - 1] / 2.0 + v[m] / 2.0
    } else {
        v[m]
    })
}

fn spread(values: &[f64]) -> Option<f64> {
    let middle = median(values.iter().copied())?;
    median(values.iter().map(|v| (v - middle).abs()))
}

fn significant(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    let exponent = value.abs().log10().floor() as i32;
    if !(-4..4).contains(&exponent) {
        return format!("{value:.3e}");
    }
    let digits = (3 - exponent).max(0) as usize;
    let s = format!("{value:.digits$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').into()
    } else {
        s
    }
}

pub fn correlation_text(correlation: f64) -> String {
    let rounded = format!("{correlation:.3}");
    if rounded == "1.000" {
        "above 0.999".into()
    } else {
        rounded
    }
}

pub fn meaning(
    table: &Table,
    result: &Analysis,
    index: usize,
    baseline_end: usize,
    correlation: Option<f64>,
) -> String {
    let s = &result.signals[index];
    let series = &table.series[index];
    let name = &series.name;
    let duration = human_duration(table.time[result.trip] - table.time[s.onset]);
    let first = result.ranked.first() == Some(&index);
    let end = if baseline_end == 0 {
        result.trip * 3 / 5
    } else {
        baseline_end
    };
    let after = &series.values[s.onset..=result.trip];
    let mut text = match s.kind {
        1 => {
            let mut text = format!("{name} left its normal range {duration} before the shutdown");
            if first {
                text.push_str(", earlier than every other signal in this file");
            }
            text.push('.');
            if let (Some(base), Some(level)) = (
                median(series.values[..end].iter().copied()),
                median(after.iter().copied()),
            ) {
                if level != base {
                    text.push_str(&format!(
                        " Its level moved {} from about {}.",
                        if level > base { "up" } else { "down" },
                        significant(base)
                    ));
                }
            }
            if first {
                text.push_str(" Start looking here: at what feeds, controls or measures this value. Being first does not prove it is the cause; something that is not recorded in this file may have moved earlier.");
            }
            text
        }
        2 => {
            let detrended: Vec<f64> = series
                .values
                .iter()
                .zip(&table.time)
                .map(|(&value, &time)| value - s.slope * (time - table.time[0]))
                .collect();
            let ratio = spread(&detrended[s.onset..=result.trip])
                .zip(spread(&detrended[..end]))
                .and_then(|(a, b)| {
                    if a > 0.0 && b > 0.0 {
                        Some(a / b)
                    } else {
                        None
                    }
                });
            let mut text = if let Some(r) = ratio {
                format!("{name} kept its level but became {:.1} times {} than normal {duration} before the shutdown.", if r >= 1.0 { r } else { 1.0/r }, if r >= 1.0 { "noisier" } else { "quieter" })
            } else {
                format!("{name} had a change in noise {duration} before the shutdown.")
            };
            text.push_str(" A measurement that turns restless often points to something working loose, cavitation or a failing sensor; one that turns unusually quiet often points to a blocked line or a stuck sensor.");
            text
        }
        3 => {
            let mut text = format!("{name} stopped changing {duration} before the shutdown");
            if let Some(value) = series.values.get(s.onset).filter(|v| v.is_finite()) {
                text.push_str(&format!(" and held {}", significant(*value)));
            }
            text.push_str(". A frozen reading usually means the transmitter, its wiring or its communication failed; the process itself may have kept moving unseen.");
            text
        }
        _ => format!("{name} left normal {duration} before the shutdown."),
    };
    if first && (s.kind == 2 || s.kind == 3) {
        text.push_str(" It is the earliest change in this file.");
    }
    if let (Some(leader), Some(corr)) = (table.series.get(s.follower), correlation) {
        let gap =
            human_duration(table.time[s.onset] - table.time[result.signals[s.follower].onset]);
        text.push_str(&format!(" It started {gap} after {} and then moved together with it (correlation {}), so it is more likely a consequence of the same fault than a second fault.", leader.name, correlation_text(corr)));
    }
    text
}

pub struct Analysis {
    pub trip: usize,
    pub signals: Vec<SignalResult>,
    pub ranked: Vec<usize>,
    pub consequences: usize,
}

pub fn analyze(
    table: &Table,
    baseline_end: usize,
    trip: Option<usize>,
) -> Result<Analysis, String> {
    let signals: Vec<&[f64]> = table.series.iter().map(|s| s.values.as_slice()).collect();
    let (trip, signals) = ffi::analyze(&table.time, &signals, baseline_end, trip)?;
    let mut ranked: Vec<usize> = signals
        .iter()
        .enumerate()
        .filter_map(|(i, s)| (s.status == 1).then_some(i))
        .collect();
    ranked.sort_by_key(|&i| signals[i].onset);
    let consequences = signals.iter().filter(|s| s.status == 5).count();
    Ok(Analysis {
        trip,
        signals,
        ranked,
        consequences,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readable_durations_and_numbers() {
        assert_eq!(correlation_text(0.9996), "above 0.999");
        assert_eq!(correlation_text(0.9988), "0.999");
        assert_eq!(human_duration(42.0), "42 s");
        assert_eq!(human_duration(835.0), "13 min 55 s");
        assert_eq!(human_duration(360.0), "6 min");
        assert_eq!(human_duration(3900.0), "1 h 5 min");
        assert_eq!(significant(12.345), "12.35");
        assert_eq!(median([3.0, 1.0, 2.0, f64::NAN].into_iter()), Some(2.0));
    }
}
