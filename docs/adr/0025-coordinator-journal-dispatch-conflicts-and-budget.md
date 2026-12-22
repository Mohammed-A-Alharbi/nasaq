# ADR 0025: The coordinator: journal, dispatch, conflicts, budget and where runs live

**Status:** accepted · 2026-12-22

## Context
M9 (execution.md §12) runs a whole plan: Al-Munassiq dispatches bricks in waves to builders in
parallel, merges approved bricks into the run branch, handles failures and conflicts, and keeps
within the run's budget. M8 (ADR 0024) built one brick at a time inside the engine that started it.
execution.md §3.1, §6 and §8 say what the coordinator must do. They don't settle these questions:
- what the journal records, and how a run is replayed after a kill or a reboot without redoing a
  finished brick or merging one twice;
- which process runs the run, given that closing a front end must not stop it and two processes
  must never drive the same run;
- the order and the limits of dispatch: lanes, touch sets across waves, the person's review time;
- what happens on a merge conflict;
- how the budget is measured, and what the thresholds do;
- where a coordinator model is used.

## Decision
**A crate at L7.** `nasaq-munassiq` holds the queue, dispatch, the failure and conflict policy, the
budget meter, the journal replay and the host loop. It drives bricks through `nasaq-banna`'s attempt,
gate and merge steps on one shared run (`Shared`), so a waves run is the same `run.yaml` as M8's
with `mode: waves`. The app gives it models through `CoordHost` (judgement, the planner, routes).

**The journal.** `.nasaq/local/runs/RUN-NNNN/journal.jsonl`, one JSON object per line:
`{journal: 1, unix, activity, phase, brick, key, detail}`, appended and `fsync`'d before the step it
records goes on (`start`) and after it is done (`end`). A torn last line is ignored. Steps with
effects carry a key (`attempt:<brick>:<n>`, `merge:<brick>`, `conflict:<brick>:<n>`,
`send_back:<brick>`); a `start` with no `end` is an interrupted step. Replay doesn't trust the
journal alone: a merge is confirmed in Git (the brick's head is an ancestor of the run branch, or a
merge commit with its `Nasaq-Brick` trailer exists) and recorded instead of done again; an attempt
cut off starts again from the brick branch (its last checkpoint) and doesn't use up an attempt; a
recorded conflict is acted on together with what is done about it, so a crash in between just tries
the merge again. The journal is local (not committed): `run.yaml` is the state, the journal is how
it got there.

**Where runs live.** One host per run, claimed by creating `.nasaq/local/runs/RUN-NNNN/host.json`
with a hard link (atomic on Windows and Linux) and kept alive by a heartbeat every 5 s; a host is
dead after 30 s without one. The host is the engine service (`nasaqd`) when it runs, else the engine
that started the run, else the terminal. Front ends never talk to the host directly: commands go
into the run's inbox (one file per command, picked up in order and removed only once applied, so a
killed host loses none) and every run message goes into its
live log (`live.jsonl`, `live_seq` 1, 2, …), which each attached engine tails. So a front end
attaches and detaches at will, and a second engine on the same run reads the same messages. A host
leaves when nothing is in flight and the run waits for a person, is paused or is finished; the next
command for the run hosts it again. Every engine and the service, when it starts, hosts again the
waves runs of its project left `running` or `paused` with no live host: this is resume after a kill
or a reboot.

Parallel lanes add and remove worktrees at once; those Git steps hold a lock file in Git's common
folder (`nasaq-worktrees.lock`, made with `create_new`), because `git worktree prune` in one lane
otherwise deletes the records of a worktree another lane is still adding.

**Dispatch.** The queue is ordered by wave, then by WSJF-lite (priority and risk over review
minutes), then by code. A brick is dispatched when its dependencies are done and any brick that must
be approved before it is approved; it has a free lane (`[run] max_parallel`, default
`[assign] max_parallel_agents`, at most 16); its touch set overlaps no brick being built, verified,
merged or waiting to merge, in any wave (globs compared, not just paths); and its review fits the
day: the review minutes already waiting plus its own must fit `[review] minutes_per_day` (default
90) less what was reviewed today (UTC day). A brick bigger than the whole day still goes when
nothing is waiting, so a run can't stall on it. "Continue only cheap bricks" narrows the queue to a
list fixed by code.

**Conflicts.** Approved bricks are merged one at a time in dependency order, by `merge-tree`, never
in the person's checkout. A merge that conflicts is never forced. The first conflict whose files are
all in the brick's touch set goes back to the brick's builder: its changes are re-applied three-way
on the run branch's head (`git apply --3way`) and the builder resolves what is marked, as a rework
attempt that doesn't use one up; the brick is verified and reviewed again. Otherwise (a second
conflict, or files outside the touch set) code adds an integration brick `<code>-int` whose touch
set is the brick's own and the conflicting files, with both sides' acceptance and a review gate;
the original stays `integrating` until the integration brick merges, then is `done` with that merge.
An integration brick that conflicts again is `blocked` for a person. No agent widens a touch set:
code does, from the conflict.

**Failures.** Per failure kind (execution.md §6): a transient error is retried once more after the
agent loop's own retries, then treated as a provider failure; a provider failure moves the brick to
the next model in the route's fallback list, then one route up, then `blocked`; a verification
failure is rework, escalated one route up after `escalate.after_failures`; when the attempts are
used up and every failure was verification, the brick is sent back to the planner, which writes a
plan proposal through the M7 delta rules that a person approves at G1; otherwise it is `blocked`.
Three provider outages in a row pause the run (`provider`).

**Budget.** Every model call is metered as it is made: what attempts have spent plus what the calls
in flight have spent so far, against the run's cap (`[budget] ai_cost_usd_cap`). At 80 % new
dispatch pauses and the person is asked (`budget_80`); resuming acknowledges it. At 100 % the
builders in flight are stopped and their attempts don't count, and only a person chooses: raise the
cap, stop, or continue only cheap bricks. A builder in a waves run doesn't check the cap itself: the
meter does.

**Coordinator model.** Code decides everything it can. Plans above 10 bricks with a `munassiq`
binding in MIMAR+ get a coordinator model for three judgement calls only: rebase or integration
brick on a conflict, whether to escalate, whether to send back to the planner. Its answer must be one
of the options code offers, else code's default stands; it can't approve gates or change touch sets.
Plans of 10 bricks or fewer (XS–S) get none.

## Consequences
- A waves run outlives the front end that started it, and the engine when the service hosts it.
  With no service and no engine left, it waits until one starts.
- Messages reach a front end through a file, not a pipe: a front end may see them a moment late
  (the tail polls), never out of order or twice.
- Review capacity is per UTC day, not the person's working day.
- The planner's cost for a send-back is not metered against the run's budget yet.
- Integration bricks add bricks the plan doesn't have; they live in the run, not the plan.
