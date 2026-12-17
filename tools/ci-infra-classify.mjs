// FILE: tools/ci-infra-classify.mjs
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Decide whether a completed workflow attempt failed only because hosted runners were never assigned.
//   SCOPE: Pure classification of GitHub Actions job records plus a CLI that reads them from stdin; no network, no repository mutation.
//   DEPENDS: node:process built-ins.
//   LINKS: M-046; V-M-046; C-CI-MACOS-RUNNER-RESILIENCE; docs/ci-runner-resilience.md.
//   ROLE: SCRIPT
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   MAX_ATTEMPTS - Highest run attempt that may still be rerun automatically.
//   AGGREGATE_JOB - Name of the derivative aggregate job that follows its needs.
//   isUnassignedCancellation - A cancelled job with no runner and no executed step.
//   classifyAttempt - Return the rerun decision and reason for one attempt.
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   - 2026-12-16 C-CI-MACOS-RUNNER-RESILIENCE: initial classifier.
// END_CHANGE_SUMMARY

import { readFileSync } from 'node:fs'

export const MAX_ATTEMPTS = 3
export const AGGREGATE_JOB = 'status check'

export function isUnassignedCancellation(job) {
  const ranStep = (job.steps || []).some((s) => s.conclusion && s.conclusion !== 'skipped')
  return job.conclusion === 'cancelled' && !job.runner_name && !job.runner_id && !ranStep
}

// START_CONTRACT: classifyAttempt
//   PURPOSE: Allow a rerun only when every non-success job is an unassigned cancellation (or the derivative aggregate).
//   INPUTS: { jobs: job[], attempt: number, superseded: boolean }
//   OUTPUTS: { rerun: boolean, reason: string, jobs: string[] }
// END_CONTRACT: classifyAttempt
export function classifyAttempt({ jobs, attempt, superseded }) {
  const infra = jobs.filter(isUnassignedCancellation).map((j) => j.name)
  if (superseded) return { rerun: false, reason: 'superseded by a newer run of the same branch', jobs: infra }
  if (attempt >= MAX_ATTEMPTS) return { rerun: false, reason: `attempt ${attempt} reached the automatic cap of ${MAX_ATTEMPTS}`, jobs: infra }
  if (infra.length === 0) return { rerun: false, reason: 'no job was cancelled before a runner was assigned', jobs: [] }
  for (const j of jobs) {
    if (['success', 'skipped', 'neutral'].includes(j.conclusion)) continue
    if (isUnassignedCancellation(j)) continue
    if (j.name === AGGREGATE_JOB && j.conclusion === 'failure') continue
    return { rerun: false, reason: `job "${j.name}" is ${j.conclusion || j.status}, not an unassigned cancellation`, jobs: infra }
  }
  return { rerun: true, reason: 'only unassigned-runner cancellations', jobs: infra }
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const input = JSON.parse(readFileSync(0, 'utf8'))
  const out = classifyAttempt({
    jobs: input.jobs,
    attempt: Number(input.attempt),
    superseded: Boolean(input.superseded),
  })
  process.stdout.write(`${JSON.stringify(out)}\n`)
}
