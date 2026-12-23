# Poseidon CI Reports (`ci-reports`)

Automated redacted CI summaries and per-step logs pushed from `.github/workflows/ci.yml`.
Pull or clone this branch to inspect exact build/test errors across Ubuntu, macOS, and Windows:

```bash
git fetch origin ci-reports
git show origin/ci-reports:latest/SUMMARY.md
```
