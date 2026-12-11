//! Analyse a historian recording around a plant trip.
mod analyze;
mod demo;
mod ffi;
mod render;

use plantbench::{
    launch::{self, LaunchMode},
    table::{format_timestamp, parse_timestamp, read_series, SeriesOptions},
};
use std::path::PathBuf;

fn main() {
    let code = run().unwrap_or_else(|e| {
        eprintln!("tripsleuth: {e}");
        2
    });
    if std::env::args_os().len() == 1 {
        launch::pause_if_own_console();
    }
    std::process::exit(code);
}

fn duration(s: &str) -> Result<f64, String> {
    let s = s.trim();
    let (number, multiplier) = if let Some(n) = s.strip_suffix('h') {
        (n, 3600.0)
    } else if let Some(n) = s.strip_suffix('m') {
        (n, 60.0)
    } else if let Some(n) = s.strip_suffix('s') {
        (n, 1.0)
    } else {
        (s, 1.0)
    };
    let n = number
        .parse::<f64>()
        .map_err(|_| format!("invalid duration: {s}"))?
        * multiplier;
    if !n.is_finite() || n <= 0.0 {
        return Err(format!("duration must be positive: {s}"));
    }
    Ok(n)
}
fn kind(k: i32) -> &'static str {
    match k {
        1 => "level moved",
        2 => "noise changed",
        3 => "froze",
        _ => "unknown",
    }
}
fn csv(s: &str) -> String {
    format!("\"{}\"", s.replace('\"', "\"\""))
}

/// Plain seconds for the CSV export; null when not finite, as before.
fn plain_seconds(v: f64) -> String {
    if v.is_finite() {
        format!("{v:?}")
    } else {
        "null".into()
    }
}

/// One ranked signal, typed; JSON is produced from it by `to_json`.
struct Row {
    signal: String,
    onset: String,
    seconds_before_trip: f64,
    kind: &'static str,
    follows: String,
    onset_gap_seconds: u64,
    group: usize,
}

impl Row {
    fn to_json(&self) -> Json {
        Json::Obj(vec![
            ("follows", Json::Str(self.follows.clone())),
            ("group", Json::Int(self.group as u64)),
            ("kind", Json::Str(self.kind.into())),
            ("onset", Json::Str(self.onset.clone())),
            ("onset_gap_seconds", Json::Int(self.onset_gap_seconds)),
            ("seconds_before_trip", Json::Float(self.seconds_before_trip)),
            ("signal", Json::Str(self.signal.clone())),
        ])
    }
}

/// A JSON value written by hand. Objects keep the key order given, which is
/// alphabetical everywhere, as the previous serializer emitted it.
enum Json {
    Str(String),
    Int(u64),
    Float(f64),
    Arr(Vec<Json>),
    Obj(Vec<(&'static str, Json)>),
}

impl Json {
    /// Pretty-printed with two-space indentation; non-finite numbers become null.
    fn write_pretty(&self, out: &mut String, depth: usize) {
        match self {
            Json::Str(s) => write_json_str(out, s),
            Json::Int(n) => out.push_str(&n.to_string()),
            Json::Float(x) if x.is_finite() => out.push_str(&x.to_string()),
            Json::Float(_) => out.push_str("null"),
            Json::Arr(items) if items.is_empty() => out.push_str("[]"),
            Json::Arr(items) => {
                out.push_str("[\n");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(",\n");
                    }
                    push_indent(out, depth + 1);
                    item.write_pretty(out, depth + 1);
                }
                out.push('\n');
                push_indent(out, depth);
                out.push(']');
            }
            Json::Obj(fields) if fields.is_empty() => out.push_str("{}"),
            Json::Obj(fields) => {
                out.push_str("{\n");
                for (i, (key, value)) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push_str(",\n");
                    }
                    push_indent(out, depth + 1);
                    write_json_str(out, key);
                    out.push_str(": ");
                    value.write_pretty(out, depth + 1);
                }
                out.push('\n');
                push_indent(out, depth);
                out.push('}');
            }
        }
    }
}

fn push_indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

/// Quotes and escapes a string per JSON: quote, backslash, and control characters as \u00XX.
fn write_json_str(out: &mut String, s: &str) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let b = c as u8;
                out.push_str("\\u00");
                out.push(HEX[(b >> 4) as usize] as char);
                out.push(HEX[(b & 0xf) as usize] as char);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn ignore_matches(pattern: &str, name: &str) -> bool {
    let pattern = pattern.to_lowercase();
    let name = name.to_lowercase();
    if !pattern.contains(['*', '?']) {
        return name.contains(&pattern);
    }
    let p: Vec<char> = pattern.chars().collect();
    let s: Vec<char> = name.chars().collect();
    let (mut i, mut j, mut star, mut restart) = (0, 0, None, 0);
    while j < s.len() {
        if i < p.len() && (p[i] == '?' || p[i] == s[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            star = Some(i);
            i += 1;
            restart = j;
        } else if let Some(k) = star {
            restart += 1;
            j = restart;
            i = k + 1;
        } else {
            return false;
        }
    }
    while i < p.len() && p[i] == '*' {
        i += 1;
    }
    i == p.len()
}

fn run() -> Result<i32, String> {
    let args: Vec<String> = std::env::args_os()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let mut input = None;
    let mut trip = None;
    let mut baseline = None;
    let mut ignores = Vec::new();
    let mut includes = Vec::new();
    let mut export = None;
    let mut json = false;
    let mut no_open = false;
    let mut out = None;
    let mut top = 12usize;
    let mut i = 1;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--help" || arg == "-h" {
            println!("tripsleuth FILE|demo [--trip TIME] [--baseline DURATION] [--include PATTERN] [--ignore PATTERN] [--top N] [--json] [--export PATH] [--out PATH] [--no-open]\n--include and --ignore (repeatable, ignore wins): case-insensitive substring, or whole-name wildcard pattern using * and ?");
            return Ok(0);
        }
        if arg == "--version" {
            println!(
                "{}\nYunus Emre Vurgun & Fable 5.2",
                env!("CARGO_PKG_VERSION")
            );
            return Ok(0);
        }
        if arg == "--json" {
            json = true;
        } else if arg == "--no-open" {
            no_open = true;
        } else if [
            "--trip",
            "--baseline",
            "--ignore",
            "--include",
            "--top",
            "--export",
            "--out",
        ]
        .contains(&arg.as_str())
        {
            i += 1;
            let value = args
                .get(i)
                .filter(|v| !v.starts_with("--") && !v.is_empty())
                .ok_or_else(|| format!("{arg} requires a value"))?;
            match arg.as_str() {
                "--trip" => {
                    let v = value
                        .parse::<f64>()
                        .ok()
                        .filter(|n| n.is_finite())
                        .or_else(|| parse_timestamp(value, true))
                        .ok_or_else(|| format!("invalid trip time: {value}"))?;
                    trip = Some(v);
                }
                "--baseline" => baseline = Some(duration(value)?),
                "--include" => includes.push(value.clone()),
                "--ignore" => ignores.push(value.clone()),
                "--top" => {
                    top = value
                        .parse()
                        .map_err(|_| "--top expects a positive integer")?;
                    if top == 0 {
                        return Err("--top expects a positive integer".into());
                    }
                }
                "--export" => export = Some(PathBuf::from(value)),
                "--out" => out = Some(PathBuf::from(value)),
                _ => unreachable!(),
            }
        } else if arg.starts_with('-') {
            return Err(format!("unknown option {arg}"));
        } else if input.replace(arg.clone()).is_some() {
            return Err("only one input file may be given".into());
        }
        i += 1;
    }
    let input = if args.len() == 1 {
        let intro = launch::about(
            "tripsleuth",
            env!("CARGO_PKG_VERSION"),
            "Ranks signals that left normal before a plant trip.",
        );
        match launch::resolve_input(&args, &intro) {
            LaunchMode::Demo => "demo".to_string(),
            LaunchMode::Path(p) | LaunchMode::Guided(Some(p)) => p.to_string_lossy().into_owned(),
            LaunchMode::Guided(None) => return Ok(0),
            LaunchMode::Error(e) => return Err(e.to_string()),
        }
    } else {
        input.ok_or("expected a CSV file or demo")?
    };
    let path = if input == "demo" {
        let p = PathBuf::from("tripsleuth-demo.csv");
        demo::write_demo(&p).map_err(|e| format!("could not write demo: {e}"))?;
        p
    } else {
        PathBuf::from(input)
    };
    let report_path = out.or_else(|| (!json).then(|| path.with_extension("tripsleuth.html")));
    let outputs: Vec<_> = report_path
        .as_deref()
        .into_iter()
        .chain(export.as_deref())
        .collect();
    plantbench::output::check_paths(&[&path], &outputs)?;
    let mut table = read_series(&path, &SeriesOptions::default()).map_err(|e| e.to_string())?;
    table.series.retain(|s| {
        (includes.is_empty() || includes.iter().any(|p| ignore_matches(p, &s.name)))
            && !ignores.iter().any(|p| ignore_matches(p, &s.name))
    });
    if table.series.is_empty() {
        return Err("no signals remain after filtering".into());
    }
    let trip_index = match trip {
        Some(t) => {
            if t < table.time[0] || t > *table.time.last().unwrap() {
                return Err("trip is outside the recording".into());
            }
            Some(
                table
                    .time
                    .partition_point(|&x| x < t)
                    .min(table.time.len() - 1),
            )
        }
        None => None,
    };
    let baseline_end = baseline.map_or(0, |d| {
        table.time.partition_point(|&x| x < table.time[0] + d)
    });
    let result = analyze::analyze(&table, baseline_end, trip_index)?;
    let verdict = if let Some(&first) = result.ranked.first() {
        format!("{} went wrong first, {} before the trip; {} signals left normal before the trip; {} moved with the shutdown.", table.series[first].name, analyze::human_duration(table.time[result.trip]-table.time[result.signals[first].onset]), result.ranked.len(), result.consequences)
    } else {
        "no departure from normal found".into()
    };
    let mut rows = Vec::new();
    for &index in &result.ranked {
        let signal = &result.signals[index];
        let follows = table
            .series
            .get(signal.follower)
            .map(|s| s.name.as_str())
            .unwrap_or("");
        let gap = if follows.is_empty() {
            0
        } else {
            (table.time[signal.onset] - table.time[result.signals[signal.follower].onset]).round()
                as u64
        };
        rows.push(Row {
            signal: table.series[index].name.clone(),
            onset: format_timestamp(table.time[signal.onset]),
            seconds_before_trip: table.time[result.trip] - table.time[signal.onset],
            kind: kind(signal.kind),
            follows: follows.to_string(),
            onset_gap_seconds: gap,
            group: signal.group,
        });
    }
    if let Some(file) = export {
        let mut data = String::from("signal,onset,seconds before trip,kind,follows,group\n");
        for row in &rows {
            data.push_str(&format!(
                "{},{},{},{},{},{}\n",
                csv(&row.signal),
                csv(&row.onset),
                plain_seconds(row.seconds_before_trip),
                csv(row.kind),
                csv(&row.follows),
                row.group
            ));
        }
        std::fs::write(file, data).map_err(|e| format!("could not write export: {e}"))?;
    }
    if json {
        let excluded = result
            .signals
            .iter()
            .enumerate()
            .filter_map(|(index, signal)| {
                let reason = match signal.status {
                    2 => "restless in baseline",
                    3 => "fewer than 200 baseline samples",
                    4 => "constant baseline and unchanged",
                    _ => return None,
                };
                Some(Json::Obj(vec![
                    ("name", Json::Str(table.series[index].name.clone())),
                    ("reason", Json::Str(reason.into())),
                ]))
            })
            .collect();
        let document = Json::Obj(vec![
            ("unjudged", Json::Arr(excluded)),
            (
                "trip_source",
                Json::Str(if trip.is_some() { "given" } else { "estimated" }.into()),
            ),
            ("consequences", Json::Int(result.consequences as u64)),
            ("ranked", Json::Arr(rows.iter().map(Row::to_json).collect())),
            ("trip", Json::Str(format_timestamp(table.time[result.trip]))),
            ("verdict", Json::Str(verdict.clone())),
        ]);
        let mut text = String::new();
        document.write_pretty(&mut text, 0);
        println!("{text}");
    } else {
        println!("{verdict}");
        for row in &rows {
            let followed = if row.follows.is_empty() {
                String::new()
            } else {
                format!(
                    "; followed {} by {}",
                    row.follows,
                    analyze::human_duration(row.onset_gap_seconds as f64)
                )
            };
            println!(
                "{} before trip: {} ({}){}",
                analyze::human_duration(row.seconds_before_trip),
                row.signal,
                row.kind,
                followed
            );
        }
        for (j, s) in result.signals.iter().enumerate() {
            let reason = match s.status {
                2 => "restless, cannot be judged",
                3 => "fewer than 200 baseline samples",
                4 => "constant, cannot be judged",
                _ => continue,
            };
            println!("{}: {reason}", table.series[j].name);
        }
    }
    if let Some(report_path) = report_path {
        use plantbench::report::Severity;
        let mut report = render::TripReport {
            input_name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            trip_time: table.time[result.trip],
            verdict: verdict.clone(),
            verdict_severity: if rows.is_empty() {
                Severity::Normal
            } else {
                Severity::Warning
            },
            samples: table.time.len(),
            ..Default::default()
        };
        for &j in &result.ranked {
            let s = &result.signals[j];
            let series = &table.series[j];
            let onset = table.time[s.onset];
            report.timeline.push(render::TimelineSegment {
                row: series.name.clone(),
                start: onset,
                end: table.time[result.trip],
                state: "Left normal".into(),
                severity: Severity::Warning,
            });
            report.results.push(render::TagResult {
                tag: series.name.clone(),
                onset_time: onset,
                lead_seconds: table.time[result.trip] - onset,
                kind: kind(s.kind).into(),
                follows: table
                    .series
                    .get(s.follower)
                    .map(|leader| leader.name.clone())
                    .unwrap_or_default(),
            });
            if report.findings.len() < top {
                let mut facts = vec![
                    ("Onset".into(), format_timestamp(onset)),
                    (
                        "Before trip".into(),
                        analyze::human_duration(table.time[result.trip] - onset),
                    ),
                    ("Kind".into(), kind(s.kind).into()),
                ];
                let mut correlation = None;
                if let Some(leader) = table.series.get(s.follower) {
                    let leader_result = &result.signals[s.follower];
                    let first = result.signals[result.ranked[0]].onset;
                    let len = result.trip - first + 1;
                    let limit = s
                        .onset
                        .saturating_sub(leader_result.onset)
                        .saturating_add(60)
                        .min(1800)
                        .min(len - 1);
                    let corr = ffi::correlation(
                        &leader.values[first..=result.trip],
                        &series.values[first..=result.trip],
                        limit,
                    )?;
                    correlation = Some(corr);
                    facts.push((
                        "Onset gap".into(),
                        analyze::human_duration(onset - table.time[leader_result.onset]),
                    ));
                    facts.push(("Correlation".into(), analyze::correlation_text(corr)));
                }
                let suffix = if result.ranked.first() == Some(&j) {
                    ", first to leave normal".to_string()
                } else if let Some(leader) = table.series.get(s.follower) {
                    format!(", following {}", leader.name)
                } else {
                    String::new()
                };
                report.findings.push(render::FindingEvidence {
                    severity: Severity::Warning,
                    title: format!("{}: {}{}", series.name, kind(s.kind), suffix),
                    facts,
                    tag: series.name.clone(),
                    unit: series.unit.clone(),
                    onset_time: onset,
                    time: table.time.clone(),
                    value: series.values.clone(),
                    meaning: analyze::meaning(&table, &result, j, baseline_end, correlation),
                    baseline: Some(render::BaselineBand {
                        start: table.time[0],
                        end: table.time[result.trip],
                        median: s.median,
                        lo: s.median - 3.0 * s.scale,
                        hi: s.median + 3.0 * s.scale,
                        slope: s.slope,
                    }),
                });
            }
        }
        for (j, s) in result.signals.iter().enumerate() {
            let reason = match s.status {
                2 => "restless in baseline",
                3 => "fewer than 200 baseline samples",
                4 => "constant baseline and unchanged",
                _ => continue,
            };
            report.unjudged.push(render::UnjudgedTag {
                tag: table.series[j].name.clone(),
                reason: reason.into(),
            });
        }
        report.parameters = vec![
            (
                "Trip".into(),
                if trip.is_some() {
                    "given".into()
                } else {
                    "estimated from simultaneous steps".into()
                },
            ),
            ("Finding limit".into(), top.to_string()),
        ];
        if !includes.is_empty() {
            report
                .parameters
                .push(("Include".into(), includes.join(", ")));
        }
        if !ignores.is_empty() {
            report
                .parameters
                .push(("Ignore".into(), ignores.join(", ")));
        }
        render::write(&report, &report_path).map_err(|e| format!("could not write report: {e}"))?;
        if !json && launch::should_open_browser(no_open) {
            if let Err(e) = launch::open_in_browser(&report_path) {
                eprintln!("Could not open report: {e}");
            }
        }
    }
    Ok(i32::from(!result.ranked.is_empty()))
}

#[cfg(test)]
mod json_tests {
    use super::*;

    #[test]
    fn escapes_json_strings() {
        let mut out = String::new();
        write_json_str(&mut out, "a\"b\\c\n");
        assert_eq!(out, r#""a\"b\\c\u000a""#);
    }

    #[test]
    fn nonfinite_json_numbers_are_null() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut out = String::new();
            Json::Float(value).write_pretty(&mut out, 0);
            assert_eq!(out, "null");
        }
    }
}
