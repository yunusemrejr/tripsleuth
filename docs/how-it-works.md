# How tripsleuth works

Credit: Yunus Emre Vurgun & Fable 5.2. Licence: MIT.

Part 1 explains the idea without technical background. Part 2 gives the method and its settings. Part 3 gives limits and sources.

---

## Part 1. The idea in plain words

### What is being compared

A historian is a plant's archive of measurements. Each measurement, or signal, has a name and a series of values with times. When the safety system stops a machine, many signals move together. The measurement that started changing earlier can be difficult to find among them.

tripsleuth learns what each signal looked like in an earlier normal period, then looks for the first sustained departure. It orders those departures and sets aside changes close to the shutdown. A signal can shift its level, change how much it fluctuates, or stop changing at all.

A line that was already drifting steadily may be normal for that recording. The tool estimates that trend before looking for an additional change. If a signal is already unsettled within the normal period, the tool says it cannot judge it.

The report shows a timeline and charts for inspection. Some later signals are linked to earlier ones when their shapes are similar after shifting them in time. A link or an early departure is a lead, not a diagnosis. Check the times and trends against the original recording, alarms and equipment records.

### Words used here

| Word | Meaning |
| --- | --- |
| trip | the shutdown time |
| baseline | the earlier period used to learn normal behaviour |
| onset | the estimated time a signal left normal |
| median | the middle value after sorting |
| MAD | median absolute deviation: the median distance from the median |
| scale | the fitted size of normal variation |
| lag | a shift in samples between two signals when comparing their shapes |

---

## Part 2. The exact method

### 1. Trip time

If no trip time is supplied, the tool looks for the time when the most signals make a large step together. This can mistake another simultaneous event for the shutdown, so an event record is preferable when available.

For each signal, find its largest absolute difference between adjacent finite samples. Estimate its scale from the first 200 samples; signals with no positive scale do not vote. Group the selected steps in a window no wider than five median timestamp intervals. The window with the most steps wins; ties go to the larger sum of step magnitudes divided by the signals' scales. The trip is the middle step in that window, taking the earlier middle if the count is even. A supplied trip time selects the first sample at or after that time and must lie inside the recording.

### 2. Baseline, scale and trend

The baseline describes what was normal before the investigation window. A typical value and a measure of spread let the same detectors work on signals in different units. A steady earlier drift is removed so it need not be mistaken for a new departure.

By default the baseline ends at three fifths of the trip's sample index; `--baseline` instead specifies a duration from the start. It must contain at least 200 sample positions, end no later than the trip, and have at least 200 finite readings for a signal to be judged.

The trend is a Theil-Sen slope: the median of pairwise slopes among up to 512 evenly selected finite baseline readings. Fit the baseline after subtracting this line. If the line's total change across the baseline is no more than one fitted scale, discard the slope and fit the original readings instead. This avoids extrapolating a trend smaller than the normal spread.

The fit records the median and MAD of finite values, and the same quantities for consecutive finite differences; it does not form differences across gaps. Its scale is the largest of `1.4826 × MAD`, `1.253 × mean absolute deviation from the mean`, and half the estimated quantisation step. The step is the smallest gap between distinct sorted values only if at least 90% of distinct gaps are whole multiples of it within relative tolerance `0.000001`; otherwise the step is zero. The floor accommodates quantised readings. A zero scale means the baseline is constant.

### 3. Detect departures

Three detectors look for a level movement, a change in noise, and a reading that has frozen. They run from the end of the baseline to two median sample intervals after the trip, when data extends that far. The earliest detected onset is used, subject to the level-versus-noise check below.

**Level.** A cumulative sum, or CUSUM, accumulates deviations from normal in both directions. Small fluctuations cancel rather than immediately becoming a finding. Each detrended sample is converted to a deviation from the baseline median in units of baseline scale. The positive and negative sums use slack `0.5` and threshold `8`. The onset is the sample at which the triggering sum last reset to zero (or the first search sample if it never reset). Missing samples advance the index without resetting the sum. If the largest single detrended step between onset and crossing is at least half the total change across that interval, onset is refined to that step. For a zero-scale baseline, the first differing finite value is a level change instead.

**Noise.** A rolling measure compares recent spread with the baseline spread. The window is 30 finite consecutive samples; it uses the same scale formula as the baseline. A scale ratio above `3` or below `1/3` must persist in the same direction for 10 successive windows. Onset is the endpoint of the first qualifying window; a missing sample clears the window and run.

**Freeze.** A transmitter can repeat the same value even as the underlying process moves. The detector compares the length of a run of exactly equal readings with the longest run in the baseline. It triggers when the run is strictly longer than the greater of 20 samples and five times that baseline maximum, and places onset at the start of the run. Missing values break runs. An unchanged constant baseline is not judged as frozen.

### 4. Level or increased noise

A noisy signal can trip the level detector even when its middle has not moved. When both detectors fire and noise increased, the tool checks whether the level shift is large relative to that new noise.

The check takes the detrended values from the level onset through at most 120 subsequent samples, bounded by the search end. With at least 10 finite values, it takes the sorted middle value and the sorted middle absolute deviation, multiplying that deviation by `1.4826`. The estimated standard error of the median is `1.2533 × spread / sqrt(count)`. If the absolute shift from the baseline median is less than four standard errors or less than one baseline scale, the finding becomes noise, with the earlier of the level and noise onsets. With fewer than 10 finite values this confirmation is not applied. An earlier noise or freeze onset can still take precedence.

### Still away just before the trip

With thousands of signals, plain noise crosses any threshold somewhere by chance. A fault that leads to a shutdown does not come and go: it is still there when the plant stops. So a level change is kept only if the level is still away at the end: over the last 120 finite samples before the trip (fewer if fewer exist), the median must differ from the baseline median by at least one baseline scale and by at least six standard errors of that median (6 x 1.2533 x scale / sqrt(n)). A noise change is kept only if the rolling noise ratio is still above 3 or below one third over the last 30 samples before the trip. The split-baseline guard applies the same test before it calls a signal restless. A test file of 5,000 noise signals with two planted ramps ranks exactly the two ramps; without this rule it ranked 391 signals.

The price: a disturbance that came and went before the trip is not listed.

### 5. Split-baseline guard

A baseline that already produces a departure is a poor reference. The guard fits the first half of the baseline, including its trend, and runs the detectors over the second half. If any fires, the signal is marked restless and excluded from ranking. A constant first half uses the constant-change detector. This is a check against instability, not proof that the rest of the baseline was healthy.

### 6. Rank and count

Signals that leave normal early are listed in time order. Changes at the shutdown are counted separately because they are likely to include the effects of stopping.

The implementation sorts by onset sample, stably preserving input order for ties. An onset at or after one median timestamp interval before the trip, through the search end at two intervals after it, is counted as moved with the shutdown. A constant signal that never changes is unjudged. Signals with fewer than 200 finite baseline values or a triggered baseline guard are also unjudged.

### 7. Followers and groups

Two measurements may have similar shapes after one is shifted in time. The tool links a later onset to an earlier one when the match is strong enough, and joins linked signals into groups. Similarity does not establish a physical connection.

For every ranked pair with strictly different onset times, use the raw values from the earliest ranked onset through the trip. Search positive and negative lags up to the pair's onset gap in samples plus 60, capped at 1,800 samples and at one less than the comparison window length. For each lag calculate absolute Pearson correlation over finite pairs; at least three pairs and nonzero variance in both signals are needed. The highest correlation wins; a tie prefers the smaller absolute lag. A correlation of at least `0.8` links the pair. Each later signal names its highest-correlating earlier signal; groups are the connected components of all qualifying links, so links can join a group indirectly. The printed follower delay is the difference between onset times, not the lag that maximised correlation.

### Output

The terminal and HTML report show the verdict and ranked signals; the report also gives a timeline, individual evidence charts up to `--top`, unjudged signals and parameters. `--export` writes the ranked onset table. `--json` prints machine-readable results. Exit code `0` means no ranked departure, `1` means at least one, and `2` means an error.

---

## Part 3. Limits and sources

- Only recorded measurements can appear. An unrecorded problem or a signal already abnormal in the baseline can be missed.
- A short, disturbed or unrepresentative baseline can shift the fitted normal, trigger the guard, or conceal an existing problem.
- A wrong trip time changes the search and the consequence boundary. The automatic estimate may choose another simultaneous event.
- Very slow drift inside the noise can be missed or absorbed into the fitted trend. Coarse sampling and gaps limit onset accuracy.
- Correlation can link unrelated ramps; neither a link nor the first departure proves a cause.
- Different source clocks can reverse the apparent order. Check and align them first; [clockmend](https://github.com/yunusemrejr/clockmend) can compare recordings on different clocks.
- The quantisation step is estimated from observed values and can be wrong.
- The method has not yet been tried on real plant data. Inspect the trends and corroborate the result.

### Published methods used

- Page, E. S. (1954). Continuous inspection schemes. *Biometrika* 41, 100–115.
- Theil, H. (1950). A rank-invariant method of linear and polynomial regression analysis. *Proceedings of the Koninklijke Nederlandse Akademie van Wetenschappen* 53.
- Sen, P. K. (1968). Estimates of the regression coefficient based on Kendall's tau. *Journal of the American Statistical Association* 63.
