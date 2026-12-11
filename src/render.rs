//! The HTML report of one tripsleuth run.
//!
//! [`TripReport`] is the renderer's own data. The analysis side fills it, this
//! module turns it into a `plantbench::report::Report` and writes the file.
//! Nothing here reads a file, calls a kernel or looks at `analyze.rs`, so the
//! two sides can be built and tested apart and joined once in `main.rs`.
//!
//! Gap rule. Every evidence series keeps its missing readings as `NaN` at their
//! own sample time, and the shared renderer draws those as breaks in the line.
//! Never shorten a series to skip a gap and never bridge one with an
//! interpolated value: a gap is a fact about the recording, not a missing
//! number. Times are Unix seconds throughout; the renderer labels them as
//! dates and clock times.

use plantbench::report::{
    Band, Block, Cell, Chart, Finding, LineChart, LineSeries, Marker, Report, Section, Severity,
    StateSpan, StateTimeline, Table, TimelineRow, XAxis,
};
use plantbench::table::format_timestamp;
use std::path::Path;

/// Findings printed above the full result table. Further results stay in the
/// table, which is the honest place for them.
const MAX_FINDINGS: usize = usize::MAX;

/// The whole run, ready to render.
///
/// Fill the fields directly; `Default` gives an empty report that still renders.
/// `findings` are ordered most important first and carry the severity that
/// states their rank, because the shared page sorts findings by severity and
/// only then keeps the caller's order.
#[derive(Clone, Debug, Default)]
pub(crate) struct TripReport {
    /// File name only, no path.
    pub input_name: String,
    /// Human period, e.g. "2026-06-14 06:00:00 to 2026-06-14 11:59:55". When
    /// empty, `samples` is used instead as a "Rows" cell.
    pub period: String,
    /// Samples per tag, used only when `period` is empty.
    pub samples: usize,
    /// Local time of the run. The one value allowed to differ between runs.
    pub generated: String,
    /// First 12 hex digits of the input's SHA-256.
    pub sha256_12: String,
    /// Unix seconds of the trip. Non-finite means the trip was not identified,
    /// which the report then says in words.
    pub trip_time: f64,
    /// One sentence carrying the main number.
    pub verdict: String,
    pub verdict_severity: Severity,
    /// Title of the state timeline, e.g. "Sequence of states".
    pub timeline_title: String,
    /// State spans on a shared axis, in the order they are given. Rows appear
    /// in the order their first segment does.
    pub timeline: Vec<TimelineSegment>,
    /// Ranked leads, most important first, each with its own evidence chart.
    pub findings: Vec<FindingEvidence>,
    /// Every judged signal, ranked. Rendered as one table.
    pub results: Vec<TagResult>,
    /// One or two sentences above the result table. Optional.
    pub results_note: String,
    /// Signals that moved together.
    pub groups: Vec<TagGroup>,
    /// Three to six plain sentences for "How this was worked out".
    pub method: Vec<String>,
    /// The parameters used, as label/value pairs.
    pub parameters: Vec<(String, String)>,
    /// Signals the tool could not judge, with the reason.
    pub unjudged: Vec<UnjudgedTag>,
    /// Anything else the reader must know about the limits of this run.
    pub caveats: Vec<String>,
    /// Every technical term the report uses.
    pub glossary: Vec<(String, String)>,
}

/// One state change on the shared timeline.
#[derive(Clone, Debug, Default)]
pub(crate) struct TimelineSegment {
    /// Row label, e.g. "Pump" or "Alarm". Rows are created in first-seen order.
    pub row: String,
    /// Unix seconds, inclusive. A non-finite segment is dropped.
    pub start: f64,
    /// Unix seconds, exclusive. A non-finite segment is dropped.
    pub end: f64,
    /// State name shown in the legend, e.g. "Running", "Stopped", "Tripped".
    pub state: String,
    /// `Normal` gives the state a neutral tone; a segment that is part of the
    /// finding carries its severity colour.
    pub severity: Severity,
}

/// The normal range of a signal, measured on its baseline.
#[derive(Clone, Debug, Default)]
pub(crate) struct BaselineBand {
    /// Baseline window in Unix seconds.
    pub start: f64,
    pub end: f64,
    /// Baseline median. Drawn as a dashed level.
    pub median: f64,
    /// Band edges around the median, already scaled, in signal units.
    pub lo: f64,
    pub hi: f64,
    pub slope: f64,
}

/// One ranked lead with the series that shows it.
#[derive(Clone, Debug, Default)]
pub(crate) struct FindingEvidence {
    pub severity: Severity,
    /// States the result: "Cooling water flow began falling 8 min 55 s before
    /// the trip".
    pub title: String,
    /// Two to four key numbers as label/value pairs, already formatted.
    pub facts: Vec<(String, String)>,
    /// Plain words for a reader who has never heard of the method: what it is,
    /// why it matters, what to do next.
    pub meaning: String,
    /// Tag name, used for the chart title.
    pub tag: String,
    /// Signal unit, empty when unknown.
    pub unit: String,
    /// Unix seconds of the onset. Non-finite draws no onset marker.
    pub onset_time: f64,
    /// Sample times, ascending, Unix seconds.
    pub time: Vec<f64>,
    /// Readings, one per time, `NaN` where the recording has no value.
    pub value: Vec<f64>,
    /// The baseline band drawn behind the series. None when the baseline was
    /// too short or too flat to measure.
    pub baseline: Option<BaselineBand>,
}

/// One judged signal in the full result table.
#[derive(Clone, Debug, Default)]
pub(crate) struct TagResult {
    pub tag: String,
    pub onset_time: f64,
    pub lead_seconds: f64,
    pub kind: String,
    pub follows: String,
}

/// Signals whose changes look like one event.
#[derive(Clone, Debug, Default)]
pub(crate) struct TagGroup {
    /// Short name, e.g. "Group 1".
    pub name: String,
    pub members: Vec<String>,
    /// What ties them together: the lag and the correlation, in words.
    pub note: String,
}

/// A signal the tool refused to rank.
#[derive(Clone, Debug, Default)]
pub(crate) struct UnjudgedTag {
    pub tag: String,
    pub reason: String,
}

/// Formats a duration as "1 h 12 min", "9 min 05 s" or "45 s". A non-finite
/// value says so instead of printing a number.
fn clock(seconds: f64) -> String {
    let text = crate::analyze::human_duration(seconds);
    if seconds < -0.5 {
        format!("{text} after")
    } else {
        text
    }
}

/// Formats a clock time from Unix seconds.
fn time_of(unix_seconds: f64) -> String {
    if !unix_seconds.is_finite() {
        return "not known".to_string();
    }
    format_timestamp(unix_seconds)
}

/// The complete report object. Pure: the same input gives the same bytes.
pub(crate) fn build(data: &TripReport) -> Report {
    let subject = Path::new(&data.input_name)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "the input file".to_string());

    let mut report = Report::new("tripsleuth", env!("CARGO_PKG_VERSION"))
        .title(&format!("Trip analysis of {subject}"));
    report = report.meta("Input", &subject);
    if !data.period.is_empty() {
        report = report.meta("Period", &data.period);
    } else if data.samples > 0 {
        report = report.meta("Rows", &format!("{} samples per tag", data.samples));
    }
    if !data.generated.is_empty() {
        report = report.meta("Generated", &data.generated);
    }
    if !data.sha256_12.is_empty() {
        report = report.meta("SHA-256", &data.sha256_12);
    }

    report = report
        .verdict(data.verdict_severity, &data.verdict)
        .check("Verify the shutdown timestamp and clock alignment against the alarm log.");
    if let Some(lead) = data.findings.first() {
        report = report.check(&format!(
            "Check {} against an independent measurement before assigning a cause.",
            lead.tag
        ));
    }
    if !data.unjudged.is_empty() {
        report = report.check(&format!(
            "Review the {} unjudged signals for gaps or an unstable baseline.",
            data.unjudged.len()
        ));
    }

    let shown: Vec<&FindingEvidence> = data.findings.iter().take(MAX_FINDINGS).collect();
    for finding in &shown {
        report = report.finding(Finding {
            severity: finding.severity,
            title: finding.title.clone(),
            facts: finding.facts.clone(),
            meaning: finding.meaning.clone(),
            charts: vec![Chart::Line(evidence_chart(finding, data.trip_time))],
        });
    }

    if !data.timeline.is_empty() || data.trip_time.is_finite() {
        report = report.section(Section {
            title: if data.timeline_title.is_empty() {
                "Sequence of states".to_string()
            } else {
                data.timeline_title.clone()
            },
            blocks: vec![
                Block::Text(trip_sentence(data)),
                Block::Chart(Chart::Timeline(timeline(data))),
            ],
        });
    }

    let mut results_blocks = Vec::new();
    if !data.results_note.is_empty() {
        results_blocks.push(Block::Text(data.results_note.clone()));
    }
    if data.findings.len() > shown.len() {
        let extra = data.findings.len() - shown.len();
        let plural = if extra == 1 { "lead" } else { "leads" };
        results_blocks.push(Block::Text(format!(
            "{extra} more {plural} did not fit the findings list and are in the table below."
        )));
    }
    results_blocks.push(Block::Table(results_table(&data.results)));
    report = report.section(Section {
        title: "All signals ranked".to_string(),
        blocks: results_blocks,
    });

    if !data.groups.is_empty() {
        report = report.section(Section {
            title: "Signals that moved together".to_string(),
            blocks: vec![
                Block::Text(
                    "Signals are grouped when their changes line up in time. A group is one \
                     event seen by several instruments, so it counts as one lead, not several."
                        .to_string(),
                ),
                Block::Table(groups_table(&data.groups)),
            ],
        });
    }

    if !data.method.is_empty() || !data.parameters.is_empty() {
        let mut blocks = Vec::new();
        for sentence in &data.method {
            blocks.push(Block::Text(sentence.clone()));
        }
        if !data.parameters.is_empty() {
            blocks.push(Block::Facts(data.parameters.clone()));
        }
        report = report.section(Section {
            title: "How this was worked out".to_string(),
            blocks,
        });
    }

    if !data.unjudged.is_empty() || !data.caveats.is_empty() {
        let mut blocks = Vec::new();
        if !data.unjudged.is_empty() {
            blocks.push(Block::Text(format!(
                "{} of {} tags could not be judged.",
                data.unjudged.len(),
                data.unjudged.len() + data.results.len()
            )));
            blocks.push(Block::Facts(
                data.unjudged
                    .iter()
                    .map(|u| (u.tag.clone(), u.reason.clone()))
                    .collect(),
            ));
        }
        for caveat in &data.caveats {
            blocks.push(Block::Text(caveat.clone()));
        }
        report = report.section(Section {
            title: "What this tool could not judge".to_string(),
            blocks,
        });
    }

    for (term, meaning) in &data.glossary {
        report = report.glossary(term, meaning);
    }
    report
}

/// Renders and writes the report to `path`.
pub(crate) fn write(data: &TripReport, path: &Path) -> std::io::Result<()> {
    build(data).write(path)
}

/// The one line that says when the machine stopped.
fn trip_sentence(data: &TripReport) -> String {
    if data.trip_time.is_finite() {
        format!(
            "The trip is the vertical line at {}.",
            time_of(data.trip_time)
        )
    } else {
        "No single trip instant was identified, so the states are shown in the order they \
         happened without a trip line."
            .to_string()
    }
}

/// The state timeline with the trip line across it.
fn timeline(data: &TripReport) -> StateTimeline {
    let mut rows: Vec<TimelineRow> = Vec::new();
    for segment in &data.timeline {
        if !segment.start.is_finite() || !segment.end.is_finite() {
            continue;
        }
        let end = segment.end.max(segment.start);
        let span = StateSpan {
            x0: segment.start,
            x1: end,
            state: segment.state.clone(),
            emphasis: segment.severity,
        };
        match rows.iter_mut().find(|r| r.label == segment.row) {
            Some(row) => row.spans.push(span),
            None => rows.push(TimelineRow {
                label: segment.row.clone(),
                spans: vec![span],
            }),
        }
    }
    let mut markers = Vec::new();
    if data.trip_time.is_finite() {
        markers.push(Marker {
            x: data.trip_time,
            label: "Trip".to_string(),
            severity: Severity::Note,
        });
    }
    StateTimeline {
        title: if data.timeline_title.is_empty() {
            "Sequence of states".to_string()
        } else {
            data.timeline_title.clone()
        },
        x_axis: XAxis::Time,
        rows,
        markers,
    }
}

/// The evidence chart of one finding: the signal, its baseline band, the onset
/// marker and the trip marker.
fn evidence_chart(finding: &FindingEvidence, trip_time: f64) -> LineChart {
    let title = if finding.unit.is_empty() {
        finding.tag.clone()
    } else {
        format!("{} ({})", finding.tag, finding.unit)
    };
    let mut bands = Vec::new();
    let mut levels = Vec::new();
    if let Some(band) = &finding.baseline {
        if band.start.is_finite()
            && band.end.is_finite()
            && band.lo.is_finite()
            && band.hi.is_finite()
        {
            let (start, end) = (band.start.min(band.end), band.start.max(band.end));
            let (lo, hi) = (band.lo.min(band.hi), band.lo.max(band.hi));
            bands.push(Band {
                name: "Baseline range".to_string(),
                x: vec![start, end],
                lo: vec![lo, lo + band.slope * (end - start)],
                hi: vec![hi, hi + band.slope * (end - start)],
            });
        }
        if band.median.is_finite() && band.slope == 0.0 {
            levels.push((band.median, "Baseline median".to_string()));
        }
    }
    let mut markers = Vec::new();
    if finding.onset_time.is_finite() {
        markers.push(Marker {
            x: finding.onset_time,
            label: format!("Onset {}", short_time(finding.onset_time)),
            severity: finding.severity,
        });
    }
    if trip_time.is_finite() {
        markers.push(Marker {
            x: trip_time,
            label: format!("Trip {}", short_time(trip_time)),
            severity: Severity::Note,
        });
    }
    LineChart {
        title,
        y_label: finding.unit.clone(),
        x_axis: XAxis::Time,
        series: vec![LineSeries {
            name: finding.tag.clone(),
            x: finding.time.clone(),
            y: finding.value.clone(),
            step: false,
            emphasis: finding.severity,
        }],
        bands,
        markers,
        spans: Vec::new(),
        levels,
    }
}

/// A marker label that fits: the clock time without the date.
fn short_time(unix_seconds: f64) -> String {
    let full = time_of(unix_seconds);
    match full.split_once(' ') {
        Some((_, hhmmss)) => hhmmss.to_string(),
        None => full,
    }
}

/// The full result table. Leads are printed in the order given, which is the
/// rank the analysis side settled on.
fn results_table(results: &[TagResult]) -> Table {
    let headers = [
        "Signal",
        "Left normal at (time)",
        "Before the trip (human duration)",
        "What changed",
        "Follows",
    ]
    .iter()
    .map(|h| (*h).to_string())
    .collect();
    let rows = results
        .iter()
        .map(|r| {
            vec![
                Cell::Text(r.tag.clone()),
                Cell::Text(time_of(r.onset_time)),
                Cell::Text(clock(r.lead_seconds)),
                Cell::Text(r.kind.clone()),
                Cell::Text(r.follows.clone()),
            ]
        })
        .collect();
    Table { headers, rows }
}

fn groups_table(groups: &[TagGroup]) -> Table {
    Table {
        headers: ["Group", "Signals", "Why they belong together"]
            .iter()
            .map(|h| (*h).to_string())
            .collect(),
        rows: groups
            .iter()
            .map(|g| {
                vec![
                    Cell::Text(g.name.clone()),
                    Cell::Text(g.members.join(", ")),
                    Cell::Text(g.note.clone()),
                ]
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> TripReport {
        TripReport {
            input_name: "/data/line3.csv".to_string(),
            period: "2026-06-14 06:00:00 to 2026-06-14 11:59:55".to_string(),
            samples: 4320,
            generated: "2026-06-15 09:00:00".to_string(),
            sha256_12: "a1b2c3d4e5f6".to_string(),
            trip_time: 1_781_433_000.0,
            verdict: "Cooling water flow left its normal range 9 min 05 s before the trip."
                .to_string(),
            verdict_severity: Severity::Warning,
            timeline_title: "Sequence of states".to_string(),
            timeline: vec![
                TimelineSegment {
                    row: "Pump".to_string(),
                    start: 1_781_416_800.0,
                    end: 1_781_433_000.0,
                    state: "Running".to_string(),
                    severity: Severity::Normal,
                },
                TimelineSegment {
                    row: "Pump".to_string(),
                    start: 1_781_433_000.0,
                    end: 1_781_440_000.0,
                    state: "Tripped".to_string(),
                    severity: Severity::Critical,
                },
            ],
            findings: vec![FindingEvidence {
                severity: Severity::Warning,
                title: "Cooling water flow began falling 9 min 05 s before the trip".to_string(),
                facts: vec![("Onset".to_string(), "2026-06-14 10:20:55".to_string())],
                meaning: "Less water reached the cooler before the machine stopped.".to_string(),
                tag: "Cooling_Water_Flow_m3h".to_string(),
                unit: "m3/h".to_string(),
                onset_time: 1_781_432_455.0,
                time: vec![1_781_432_000.0, 1_781_432_455.0, f64::NAN, 1_781_433_000.0],
                value: vec![42.0, 41.0, f64::NAN, 15.0],
                baseline: Some(BaselineBand {
                    start: 1_781_416_800.0,
                    end: 1_781_426_800.0,
                    median: 42.0,
                    lo: 40.0,
                    hi: 44.0,
                    slope: 0.0,
                }),
            }],
            results_note: String::new(),
            results: vec![TagResult {
                tag: "Cooling_Water_Flow_m3h".to_string(),
                onset_time: 1_781_432_455.0,
                lead_seconds: 545.0,
                kind: "level moved".to_string(),
                follows: String::new(),
            }],
            groups: vec![TagGroup {
                name: "Group 1".to_string(),
                members: vec![
                    "Cooling_Water_Flow_m3h".to_string(),
                    "Bearing_Temp_C".to_string(),
                ],
                note: "Temperature followed the flow by 3 min 00 s.".to_string(),
            }],
            method: vec!["The baseline is the hour before the look-back window.".to_string()],
            parameters: vec![("k".to_string(), "0.5".to_string())],
            unjudged: vec![UnjudgedTag {
                tag: "Analyser_O2_pct".to_string(),
                reason: "A 20 min gap leaves too little data.".to_string(),
            }],
            caveats: vec!["Correlation is not causation.".to_string()],
            glossary: vec![("Trip".to_string(), "A safety shutdown.".to_string())],
        }
    }

    #[test]
    fn durations_read_as_words() {
        assert_eq!(clock(545.0), "9 min 5 s");
        assert_eq!(clock(45.0), "45 s");
        assert_eq!(clock(4320.0), "1 h 12 min");
        assert_eq!(clock(-120.0), "2 min after");
        assert_eq!(clock(f64::NAN), "not known");
    }

    #[test]
    fn renders_named_input_without_its_path() {
        let html = build(&sample()).render();
        assert!(html.contains("Trip analysis of line3.csv"));
        assert!(!html.contains("/data/line3.csv"));
        assert!(html.contains("Baseline range"));
        assert!(html.contains("Tripped"));
        assert!(html.contains("A safety shutdown."));
    }

    #[test]
    fn hostile_strings_are_escaped() {
        let mut data = sample();
        data.verdict = "<script>alert(1)</script>".to_string();
        data.findings[0].tag = "A'B\"C".to_string();
        let html = build(&data).render();
        assert!(!html.contains("<script>alert"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("&#39;") || html.contains("&quot;"));
    }

    #[test]
    fn renders_all_supplied_findings() {
        let mut data = sample();
        let base = data.findings[0].clone();
        data.findings = (0..11)
            .map(|i| {
                let mut finding = base.clone();
                finding.tag = format!("Tag_{i}");
                finding
            })
            .collect();
        let html = build(&data).render();
        assert!(html.contains("Tag_7"));
        assert!(html.contains("Tag_8"));
        assert!(html.contains("Tag_10"));
        // All eleven stay in the result table when they are listed there.
        let base_row = data.results[0].clone();
        data.results = (0..11)
            .map(|i| {
                let mut row = base_row.clone();
                row.tag = format!("Row_{i}");
                row
            })
            .collect();
        let html = build(&data).render();
        assert!(html.contains("Row_10"));
    }

    #[test]
    fn gaps_survive_into_the_chart() {
        // The NaN sample stays in the arrays, so the line breaks there.
        let chart = evidence_chart(&sample().findings[0], 1_781_433_000.0);
        assert_eq!(chart.series[0].x.len(), 4);
        assert!(chart.series[0].y[2].is_nan());
    }

    #[test]
    fn empty_report_still_renders() {
        let html = build(&TripReport::default()).render();
        assert!(html.starts_with("<!doctype html>"));
        assert!(html.ends_with("</html>"));
    }
}
