# Performance

- Correctness first, then measure, then optimise. No optimisation without a benchmark that shows the problem and the gain.
- Targets come from the performance budget in `docs/` (for example: build within 5 minutes, full speed at native resolution on the reference hardware). Do not invent budgets.
- Benchmarks follow the documented protocol: fixed inputs, warm-up, repeated runs, recorded environment and commit; report the spread, not one number.
- Do not trade away safety, clarity or portability for an unmeasured speed-up.
- Avoid blocking the UI thread; stream large files instead of loading them whole (for example disc hashing).
- A performance regression above the documented threshold blocks integration.
- Record measurements with the commit; a claim without a measurement is a hypothesis.
