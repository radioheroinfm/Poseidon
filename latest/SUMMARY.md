# Poseidon CI Report

- **Generated:** 2026-12-23T22:56:37.345Z
- **Commit:** `ec8d7b3ce03248cddb1d923128a6e7a70d827483`
- **Ref:** `main`
- **Run:** #85 (id: `51457410101`)
- **Overall:** RED (one or more required steps failed)


## PASS — `macos-latest`

<details><summary>Environment</summary>

```text
label: macos-latest
timestamp: 2026-12-23T22:51:42.175Z
platform: darwin (25.6.0)
arch: arm64
node: v22.24.0
npm: 10.9.9
rustc: rustc 1.100.1 (20ddd0171 2026-11-25)
cargo: cargo 1.100.1 (3acc79c0c 2026-11-05)
git_sha: ec8d7b3ce03248cddb1d923128a6e7a70d827483
git_ref: main
run_number: 85
run_id: 51457410101
@tauri-apps/api: 2.12.5
@tauri-apps/cli: 2.12.6
typescript: 5.9.3
```
</details>

| Step | Status | Exit | Duration | Log |
|---|---|---:|---:|---|
| `npm-ci` | PASS | 0 | 1.56s | `macos-latest/npm-ci.log.txt` |
| `ci-scripts-test` | PASS | 0 | 0.85s | `macos-latest/ci-scripts-test.log.txt` |
| `tsc` | PASS | 0 | 1.46s | `macos-latest/tsc.log.txt` |
| `bridge-test` | PASS | 0 | 2.91s | `macos-latest/bridge-test.log.txt` |
| `tauri-build` | PASS | 0 | 68.89s | `macos-latest/tauri-build.log.txt` |

## PASS — `ubuntu-latest`

<details><summary>Environment</summary>

```text
label: ubuntu-latest
timestamp: 2026-12-23T22:52:39.248Z
platform: linux (7.0.0-1021-aws)
arch: x64
node: v22.24.0
npm: 10.9.9
rustc: rustc 1.100.1 (20ddd0171 2026-11-25)
cargo: cargo 1.100.1 (3acc79c0c 2026-11-05)
git_sha: ec8d7b3ce03248cddb1d923128a6e7a70d827483
git_ref: main
run_number: 85
run_id: 51457410101
@tauri-apps/api: 2.12.5
@tauri-apps/cli: 2.12.6
typescript: 5.9.3
```
</details>

| Step | Status | Exit | Duration | Log |
|---|---|---:|---:|---|
| `npm-ci` | PASS | 0 | 2.23s | `ubuntu-latest/npm-ci.log.txt` |
| `ci-scripts-test` | PASS | 0 | 0.42s | `ubuntu-latest/ci-scripts-test.log.txt` |
| `tsc` | PASS | 0 | 0.71s | `ubuntu-latest/tsc.log.txt` |
| `bridge-test` | PASS | 0 | 2.82s | `ubuntu-latest/bridge-test.log.txt` |
| `tauri-build` | PASS | 0 | 90.59s | `ubuntu-latest/tauri-build.log.txt` |

## FAIL — `windows-latest`

<details><summary>Environment</summary>

```text
label: windows-latest
timestamp: 2026-12-23T22:52:00.562Z
platform: win32 (10.0.26100)
arch: x64
node: v22.24.0
npm: 10.9.9
rustc: rustc 1.100.1 (20ddd0171 2026-11-25)
cargo: cargo 1.100.1 (3acc79c0c 2026-11-05)
git_sha: ec8d7b3ce03248cddb1d923128a6e7a70d827483
git_ref: main
run_number: 85
run_id: 51457410101
@tauri-apps/api: 2.12.5
@tauri-apps/cli: 2.12.6
typescript: 5.9.3
```
</details>

| Step | Status | Exit | Duration | Log |
|---|---|---:|---:|---|
| `npm-ci` | PASS | 0 | 4.18s | `windows-latest/npm-ci.log.txt` |
| `ci-scripts-test` | FAIL | 1 | 1.71s | `windows-latest/ci-scripts-test.log.txt` |
| `tsc` | PASS | 0 | 1.32s | `windows-latest/tsc.log.txt` |
| `bridge-test` | PASS | 0 | 3.08s | `windows-latest/bridge-test.log.txt` |
| `tauri-build` | PASS | 0 | 25.06s | `windows-latest/tauri-build.log.txt` |

### Failure: `windows-latest` / `ci-scripts-test` (exit 1)

```text
... (20 earlier lines in full log) ...
duration_ms: 0.2406
  type: 'test'
  ...
# Subtest: ci-run-step, ci-env, and ci-collect-summary work end-to-end
not ok 3 - ci-run-step, ci-env, and ci-collect-summary work end-to-end
  ---
  duration_ms: 1186.1434
  type: 'test'
  location: 'D:\\a\\Poseidon\\Poseidon\\scripts\\test-ci-scripts.mjs:53:1'
  failureType: 'testCodeFailure'
  error: |-
    Expected values to be strictly equal:
    
    1 !== 0
    
  code: 'ERR_ASSERTION'
  name: 'AssertionError'
  expected: 0
  actual: 1
  operator: 'strictEqual'
  stack: |-
    TestContext.<anonymous> (file:///D:/a/Poseidon/Poseidon/scripts/test-ci-scripts.mjs:70:12)
    Test.runInAsyncScope (node:async_hooks:214:14)
    Test.run (node:internal/test_runner/test:1047:25)
    Test.processPendingSubtests (node:internal/test_runner/test:744:18)
    Test.postRun (node:internal/test_runner/test:1173:19)
    Test.run (node:internal/test_runner/test:1101:12)
    async Test.processPendingSubtests (node:internal/test_runner/test:744:7)
  ...
# Subtest: buildSummary marks overallOk false on required failure and includes tail
ok 4 - buildSummary marks overallOk false on required failure and includes tail
  ---
  duration_ms: 20.0805
  type: 'test'
  ...
1..4
# tests 4
# suites 0
# pass 3
# fail 1
# cancelled 0
# skipped 0
# todo 0
# duration_ms 1333.1135
```

