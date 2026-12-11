//! End-to-end checks against the seeded recording and boundary cases.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Exact terminal output of `tripsleuth demo --no-open`.
const DEMO_OUTPUT: &str = "\
lube_oil_pressure went wrong first, 13 min 55 s before the trip; 4 signals left normal before the trip; 12 moved with the shutdown.
13 min 55 s before trip: lube_oil_pressure (level moved)
8 min 52 s before trip: bearing_temperature (level moved); followed lube_oil_pressure by 5 min 3 s
6 min before trip: vibration (noise changed)
3 min before trip: flow_transmitter (froze)
signal_17: restless, cannot be judged
";

/// Ranked signals of the demo, most lead first.
const RANKED: [&str; 4] = [
    "lube_oil_pressure",
    "bearing_temperature",
    "vibration",
    "flow_transmitter",
];

/// Planted onset in seconds before the trip, with its tolerance, for each ranked signal.
const PLANTED: [(f64, f64); 4] = [(840.0, 60.0), (540.0, 60.0), (360.0, 30.0), (180.0, 30.0)];

/// Kind of each ranked signal in the demo.
const KINDS: [&str; 4] = ["level moved", "level moved", "noise changed", "froze"];

static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "tripsleuth-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tripsleuth"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}
fn text(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).unwrap()
}

/// Checks the outer shape of JSON output without a parser: the text starts with
/// `{` and ends with `}`, and braces and brackets balance outside strings.
fn assert_json_object(json: &str) {
    let json = json.trim();
    assert!(
        json.starts_with('{') && json.ends_with('}'),
        "not a JSON object: {json}"
    );
    let mut closers = Vec::new();
    let mut in_string = false;
    let mut escaped = false;
    for c in json.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '{' => closers.push('}'),
            '[' => closers.push(']'),
            '}' | ']' => assert_eq!(closers.pop(), Some(c), "unbalanced {c} in JSON"),
            _ => {}
        }
    }
    assert!(!in_string, "unterminated string in JSON");
    assert!(closers.is_empty(), "unclosed brace or bracket in JSON");
}

/// Returns the value of every `"key": value` pair in order, as raw text: the
/// contents of strings, or the token of numbers, booleans and nulls. The values
/// read here carry no escapes.
fn json_values<'a>(json: &'a str, key: &str) -> Vec<&'a str> {
    let needle = format!("\"{key}\"");
    let mut values = Vec::new();
    let mut rest = json;
    while let Some(at) = rest.find(needle.as_str()) {
        let after_key = rest[at + needle.len()..].trim_start();
        let Some(after_colon) = after_key.strip_prefix(':') else {
            rest = after_key;
            continue;
        };
        let value = after_colon.trim_start();
        if let Some(quoted) = value.strip_prefix('"') {
            let end = quoted.find('"').expect("unterminated JSON string");
            values.push(&quoted[..end]);
            rest = &quoted[end + 1..];
        } else {
            let end = value
                .find(|c: char| c == ',' || c == '}' || c == ']' || c.is_whitespace())
                .unwrap_or(value.len());
            values.push(&value[..end]);
            rest = &value[end..];
        }
    }
    values
}

#[test]
fn demo_recovers_planted_events() {
    let dir = Scratch::new();
    let out = run(&dir.0, &["demo", "--no-open"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out), DEMO_OUTPUT);
    assert!(dir.0.join("tripsleuth-demo.csv").exists());

    let report = fs::read_to_string(dir.0.join("tripsleuth-demo.tripsleuth.html")).unwrap();
    assert!(report.contains("lube_oil_pressure went wrong first, 13 min 55 s before the trip"));
    let headings = [
        "lube_oil_pressure: level moved, first to leave normal",
        "bearing_temperature: level moved, following lube_oil_pressure",
        "vibration: noise changed",
        "flow_transmitter: froze",
    ]
    .map(|heading| {
        report
            .find(heading)
            .unwrap_or_else(|| panic!("report lacks finding heading {heading}"))
    });
    assert!(
        headings.windows(2).all(|w| w[0] < w[1]),
        "findings out of ranked order: {headings:?}"
    );
    let bearing_finding = &report[headings[1]..headings[2]];
    assert!(bearing_finding.contains("It started 5 min 3 s after lube_oil_pressure"));
    assert!(!bearing_finding.contains("Follows"));
    assert!(report.contains("vibration kept its level but became"));
    assert!(bearing_finding.contains("correlation 0.999"));
    for header in [
        "Signal",
        "Left normal at (time)",
        "Before the trip (human duration)",
        "What changed",
        "Follows",
    ] {
        assert!(report.contains(header));
    }
    assert!(
        report.contains("flow_transmitter stopped changing 3 min before the shutdown and held 100")
    );

    let json_run = run(&dir.0, &["tripsleuth-demo.csv", "--json"]);
    assert_eq!(json_run.status.code(), Some(1));
    let json = text(&json_run);
    assert_json_object(&json);
    assert_eq!(json_values(&json, "signal"), RANKED);
    assert_eq!(json_values(&json, "kind"), KINDS);
    let seconds = json_values(&json, "seconds_before_trip");
    assert_eq!(seconds.len(), RANKED.len());
    for (found, (planted, tolerance)) in seconds.iter().zip(PLANTED) {
        let found: f64 = found.parse().unwrap();
        assert!((found - planted).abs() <= tolerance, "{found} vs {planted}");
    }

    let explicit = run(
        &dir.0,
        &[
            "tripsleuth-demo.csv",
            "--trip",
            "2026-01-01 01:40:00",
            "--json",
        ],
    );
    assert_eq!(explicit.status.code(), Some(1));
    let declared = json_values(&text(&explicit), "seconds_before_trip")[0]
        .parse::<f64>()
        .unwrap();
    let automatic = seconds[0].parse::<f64>().unwrap();
    assert!((automatic - declared).abs() <= 2.0);
}

#[test]
fn no_departure_and_short_baseline_have_correct_exit_codes() {
    let dir = Scratch::new();
    let mut data = String::from("time,signal\n");
    for i in 0..500 {
        data.push_str(&format!("{i},{}\n", i % 2));
    }
    fs::write(dir.0.join("quiet.csv"), &data).unwrap();
    let quiet = run(&dir.0, &["quiet.csv", "--trip", "400", "--no-open"]);
    assert_eq!(quiet.status.code(), Some(0));
    assert!(text(&quiet).contains("no departure from normal found"));
    let short = run(&dir.0, &["quiet.csv", "--trip", "100", "--no-open"]);
    assert_eq!(short.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&short.stderr).contains("200"));
}

#[test]
fn json_export_ignore_and_guided_mode() {
    use std::io::Write;
    use std::process::Stdio;
    let dir = Scratch::new();
    let generated = run(&dir.0, &["demo", "--no-open"]);
    assert_eq!(generated.status.code(), Some(1));
    let args = [
        "tripsleuth-demo.csv",
        "--trip",
        "2026-01-01 01:40:00",
        "--json",
    ];
    let one = run(&dir.0, &args);
    let two = run(&dir.0, &args);
    assert_eq!(one.status.code(), Some(1));
    assert_eq!(one.stdout, two.stdout);
    let json = text(&one);
    assert_json_object(&json);
    assert_eq!(json_values(&json, "signal"), RANKED);
    let exported = run(
        &dir.0,
        &[
            "tripsleuth-demo.csv",
            "--trip",
            "2026-01-01 01:40:00",
            "--export",
            "ranked.csv",
            "--json",
        ],
    );
    assert_eq!(exported.status.code(), Some(1));
    let csv = fs::read_to_string(dir.0.join("ranked.csv")).unwrap();
    assert!(csv.contains("lube_oil_pressure") && csv.contains("bearing_temperature"));
    for pattern in ["*VIBRATI?N", "VIBRATION"] {
        let filtered = run(
            &dir.0,
            &[
                "tripsleuth-demo.csv",
                "--trip",
                "2026-01-01 01:40:00",
                "--ignore",
                pattern,
                "--json",
            ],
        );
        assert_eq!(filtered.status.code(), Some(1));
        let json = text(&filtered);
        assert_json_object(&json);
        assert_eq!(
            json_values(&json, "signal"),
            [
                "lube_oil_pressure",
                "bearing_temperature",
                "flow_transmitter"
            ]
        );
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_tripsleuth"))
        .current_dir(&dir.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"demo\n").unwrap();
    let guided = child.wait_with_output().unwrap();
    assert_eq!(guided.status.code(), Some(1));
    assert!(text(&guided).contains("lube_oil_pressure went wrong first"));
}

#[test]
fn version_and_invalid_option() {
    let dir = Scratch::new();
    let version = run(&dir.0, &["--version"]);
    assert_eq!(version.status.code(), Some(0));
    assert!(text(&version).contains("Yunus Emre Vurgun & Fable 5.2"));
    assert_eq!(run(&dir.0, &["--not-an-option"]).status.code(), Some(2));
}

#[test]
fn filter_precedence_and_protect_the_source() {
    let dir = Scratch::new();
    let out = run(
        &dir.0,
        &[
            "demo",
            "--include",
            "*pressure",
            "--include",
            "signal_*",
            "--ignore",
            "signal_17",
            "--trip",
            "2026-01-01 01:40:00",
            "--json",
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(json_values(&text(&out), "signal"), ["lube_oil_pressure"]);
    assert!(!text(&out).contains("signal_17"));
    let file = "tripsleuth-demo.csv";
    let path = dir.0.join(file);
    let original = fs::read(&path).unwrap();
    assert_eq!(
        run(&dir.0, &[file, "--export", file]).status.code(),
        Some(2)
    );
    assert_eq!(original, fs::read(&path).unwrap());
    fs::write(&path, "edited").unwrap();
    assert_eq!(run(&dir.0, &["demo"]).status.code(), Some(2));
    assert_eq!(fs::read(path).unwrap(), b"edited");
}
