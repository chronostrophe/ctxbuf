# pytest replay on the pandas 2.3.3 test suite

A 9,275,186-byte run had 76 distinct `FAILED ` lines. The pytest parser retained **76/76**, while `tee-filter` printed **34/76**. The 120-line preview filled up after 86 context lines and 34 summary lines. All ten captures preserved the original bytes and exit code 1. A reader who needs all the failing test names can retrieve them from the saved log.

## What reserving summary rows changes

Count a failure ID as visible if its full, distinct `FAILED ` line appears in
the preview. On this log each ID had one distinct summary line. Reserving
space for pytest's `FAILED ` and `ERROR ` rows before filling the remaining
slots with context changed the result as follows.

| CLI preview | Visible failure IDs | Bytes including footer |
| --- | ---: | ---: |
| First 120 matches | 34/76 | 12,286 |
| Reserve summary rows within 120 matches | 76/76 | 17,006 |

This costs 4,720 bytes of extra preview output and drops some traceback
context. More than 120 summary rows would still exceed the limit. A second
replay at `4988c25c64e235c1942cfccb6aa365267879fc8c` reproduced both counts
and sizes with the same input. The timing results below cover the original
baseline only.

## Workload

- ctxbuf 0.3.1 at `deeed29420c854e9e7868a2c13e024eb6b38e9f2`, Rust 1.95.0, `cargo build --release --locked --offline` with default features.
- Debian 12 x86_64 under WSL2 on an Intel Core i9-14900KF (24 cores / 32 threads, 32 GiB host RAM). Measurement container limited to four CPUs and 4 GiB. Separate offline test generator with three CPUs and 3 GiB.
- Python 3.12.16, pytest 8.4.2, pandas 2.3.3, NumPy 2.3.4, Hypothesis 6.141.1, python-dateutil 4.0.0, pytz and tzdata 2026.6. Actual pytest exit 1, 48,878 passed, 76 failed, 2,396 skipped, 2,265 deselected, 175 xfailed and 71 xpassed. The failures were 75 AttributeErrors and one AssertionError. This measures log handling and makes no attribution to pandas.
- 53,524 lines, SHA-256 `6ecef09b059b7ce49768d0c3bcb180783e7770ef0f87939e57a95dbe457c83dc`. Timing, paths and test order can change the digest on a new run.

```sh
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 TZ=UTC PYTHONHASHSEED=0
python -m pytest -vv --color=no --tb=short -m "not network and not slow" \
  --pyargs pandas.tests.groupby pandas.tests.series pandas.tests.frame >pytest.log 2>&1
# Replay the observed exit status of this run. Adjust it for other inputs.
export CTXBUF_HOME="$(mktemp -d)" NO_COLOR=1
ctxbuf bench --json
ctxbuf capture -- sh -c 'cat pytest.log; exit 1'
# Set RUN to the ID printed by capture.
ctxbuf search --run "$RUN" test_shift_bfill_ffill_tz --json
ctxbuf show "$RUN" --json
ctxbuf index pytest.log
ctxbuf search test_shift_bfill_ffill_tz --json
ctxbuf tee-filter -- sh -c 'cat pytest.log; exit 1'
```

## Latency and recall

Median wall time in ms including process startup. Each of five trials used an empty state directory, then repeated capture and index in that directory. Search medians use five first queries and 25 repeats (five per fresh store). The OS page cache remained warm. These are application-level first-use timings. Replacing an existing index was slower than building it for the first time.

| Operation | Fresh / first | Repeat |
| --- | ---: | ---: |
| Capture, including replay | 44.587 | 44.754 |
| Index (4,461 chunks) | 84.537 | 214.292 |
| Literal search in run | 1.521 | 1.272 |
| FTS5 file search | 2.020 | 1.710 |

The file query reported 14 matches and displayed 6. `show --json` counted 77 distinct diagnostics and previewed 6. These are bounded CLI results. The recall metric compares exact distinct pytest summary lines to the library diagnostic messages and tee output, excluding the wordy tracebacks.

- CLI tee including execution, redaction and indexing took 324.974 ms and emitted 12,286 bytes including its footer. The footer reports 12,154 bytes before the footer itself. Direct `mask_command_output_with_exit("pytest", raw, "pytest.log", Some(1))` took 3.016 ms and emitted 12,268 bytes with the shorter fixed path. `parse_log_text(raw, Some(1))` took 1.965 ms. Both measurements use ten iterations after one warmup.
- Separate whole-buffer zstd level 3 took 3.308 ms and produced 255,108 bytes (ten measured calls after one warmup, decompression verified). This is a compression reference, independent of the CLI's storage format.
- The complete failure log had `unparsed_failure=false`. As an explicit control, replaying only the first 100 lines (16,931 bytes) with exit 1 produced `unparsed_failure=true` and eight parser tail lines. The tee flagged the failure and showed 25 tail lines.
- The bundled `bench --json` six-case masking check reported 31,348 to 5,477 bytes, 100% failure recall and 1,183 µs. Its per-case check differs from counting every failure ID here. BytesDiv4 estimates tokens from byte counts. It does not run a provider's BPE tokenizer.
