//! What a stage's brief has to say.

/// The sections of a card's brief.
pub const SECTIONS: &str = "Use these sections: **Goal** (one or two sentences on the outcome). **Context** (why, \
     and the relevant links, Linear issues, PRs and prior decisions). **Steps** (numbered, concrete actions naming \
     exact files, paths, commands, services and accounts). **Done when** (a checklist of verifiable acceptance \
     criteria). **Verify** (the exact commands, tests or checks that prove it). **Out of scope** (what not to touch). \
     Name things exactly; don't write 'fix the config' when you mean a specific file.";

/// Where a stage's agent writes its proof.
pub const PROOF_IN_PR: &str = "Put the proof in the PR description under a `## Proof` heading (numbered steps, what \
     you saw, screenshot or video links).";

const PROOF_SECTION: &str = "Add a **Proof** section: how to show the change working in the running app (the steps to \
     run in the app, what you should see, and a screenshot saved to a path), not just that tests pass.";

/// What a stage's Proof section has to say.
pub fn proof() -> String {
    format!("{PROOF_SECTION} {PROOF_IN_PR}")
}

/// The sections of a stage's brief: a card's, and Proof.
pub fn stage_sections() -> String {
    format!("{SECTIONS} {}", proof())
}
