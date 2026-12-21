# ADR 0023: Existing projects and adoption

**Status:** accepted · 2026-12-21

## Context
M7 (pipeline.md §9) makes NASAQ work on projects that already exist: reconcile what is true now,
classify a change, find what it touches and where it overlaps work in flight, plan only the
difference, take a hotfix through a fast lane, and adopt a repository NASAQ has never seen. §9 says
what has to happen. It doesn't settle these questions:
- where the code that joins intake, planning, assignment and the environment lives, when the layers
  forbid a lower stage from calling a higher one;
- when a model may decide a change's type;
- what the fast lane is allowed to approve, and who decides that it applies;
- how delta rules are enforced;
- which gate adoption's approval is, where the proposal waits, and what "nothing changes before
  approval" covers;
- what adoption does with the environment;
- where Canvas C7's history comes from.

## Decision
**A crate at L6, `nasaq-existing`.** It holds reconcile, the request flow (plan → assign → init),
adoption, the code map and the history. These read the stores of L3–L6 and run stages through a
`Runner` trait the app implements, so stages still talk only through artifacts and events. Intake
(L3) can't depend on it, so intake gets its snapshot through a `Snapshot` trait (`ProjectState` is
defined in `nasaq-intake`), and its fallback model through a `Classifier` trait. The app plugs both
in. Reconcile reads only: Git runs with `--no-optional-locks` and no fsmonitor or untracked cache,
so it doesn't even touch `.git/index`.

**Classification: rules first, a model rarely.** The §9.2 type comes from fixed word lists and the
plan's outline, with reasons, as intake's other fields do. The `istilam` role (route `fast`, 300
tokens, `{type, reason}`) is asked only when no rule decides, only on an existing project (elsewhere
the type changes nothing downstream), and only when privacy allows it: `allow` sends the request,
and `ask` or `never` send it only to a model on this computer. `decided_by` records which one
decided. A failure leaves the rules' answer.

**The fast lane is policy, decided at intake and checked again at each gate.** Intake marks a request
`lane: fast` only when seven checks pass: the type is hotfix, risk isn't high, the mode is lamha, the
project is existing and ready (a ready readiness report, no drift), `[fast_lane] enabled`, and the
submitter is a person (agents only with `[fast_lane] agents = true`). G1 approves as `policy:auto`
only if the revision also stays small: at most `max_bricks` bricks added or changed, no supersede,
move, Asas or project change, no approval gates, no conflict waiting. G2 approves only if the added
cost is at most `max_usd` (and within the cap). G3 approves as it always does, only when nothing new
is installed, connected or needs a secret. Every check is in code and shows in `fast_lane.why`. The
model never sees the lane, an agent can't turn it on for itself, and the owner turns it off with
`[fast_lane] enabled = false`. Rejected: one "hotfix" flag that skips the gates. That would let a
classification error skip G1–G3 entirely.

**Delta rules live in the validator.** E10 refuses a revision that revives a superseded node,
supersedes without a reason, changes a brick that is dispatched or later, or uses `follows` on
anything but a frozen brick. `supersede_all` skips frozen bricks. A prompt can't break these rules,
because the engine checks the result. Conflicts with in-flight bricks default to an automatic
`depends_on` (`[delta] conflicts = "depend"`); with `"ask"`, G1 waits for a person.

**Adoption is G1 on rev 1, never approved by policy.** Discovery reads the repository and the PATH
and writes nothing in the repository. The proposal (discovery, NASAQ.md draft, first plan, the list
of files approval writes, `tree_hash`) waits in NASAQ's data folder
(`<data>/adopt/<key>/proposal.json`), not in `.nasaq/local/`, which is inside the repository. The
events go to the per-folder database in the data folder too. "Nothing changes" covers every file in
the folder, `.git` included; the tests hash the whole tree before and after. Approval re-checks
`tree_hash` (`conflict` when the repository changed). It refuses `policy:auto`, and it refuses an
agent approving an adoption it started. It writes NASAQ's files (an existing `NASAQ.md` is kept),
records G1 by the person, and makes a baseline commit of only those files. That commit has no
hooks (no repository code runs while adopting) and uses NASAQ's identity if Git has none. G1
rather than a new gate: the decision is "this is the plan and these are the rules", which is G1's
question; a separate G0-like gate would add a name without adding a decision. The first plan has
one `rolling_wave` pillar for each major area and no bricks, so later requests plan into it as
deltas.

**Adoption plans the environment but doesn't apply it.** The environment is detected from the
project's own files (`.nvmrc`, `.python-version`, `.venv`, `node_modules`, toolchain files) and the
PATH. `env.toml` is written from what is there (major.minor), and an environment plan is made, but
nothing is installed. G3 opens as usual, and `env_apply` runs it. Rejected: applying when G3's
policy approves. That would install things in the same step as the person's adoption decision.

**History is read from the files.** The timeline (plan and MIMAR+ revisions, environment plans,
gate decisions, readiness reports, requests and flows, each with its time and cause), the state at a
moment, any-two-revision compare (`nasaq_mimar::diff`, the assignment diff, the environment-plan
diff) and the facets are all computed from `.nasaq/`, not the event log. Those files are the
project's truth (§12.1) and travel with the repository. The protocol calls it `timeline` because
`history` already names the chat transcript message.

**Flows skip review by default.** `run_flow` skips the assigner's score review (`review: false`),
so the fast lane stays under a minute. The stages it runs are the ones `run_stage` runs.

## Consequences
- An existing project's request goes intake → plan → assign → init with one command (`run_flow`,
  `nasaq flow`), stopping at the first gate that waits. A hotfix on a ready project needs no person.
  In a real run it reached ready in 6.8 s, 3.6 s of them in the model.
- Adoption is safe to try on any repository: until approval its only trace is the proposal in the
  data folder.
- The validator, not the prompt, is what keeps codes permanent and done work untouched.
- A planned project now sometimes makes one small model call at intake (local models, or `allow`).
- New settings in `.nasaq/project.toml`: `[fast_lane] enabled, max_bricks, max_usd, agents`, and
  `[delta] conflicts`.
