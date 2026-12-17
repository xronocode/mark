# CI and hosted macOS runner shortage

Pull-request checks run on GitHub-hosted runners. macOS runners are scarce at
times: a job that is never assigned a runner waits in the queue and is then
cancelled by the platform. Nothing has run in such a job, but the required
`status check` aggregate turns red.

## What the numbers say

Measured over the latest 100 workflow runs (attempt-level job records, 2026-12-16):

| Observation | Count |
| --- | --- |
| Jobs cancelled | 39 |
| of those: no runner assigned and zero steps executed | 38 |
| of those: macOS jobs | 36 |
| `test` runs that lost at least one macOS job | 10 of 22 |
| Aggregate `status check` jobs red without a failing test | 18 |

Queue time before cancellation ranged from 11 to 102 minutes (median about 35;
a cluster at exactly 15 and 20 minutes). Ubuntu and Windows jobs of the same
runs finished normally. Therefore the cause is runner supply, not
`concurrency` (that cancels a whole run, including Ubuntu and Windows jobs) and
not `timeout-minutes` (that starts counting only after a runner is assigned).

## What the repository does

- Required jobs, matrices, budgets and tests are unchanged. A cancelled job is
  never success; the aggregate stays red and prints which job was cancelled
  rather than failed.
- `ci-infra-rerun.yml` runs when `test` or `tauri-release-dryrun` completes. It
  reads job metadata through the API (it never checks out or runs pull-request
  code) and reruns the failed and cancelled jobs only if every non-success job
  is a job that was cancelled with no runner and no executed step, besides the
  derivative aggregate. The decision is made by `tools/ci-infra-classify.mjs`.
- At most two automatic reruns (three attempts). A real failure, a timeout
  after assignment, a job that ran any step, a run superseded by a newer run of
  the same branch, and release workflows are never rerun automatically.
- `concurrency` is unchanged: a newer push to a pull request supersedes the
  older run, main runs are never cancelled in progress.

The rerun workflow starts working once it is on the default branch.

## Manual rerun

1. Open the run and check the cancelled jobs: no runner name and no steps in the
   log means the runner was never assigned.
2. Rerun only those jobs: `gh run rerun <run-id> --failed`, or "Re-run failed
   jobs" in the web UI. Do not rerun if any job failed in a test step; fix it.
3. After three attempts, wait for runner capacity and rerun later. Never merge on a
   cancelled required check, and never replace it by a local result.
