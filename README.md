# tripsleuth

After a machine or a whole plant shuts itself down, tripsleuth reads the recorded measurements and shows which ones started to behave oddly first.

In technical terms: a starting point for the root cause analysis of a plant trip (emergency shutdown), from a historian CSV export. It ranks the tags by when they left their normal behaviour, including slow departures minutes before the first-out alarm.

## The problem, explained simply

When the power goes out in a house, every room goes dark in the same instant, and a dark room cannot tell you which fuse blew. A plant shutdown (engineers call it a trip) is like that. One thing goes wrong, the safety system stops everything, and within seconds hundreds of measurements have moved and dozens of alarms are on the screen. The cause is hidden among its own consequences. People then spend hours, sometimes a night shift, scrolling through trends to find the one signal that left its normal behaviour before all the others. tripsleuth does that search in seconds: it learns what normal looked like for every signal before the event, finds the moment each one departed from it, and lists them in the order they went wrong, with the evidence for each.

## What you get

![The tripsleuth report for the demo file](docs/report.png)

An HTML report puts the earliest departure and the number of changes at the top. A timeline puts departures in order; individual charts show the measurement, its normal band and the trip. The report also lists signals it could not judge. These are leads to investigate, not a diagnosis.

## Try it in one minute

| System | How |
| --- | --- |
| Windows | Download the `.exe` from the [Releases page](https://github.com/yunusemrejr/tripsleuth/releases/latest) and double-click it. |
| macOS and Linux | `curl -fsSL https://raw.githubusercontent.com/yunusemrejr/tripsleuth/main/install.sh \| sh` |
| Windows, from a terminal | `irm https://raw.githubusercontent.com/yunusemrejr/tripsleuth/main/install.ps1 \| iex` |

Then run `tripsleuth demo`, or type `demo` in the program window. It writes a synthetic compressor recording and opens the report. Pressure leaves normal first, followed by bearing temperature; vibration becomes noisy and a flow transmitter freezes. Twelve signals move with the shutdown, one signal is too restless to judge, and a healthy drifting signal should not be flagged.

Pressure leaves normal 13 min 55 s before the trip. Bearing temperature follows 5 min 3 s later, at 8 min 52 s before the trip; vibration changes 6 min before it and the transmitter freezes 3 min before it.

The terminal prints:

```text
lube_oil_pressure went wrong first, 13 min 55 s before the trip; 4 signals left normal before the trip; 12 moved with the shutdown.
13 min 55 s before trip: lube_oil_pressure (level moved)
8 min 52 s before trip: bearing_temperature (level moved); followed lube_oil_pressure by 5 min 3 s
6 min before trip: vibration (noise changed)
3 min before trip: flow_transmitter (froze)
signal_17: restless, cannot be judged
Report: tripsleuth-demo.tripsleuth.html
```

The binaries are not code-signed. Windows SmartScreen may show "More info > Run anyway"; on macOS a browser download may need `xattr -d com.apple.quarantine <file>`.

## Use it on your own data

Export a recording around the shutdown from the historian, the plant's measurement archive, as CSV or TSV. Include time and numeric measurements, with enough normal running before the trip. A wide file has one column per signal:

```csv
time,pressure,temperature
2026-01-01 01:00:00,5.1,40.2
2026-01-01 01:00:01,5.0,40.3
```

A long file with time, tag and value columns is also accepted. Run:

```sh
tripsleuth recording.csv --trip "2026-01-01 01:40:00"
```

Leave out `--trip` to estimate the shutdown time. The report is written next to the input as `recording.tripsleuth.html` and normally opens in the browser. Run without arguments for a file prompt.

| Option | What it does |
| --- | --- |
| `--trip TIME` | Set the trip time instead of estimating it. |
| `--baseline 30m` | Use the first 30 minutes as the normal period. The default uses the first 60% of the samples before the trip. |
| `--ignore PATTERN` | Exclude matching names; repeat for more patterns. Matching ignores case; plain text matches a substring, while `*` and `?` match a whole name. |
| `--top N` | Limit the findings with charts; the default is 12. |
| `--json` | Print machine-readable results. |
| `--export onsets.csv` | Write the ranked onset table as CSV. |
| `--out report.html` | Choose the report path. |
| `--no-open` | Do not open the report automatically. |

The exit code is 0 when no departure was ranked, 1 when at least one was ranked, and 2 when the program could not run. At least 200 finite baseline samples per signal are needed to judge it.

## How to read the result

- **Verdict:** The first ranked measurement is the one that left its earlier normal behaviour first. The counts distinguish early departures from signals that moved with the shutdown.
- **Timeline and table:** These put the ranked measurements in onset order. Compare their times with the trip and with one another. The table gives each signal's departure time, how long before the trip that was, what changed, and which earlier signal it follows.
- **Finding and chart:** Each chart shows the recorded values, a fitted normal band and markers for the departure and trip. The band follows a baseline trend when one was fitted.
- **Level moved:** The measurement shifted away from its normal level. This can be a jump or a sustained movement.
- **Noise changed:** The size of the fluctuations changed. A noisier measurement is not necessarily a changed process; the instrument or its connection may be involved.
- **Froze:** The same reading repeated much longer than it did in the normal period. Check the transmitter and the data path as well as the process.
- **Followed another signal:** The two shapes correlated when shifted in time, and the named signal departed earlier. The printed gap is the difference between their departure times, not proof that one made the other move.
- **Moved with the shutdown:** The onset was near the trip, so it is counted with the shutdown rather than ranked as an early departure.
- **Restless, cannot be judged:** The signal triggered a detector within its own normal period. It is excluded from the ranking because its baseline was not steady enough for this test.
- **Unjudged and parameters:** The report lists measurements that could not be judged and records settings including whether the trip was supplied or estimated.

Start with the earliest trends and check the original recording, alarms, operator notes and equipment records. A measurement that went wrong first is not necessarily the reason the plant stopped.

## How it works

1. Unless you give a trip time, tripsleuth looks for the time when many signals made their largest step together.
2. It takes an early period as normal and learns each signal's typical value and spread.
3. If a steady trend is large enough, it removes that trend before checking for departures.
4. Three detectors look for a level movement, a change in noise and a frozen reading.
5. A check within the normal period sets aside signals that were already too restless to judge.
6. The remaining departures are ordered by onset; those close to the shutdown are counted separately.
7. Similar earlier and later shapes can be linked as possible followers, but similarity does not establish why either moved.

The rules and their limits are in [docs/how-it-works.md](docs/how-it-works.md).

## What it cannot do

- A reason for the shutdown may not be recorded in the file at all. The earliest recorded departure is only a place to start.
- Two ramps can correlate even when they are unrelated. A follower link is not proof of a physical relationship.
- A short or disturbed normal period can make the fitted normal wrong or cause a signal to be excluded as restless.
- A wrong trip time, supplied or estimated, changes the baseline and which changes count as consequences. Check it against the event record.
- Very slow drift inside the noise can be missed, or treated as part of the normal trend.
- A disturbance that came and went before the trip is not listed: a change counts only if it is still there just before the shutdown.
- Clocks from different sources can disagree, making the order wrong. [clockmend](https://github.com/yunusemrejr/clockmend) can put two recordings on one clock.
- Missing samples, coarse sampling and an instrument that was already faulty can hide or shift an onset. Inspect the original trends.

## Can I trust it?

- Analysis runs offline and sends nothing anywhere. It reads the supplied file and writes local output; it does not write to plant equipment.
- The same input and settings give the same analysis.
- Release files carry SHA-256 checksums and build provenance.
- The code is small enough to read: the Rust application is in `src/`, the C detectors are in `core/`, and the C++ learning code is in `ml/`.
- Tests include a synthetic demo with planted departures and memory-safety checks of the C and C++ code.
- Not yet tested on real plant data. A planted answer cannot cover every instrument or process; reports of wrong or missed results are welcome as issues, preferably with a small shareable example.

## Other tools that are close

- **First-out annunciators and first-out alarm logic** in control and safety systems tell which trip input fired first, among hard-wired trip inputs at the moment of the trip; they do not find a slow departure minutes earlier.
- **[ruptures](https://github.com/deepcharles/ruptures)** is a Python library for offline change-point detection, one signal at a time; you write the program around it.
- **[PlotJuggler](https://github.com/facontidavide/PlotJuggler)** is a time-series viewer; you still search the trends by eye.

## Build from source

You need Rust 1.82 or newer and a C and a C++ compiler.

```sh
git clone https://github.com/yunusemrejr/tripsleuth
cd tripsleuth
cargo build --release
```

## The family

- [stepdrift](https://github.com/yunusemrejr/stepdrift): finds the step of a machine cycle that is getting slower.
- [swingtune](https://github.com/yunusemrejr/swingtune): recommends how much detail a data archive can leave out for each signal.
- [fit2st](https://github.com/yunusemrejr/fit2st): learns a formula from past data and writes it as controller code.
- [cyclejitter](https://github.com/yunusemrejr/cyclejitter): checks from a network recording whether devices talk on time.
- [stopsift](https://github.com/yunusemrejr/stopsift): counts running time, cycles and short stops from one signal.
- [taggrammar](https://github.com/yunusemrejr/taggrammar): finds misspelt signal names and matches old names to new ones.
- [trialscout](https://github.com/yunusemrejr/trialscout): suggests the next machine settings to try.
- [tagtwins](https://github.com/yunusemrejr/tagtwins): finds differently named signals that show the same sensor.
- [clockmend](https://github.com/yunusemrejr/clockmend): puts two recordings with disagreeing clocks on one clock.

All ten share one small library, [plantbench](https://github.com/yunusemrejr/plantbench): the file reader, the numerics and the report pages.

## Licence and credits

MIT. Do what you want with it. Made by Yunus Emre Vurgun & Fable 5.2.
