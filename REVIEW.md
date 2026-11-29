# Review

Read by every reviewer of a pull request in this repository, human or agent.

- Compare the complete diff with the issue spec and its acceptance criteria, or with the pull request body when the change has no issue. Name each criterion the pull request claims and the test or check that proves it.
- Tag each finding with its pass (bugs, security, compliance), its severity, its evidence (`file:line` or a reproduction) and whether the change introduced it. A finding the change did not introduce goes to a follow-up issue.
- Important: an expected value of an existing case under `fixtures/v1/`, a value in `tokens/v1.json`, or the default output of an existing export changes without a spec that says so.
- Important: a fixture's expected value contradicts the standard, or was written by hand where the standard does not fix the result instead of produced by running the reference implementation, or a fixture is not run by every implementation in this repository.
- Important: two implementations in this repository give different results for input both accept, outside the limits their documentation states.
- Important: text reaches a painted or rendered line without passing `terminalText`, or a non-empty consumer style is accepted that is not one SGR sequence (`paint` in `src/index.ts`).
- Important: a release workflow change lets a tag publish without the tag and version check, or publishes from a commit that is not on `main`.
- Error messages: a new or changed error that this repository's code raises names the cause, and the next step when the code knows it. Important when it is the only signal of a blocked action, otherwise a nit. Diagnostics a consumer renders through `errorSpans` follow the standard: a next-step line only when the caller supplies one.
- Workflow changes: a workflow file the change edits meets these in the same change: every job has `timeout-minutes`, pull request runs cancel superseded runs, third-party actions are pinned by full commit SHA, a `pull_request` workflow that reports a required check has no `paths` or `paths-ignore` filter, and a release does not cancel a running release. A workflow file the change does not edit is not reported.
- Report what was reviewed and what was not reached.
- Do not report: formatting, naming preferences, `ponytail:` simplifications that state their ceiling, lockfiles and generated files (style only), and what a CI check the change leaves untouched already enforces (`typecheck`, `tokens:check`, the dependency check, pack contents). A change to such a check or its allowlist is reviewed. At most five nits.
- When the same finding appears twice, put the correction in `AGENTS.md` in the same pull request.
