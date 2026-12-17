// @vitest-environment node
// FILE: tests/tools/ci-infra-rerun.test.mjs
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Pin the unassigned-runner classification and the structure of the automatic rerun workflow and aggregate.
//   SCOPE: Pure classifier cases and parsed checked-in workflows; no execution of workflows, no network.
//   DEPENDS: Vitest; yaml; tools/ci-infra-classify.mjs.
//   LINKS: M-046; V-M-046; C-CI-MACOS-RUNNER-RESILIENCE.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   root - Repository root.
//   rerunSrc - Raw rerun workflow text.
//   testSrc - Raw test workflow text.
//   job - Build a job record fixture.
//   unassigned - Build an unassigned-runner cancellation fixture.
//   rerunWorkflow - Parsed ci-infra-rerun.yml.
//   testWorkflow - Parsed test.yml.
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   - 2026-12-16 C-CI-MACOS-RUNNER-RESILIENCE: initial tests.
// END_CHANGE_SUMMARY

import { readFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import { parse } from 'yaml'
import { classifyAttempt, isUnassignedCancellation } from '../../tools/ci-infra-classify.mjs'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const rerunSrc = readFileSync(join(root, '.github/workflows/ci-infra-rerun.yml'), 'utf8')
const rerunWorkflow = parse(rerunSrc)
const testSrc = readFileSync(join(root, '.github/workflows/test.yml'), 'utf8')
const testWorkflow = parse(testSrc)

const job = (name, conclusion, extra = {}) => ({ name, conclusion, status: 'completed', runner_name: 'GitHub Actions 1', steps: [{ name: 's', conclusion: 'success' }], ...extra })
const unassigned = (name) => job(name, 'cancelled', { runner_name: null, runner_id: 0, steps: [] })

describe('classifyAttempt', () => {
  it('reruns when only unassigned cancellations and the derivative aggregate failed', () => {
    const d = classifyAttempt({ attempt: 1, superseded: false, jobs: [job('a', 'success'), unassigned('renderer unit (macos-15)'), job('status check', 'failure')] })
    expect(d.rerun).toBe(true)
    expect(d.jobs).toEqual(['renderer unit (macos-15)'])
  })
  it('never reruns a real failure alongside an unassigned cancellation', () => {
    expect(classifyAttempt({ attempt: 1, superseded: false, jobs: [unassigned('m'), job('renderer unit (ubuntu-latest)', 'failure')] }).rerun).toBe(false)
  })
  it('never reruns a job that was assigned a runner or ran a step (timeout, manual cancel)', () => {
    expect(isUnassignedCancellation(job('t', 'cancelled'))).toBe(false)
    expect(classifyAttempt({ attempt: 1, superseded: false, jobs: [job('t', 'cancelled')] }).rerun).toBe(false)
  })
  it('does not treat an aggregate failure without a cancellation as infrastructure', () => {
    expect(classifyAttempt({ attempt: 1, superseded: false, jobs: [job('status check', 'failure')] }).rerun).toBe(false)
  })
  it('stops at the attempt cap and for superseded runs', () => {
    const jobs = [unassigned('m')]
    expect(classifyAttempt({ attempt: 2, superseded: false, jobs }).rerun).toBe(true)
    expect(classifyAttempt({ attempt: 3, superseded: false, jobs }).rerun).toBe(false)
    expect(classifyAttempt({ attempt: 1, superseded: true, jobs }).rerun).toBe(false)
  })
  it('does not rerun while a job is still running', () => {
    expect(classifyAttempt({ attempt: 1, superseded: false, jobs: [unassigned('m'), { name: 'x', status: 'in_progress', conclusion: null }] }).rerun).toBe(false)
  })
})

describe('workflow structure', () => {
  it('reruns only test and dry-run completions, with least privilege and no PR code checkout', () => {
    expect(rerunWorkflow.on.workflow_run.workflows).toEqual(['test', 'tauri-release-dryrun'])
    expect(rerunWorkflow.permissions).toEqual({ actions: 'write', contents: 'read' })
    expect(rerunSrc).not.toContain('head_sha')
    const checkout = rerunWorkflow.jobs.rerun.steps[0]
    expect(checkout.with.ref).toBe('${{ github.event.repository.default_branch }}')
    expect(rerunSrc).toContain('gh run rerun "$RUN_ID" --failed')
  })
  it('keeps the aggregate red for any non-success required job', () => {
    expect(testWorkflow.jobs['status-check'].needs).toEqual(['changes', 'renderer-unit', 'backend-unit', 'renderer-e2e', 'quicklook-native'])
    const run = testWorkflow.jobs['status-check'].steps[0].run
    for (const j of ['renderer-unit', 'backend-unit', 'renderer-e2e', 'quicklook-native']) {
      expect(run).toContain(`needs.${j}.result }}" != "success"`)
    }
    expect(run).toContain('exit 1')
  })
})
