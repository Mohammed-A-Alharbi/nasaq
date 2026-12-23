# NASAQ desktop

The NASAQ (نسق) desktop app for Windows and Linux, in Flutter. It is a front end over the same engine
as the terminal app ([`apps/cli`](../cli/README.md)): for each open project it starts
`nasaq serve --stdio -C <project folder>` and talks JSON Lines over stdin/stdout, as defined in
[`docs/plan/engine-protocol.md`](../../docs/plan/engine-protocol.md). Projects come from the one-shot
`nasaq project list | new | add | remove --json` commands.

The app is only UI over the engine (engine-protocol.md, "Logic lives in the engine"): every read or
write of project data — rule files, settings, the project's files, the board layout, events, stage
runs — goes through a protocol command, so the engine's tests cover it. The app adds layout, input
handling and rendering (highlighting, Markdown, PDF pages).

## What it does

- **Get started** (home): the engine's getting-started checklist (`setup_status`), over an engine
  the home screen starts in your home folder (`nasaq serve --stdio -C ~`). Each item has a check or
  an open circle, its title (translated by `id`), the engine's detail as sent, and, when it isn't
  done, one action: a fix with a `view` opens it (*Paste an API key* connects a provider right
  there; *Create a project* opens the dialog; roles and capabilities open the most recent project
  at that view), a fix with an `action` sends that engine command (*Prepare now* →
  `prepare_hirfa_env`, with progress until the reply), otherwise the terminal `command` in Mono
  with *Copy command*. The first open step is the filled button. It shows while something required
  is missing, or something isn't done and you haven't hidden it (*Hide checklist*, once ready; the
  help button in the top bar brings it back); it's read again after a provider, connection, role,
  package or project change. An engine without `setup_status` shows no checklist.
- **Projects** (home): every registered folder with its path and when it was last opened; missing
  folders are greyed out. *Create project* (name, optional folder; default `~/NasaqProjects/<slug>`),
  *Open folder* (a path, checked before it is added); both folder fields have *Choose…* for the
  system folder dialog (`file_selector`), and typing or pasting a path still works, *Remove from list* (the folder is not touched).
- **Workspace**, one engine per project, laid out like an editor:
  - **Start sidebar**: Chat and the views (Board, Adopt while the folder isn't a NASAQ project, Requests, Plan, Assignment, Environment, Roles, Activity, Skills, Capabilities, Rules, Settings), then
    **Files**, the project folder as a tree from `list_dir`. Folders open on demand (one level per
    request), folders first; entries the project's `.gitignore` leaves out are dimmed and italic,
    secret files (per the permission rules) have a lock and never open, links are marked.
    *Refresh* lists the open folders again; *Collapse all*. Right-click a file or folder for
    *Open in system app*, *Show in folder* (`open_path`, with `reveal`), *Copy path* and
    *Copy relative path*. The sidebar collapses to icons.
  - **Editor**: tabs for files and views side by side; the Board opens first. A click on a file opens
    a preview tab (title in italics) that the next click replaces; a double click (on the file or the
    tab) keeps it. Tabs close with ×, a middle click or **Ctrl+W**; **Ctrl+Tab** / **Ctrl+Shift+Tab**
    cycle; the strip scrolls sideways when full. Right-click a tab for *Close*, *Close others*,
    *Keep open*, *Open in system app*, *Show in folder* and the copy actions. Each tab keeps its place
    while others show.
  - **End sidebar**: the **Chat** and, beside it, the **Inspector** (a tool step's output, or the
    selected Board stage). Recent conversations are under the clock button, *New conversation* is +.
    **Ctrl+J** (or the top bar button) hides and shows it. In a narrow window the start sidebar
    shrinks to icons; when there isn't room for the editor beside the chat, the chat fills the window
    until it's hidden.
  - **File previews** (`read_file`, by the `kind` the engine reports):
    - *text*: code with syntax highlighting (`re_highlight`, by the engine's `language` or the file
      name) and line numbers, in IBM Plex Mono, left to right in Arabic too, selectable and copyable;
      big files highlight off the UI thread. **Markdown** renders (headings, lists and task lists,
      tables, quotes, rules, highlighted code blocks, links: project files open in a tab, web links
      in the browser, images from the project) with a *Source* switch. **JSON** shows formatted
      (*Formatted*), as a foldable *Tree*, or *Raw*; invalid JSON says so and shows the text.
      **CSV / TSV** show as a *Table*. YAML, TOML and the rest are highlighted. A file cut at the
      engine's limit says so, with *Load more* (asks again with a larger `max_bytes`, up to 4 MB).
    - *image*: fitted to the view, zoom (buttons, Ctrl+wheel, pinch) and pan; SVG is drawn, with a
      *Source* switch.
    - *pdf*: the pages (`pdfrx`, PDFium), scrolling, the page number, previous/next and zoom.
    - *binary*, *too_large*: what it is and *Open in system app*; *secret*: why it isn't shown.
    Highlighting colours come from the brand tokens, so they follow Night and Day.
  - Top bar: the mark (back to projects), project name, permission mode badge (bypass in the danger
    colour, with a confirmation), model menu, and the state: *Idle*, *Working* (the live dot),
    *Needs you* (an approval waits) or *Failed*.
  - **Chat**: your messages, the streamed answer (paragraphs, headings, lists, bold, inline code and
    code blocks in Mono), tool steps as rows (✓/✗, tool, subject; click to see the output in the
    inspector), the task list, approval cards (*Yes* / *Yes, don't ask again this session* /
    *No, and tell NASAQ what to do instead*), retries, and a footer per request
    (`Worked 12s ↑ 2.4k ↓ 180`). Saved conversations to resume, and *New conversation*.
  - Composer: Enter sends, Shift+Enter adds a line; while NASAQ works, Enter queues the message and
    *Stop* is shown; the conversation's token count.
  - **Attachments**: drop files anywhere on the workspace, press Ctrl+V with files or a screenshot
    on the clipboard, or use *Attach files*. PDFs, images, documents, code, anything. They show as chips
    above the text, each with an × (Backspace on an empty box removes the last one). Text pasted with
    more than 12 lines (or 2,000 characters) becomes a *Pasted text +464 lines* chip instead of filling
    the box; it's sent as part of the request. The engine copies files from outside the project into
    `.nasaq/local/attachments/` (never committed) and lists them for the agent, which reads them with
    its tools and skills on the model you chose. Sent messages show their files as chips, and long
    messages are folded.
  - **Attach by path**: text that is nothing but paths of existing files attaches those files instead
    of going in the box: pasted (Ctrl+V or the context menu), or typed and then Enter (or *Start
    intake*). A path may be absolute, inside the project, `~/…`, quoted (`"C:\a b.png"`, `'…'`),
    after PowerShell's `& `, or a `file://` URL (percent-encoded, as Linux file managers copy them);
    several paths go one per line. Other text stays text. The file button next to *Attach files*
    opens *Attach a file by path*: type or paste a path, Enter attaches it, or a line says the file
    is missing, a folder or over 200 MB. Files outside the project go to the engine as `{"path"}`,
    like dropped ones. Both composers (chat and *New request*) work the same way.
  - **Sounds**: the app asks its engine to play short sounds with `{"cmd":"sound","name":…}`
    (`lib/state/sounds.dart`): `app_open` once when the first engine is ready, `send` for a message
    or a request, `agent_done` when a reply that took 8 s or more finishes, `approval_needed` for a
    permission prompt in the chat, `accept` / `discard` when you allow or deny one or decide a gate or
    a review, `error` when a turn fails, `key_connected` when a key is added, `rewind` when a saved
    conversation is reopened, and `toggle_on` / `toggle_off` for the switches in Settings. Run sounds
    (gates, the 80 % budget pause, a merged brick, a run's end) come from the run host, so the app
    never plays them. The same sound doesn't play twice within 300 ms; an engine without the command
    stays silent. *Sounds* in Settings is a switch, in your defaults and per project; the engine
    honours it and `NASAQ_SOUND=off`.
  - **Sidebars**: both are resized by dragging their edge (double-click resets); widths and whether
    each is open are remembered.
  - **Board** (Al-Lawha, first form): the pipeline stages from `list_stages` as nodes on a pan-and-zoom
    canvas, joined in order; stages not built yet are dimmed and say *Not built yet*. Each node shows
    its status live from `stage_started` / `stage_progress` / `stage_finished`: not run yet, running
    (the live dot, step N of M and the progress message), done ✓, failed ✗, needs input, sent back.
    *Run test stage* sends `run_stage` with `dummy` (one run at a time). Drag nodes to arrange them;
    positions and the view come from `get_layout` and are saved with `save_layout` 0.6 s after the
    last move. A minimap in the corner shows the visible part (click to move there); *Fit to view*.
    Selecting a node shows what it consumes and produces, its gate and its last run (outcome, error,
    questions, artifacts) in the inspector. The canvas stays left to right; labels follow the language.
    Requests (id, planning mode, status) sit under the intake stage, joined to it, and their sources
    (kind icon, name, confidence) under them; they appear live from `intake.*` events, drag like stages
    (saved as `request:<id>` / `source:<id>` in the same layout), and a click opens the request.
    The plan sits under the plan stage as one node (its revision, the request it came from, the
    validator's verdict and G1's status; saved as `plan:summary`), and G1's status is a pill on the
    edge out of the plan stage; a click on either opens the Plan view. MIMAR+ sits under the assign
    stage the same way (its revision, how many waves, the estimate against the cap, stale bricks and
    G2's status; saved as `assign:summary`), with G2's status on the edge out of the assign stage; a
    click on either opens the Assignment view. The environment plan sits under the init stage
    (its number, steps done, where a run stopped, ready, G3; saved as `env:summary`), with G3's status
    on the edge out of the init stage; a click on either, or the init stage's open button, opens the
    Environment view.
  - **Requests** (Istilam, intake; pipeline.md §5): the requests from `list_tasks`, newest first,
    each with its id, text, status (*Draft*, *Taking in*, *Needs you*, *Ready to plan*, *Failed*),
    size, risk, planning mode, type, source count and a warning with how many sources are flagged;
    the list is read again on `intake.*` events. *Search the sources* sends `search_sources` across
    every source; a hit opens the source at its page.
    - **New request**: the text, attachments (the chat's drop / Ctrl+V / *Attach files* code; while
      the composer shows, files dropped on the workspace go to it) and preferences: planning mode
      (*Auto (by size)*, Lamha, Mujaz, Mufassal, Shamil), *Ask clarifying questions* (`ask` / `skip`)
      and *Sources and the cloud* (*Never*, *Ask first*, *Allow*), which starts at the project's
      effective `cloud` setting and is only sent (`sources_cloud`) when changed. *Start intake* sends
      `submit_task`; the `istilam` stage's progress (step N of M and its message) shows live until
      the `task` reply, then the request opens. Engine errors show in the composer.
    - **Request** tab (`get_task`): the text, who submitted it, the preferences, the classification
      with its *Why*, and each source: an icon by kind, id and name, the digest, pages, size, the read
      method, confidence (low confidence as a warning: *Low confidence: check it*), the cost, flags,
      lines that tried to give instructions under *Ignored: this text tried to give instructions*, and
      each `needs` entry (G0) with *Read pages 4–6 with <model> (~$0.03)* → `approve_source_read`
      (the model and cost come from the need or the waiting `source_gate`). `source_updated`
      replaces the source and the request is read again; `not_allowed` says the project never sends
      sources to the cloud, with the engine's message.
    - **Source** tab: the extracted text one page at a time (`read_source` with `pages`; a source
      without pages is read whole), previous / next and a page menu, rendered as Markdown like the
      file preview; *Load more* when the text was cut. *Search this source* sends `search_sources`
      with its `id`; a hit jumps to its page.
    - **G0 notice**: a `source_gate` (message or `intake.source_gate` event, once per gate) shows a
      lasting toast, *Intake wants to read spec.pdf pages 4–6 with <model>*, with *Review source*,
      which opens the request scrolled to that source.
  - **Plan** (Al-Mukhattit; pipeline.md §6, §14 C3–C5; the plan format is docs/plan/mimar.md):
    opened from the rail, from a request (*Plan this request* when intake made it ready, *Open plan*
    once it is in the plan), from the board's plan node and from the G1 notice.
    - **Planning**: the request (picked from the ready ones when the view isn't about one), the
      planning mode (*Auto (by size)* or a mode from `list_planning_modes`), *Ask clarifying
      questions*, and *Start planning* → `plan_request`. The `plan` stage's progress (step N of M,
      its message, the live dot) shows until `stage_finished`; a failure or late `error` says why.
    - **Questions** (`plan_questions`): each question with why it matters, an answer field, and
      *Skip — let the planner assume*, which shows what the planner will assume (*Answer instead*
      undoes it); *Send answers and plan* sends `answer_plan_questions` with the answers and the
      skipped ids (blank answers count as skipped), *Skip all* sends `skip: true`. The assumptions
      it recorded are listed at G1.
    - **Tree** (C3): the project, pillars, features, stories and bricks as cards on a pan-and-zoom
      canvas (the Board's minimap and *Fit to view*; it fits on open), each with its code in Mono,
      title and type; bricks add kind, risk, human gate, the estimate (review minutes, agent turns)
      and status. Asas (pillar 0, Wave 0) is drawn in `primarySoft` and everything under it carries a
      mark on the start edge. Validator errors and warnings are badges on their nodes; superseded
      nodes are faded and struck through. Each level collapses; *Dependencies* toggles the
      `depends_on` edges; dragging saves positions as `plan:<code>` in the board's layout. *Outline*
      shows the same tree as an indented list (↑ ↓ move, → opens, ← closes or goes to the parent,
      Enter selects).
    - **Side panel** (C4): the selected node's fields (bricks: deliverable, acceptance with each
      check, context files, sources, contracts and notes, touches, depends on (links), follows,
      hints, risk, human gate, the estimate), the project block's vision, outcomes, constraints,
      non-goals, assumptions, open questions, sources, risks and cycles, the node's validator
      findings, and its history across revisions from the `plan.node.*` events.
    - **Editing** (C5): *Edit* opens the node's fields inline; *Save changes* sends `edit_plan`
      with a patch against the live revision holding one `update` with only the changed fields.
      *More actions*: *Add <child>* (`add`), *Move* (`move`, to a parent of the right level) and
      *Supersede* with a reason (`supersede`; nothing is deleted, codes are never reused). A change
      the validator refuses (a `draft` revision) or a `conflict` shows inline with the findings; the
      editor stays open. Frozen (in-flight) and superseded nodes can't be edited.
    - **AI edit proposals**: *Ask the planner to change this* (a node) or *Ask the planner to change
      the plan* → `propose_plan_edit`; the `plan_proposal` shows the instruction, the rationale and
      the diff (added, changed with each field before → after, moved, superseded, project changes),
      *Mark on the tree*, *Accept change* (`accept_plan_proposal`) and *Reject* with an optional
      comment (`reject_plan_proposal`).
    - **Revisions**: the revision picker (`list_plan_revisions`) shows an older revision read-only
      (`get_plan` with `rev`); *Compare revisions* diffs any two (`diff_plan`) and marks the changes
      on the tree.
    - **G1** (`plan_gate`): the tree's size, assumptions, open questions, the review budget and the
      validator's verdict; *Approve plan*, *Approve with edits* (edits are kept, listed, and sent as
      one patch with the decision), *Send back* with a comment (the planner runs again) and
      *Cancel plan* (confirmed) → `decide_plan_gate`. A draft can't be approved. `not_allowed` (an
      agent deciding on its own request) says why. G1 waiting raises a lasting notice with *Review
      plan*. Once G1 is approved the card offers *Open assignment*.
  - **Assignment** (Al-Muwazzi; pipeline.md §7, §14 C6; MIMAR+ is in engine-protocol.md
    "Assignment"): opened from the rail, from the approved G1 card, from the board's MIMAR+ node or
    G2 pill, and from the G2 notice. Everything is read from the engine (`get_assignment`,
    `list_assign_revisions`, `list_assign_stale`, `get_assign_gate`) and kept live from `assign.*`,
    `plan.*` and G2's `gate.*` events.
    - **Assigning**: *Start assigning* (only once G1 approved the plan) and *Run the assigner again*
      send `assign_plan`; the `assign` stage's steps show live until `stage_finished`, then MIMAR+
      and G2 arrive. A send back (`send_back`, or the assigner finding a brick too large or vague)
      is followed in the Plan view as the planner's run.
    - **Waves** (C6): one lane per wave, left to right, on the pan-and-zoom canvas (minimap,
      *Fit to view*): W0 (Asas, foundation) tinted `primarySoft`, then the parallel and serial
      waves, and a last lane for bricks in no wave (can't be assigned, or deferred). Each lane says
      how many bricks, its review minutes and cost, and why bricks moved out of it. Each brick card
      shows its code, difficulty (its factors on hover or keyboard focus), title, route and model,
      fallback and escalation, agent, worktree, verifier, Hiraf, MCP, connections and tools, kind
      and cost; a stale brick is dashed, a pinned brick has a pin. *Dependencies* toggles the plan's
      edges; a touch-set conflict that split two bricks (`added_dependencies`) is an amber line with
      a marker giving the reason. Lane headers drag; positions are saved as `assign:<wave>` in the
      board's layout. Al-Munassiq (the coordinator), its model and why sit above the canvas.
      *Table* lists the same bricks, sortable by wave, code, difficulty or cost (↑ ↓ move).
    - **Side panel**: the assignment in full (route, model, fallback, escalation, pin, why this
      model, difficulty factors, agent, autonomy, verifier, worktree, capabilities, Hiraf, tools,
      MCP, connections, estimate, reasons), why it is stale or can't be assigned, the plan brick's
      own fields with *Open in the Plan view*, and its history across MIMAR+ revisions from the
      `assign.brick.*` events. *Pin a model* offers the routes, the models in the pool and a person
      (`pin_assign_model`); *Unpin* (`unpin_assign_model`); *Re-assign* (`reassign_brick`, the
      primary action on a stale brick). Each shows the new revision and its diff, field by field,
      and says whether only that brick changed. A `not_allowed` or `conflict` reply shows inline.
    - **Budget**: the estimate against the cap and where the cap comes from, per wave and per
      route, unpriced bricks and bricks over the per-brick cap; over the cap, each option with its
      new estimate, savings and the bricks it changes or defers, and *Apply this option* or *Raise
      the cap to $N* (`choose_assign_option`).
    - **What Stage 3 sets up** (isolation, runtimes, system tools, Hiraf, MCP servers, connections,
      services, ports; connections not made yet with *Connect*) and **what can't be assigned**, each
      with its actions: a command to copy (`nasaq hirfa install …`), a person does it, a route, the
      planner (the commands the engine attaches are sent as they are), or the view where a Hirfa, a
      provider key or the cloud rule is set up.
    - **Stale**: bricks out of date with the live plan, why, *Re-assign* each, or *Re-assign the
      stale bricks* (the assigner again, which only redoes those).
    - **G2** (`assign_gate`): bricks, waves, most in parallel, the estimate against the cap, what
      can't be assigned and what Stage 3 sets up; why *Approve* waits (`blocked`); *Approve
      assignment*, *Approve with changes* (pins and a budget option are kept and listed, then sent
      as `edits`), *Send back to the planner* with a reason and *Cancel assignment* (confirmed) →
      `decide_assign_gate`. `not_allowed` says why. G2 waiting raises a lasting notice with *Review
      assignment*.
    - **Revisions**: the picker shows an older MIMAR+ read-only; *Show changes to current* diffs it
      (`diff_assignment`) and marks the changed bricks.
    - The engine doesn't list the model pool yet: the pin dialog offers the routes and the models
      MIMAR+ already uses (all from the pool), or an `assignment` message's `pool` when it has one.
    - Once G2 is approved the card offers *Open environment*.
  - **Environment** (Al-Muassis, Stage 3; pipeline.md §8, §14 C7; engine-protocol.md
    "Environment"): opened from the rail, from the approved G2 card, from the board's environment
    node, G3 pill or init stage, and from the G3 notice. Everything is the engine's
    (`get_env_plan`, `get_env_gate`, `get_readiness`, `env_detect`, `get_env`, `env_drift`), kept
    live from `env.*` events, G3's `gate.*` events, `env_step`, `env_applied` and the `init` stage's
    `stage_*` messages.
    - **Detection**: the OS, each runtime and tool with its version and whether NASAQ manages it or
      the system has it, Docker, Podman and WSL2 (installed, running, distributions) and the OS
      sandbox; *Detect again*, *Check drift* (differences from `env.lock`).
    - **Plan**: *Plan the environment* (`env_plan`: from MIMAR+ once G2 approved it, or
      from `env.toml` when there is no MIMAR+) and *Plan again*. The
      steps are cards on the pan-and-zoom canvas (minimap, *Fit to view*), in lanes in the order they
      run (project folder, runtimes and tools, Hiraf, connections and MCP, services, finish), linked in
      order, each with its change (+ add, ~ fix, = check), state (pending, running, done, failed,
      skipped, needs you), attempts, evidence or error, and marks for approval, by you, secret,
      Docker and network. Connection and MCP cards show their test or health. Lane headers drag
      (`env:<lane>` in the layout). *Table* lists the same steps (↑ ↓ move).
    - **Side panel**: what the step does, why it is needed (the requirement it serves), wanted and
      found, how it is checked, what it needs; while it runs, the live output tail; done: its
      evidence; failed: the error, the output tail and Al-Muassis's diagnosis (cause, suggested fix,
      commands, confidence; never run for you); needs you: the secret (*Open connections*), or the
      exact commands for Windows and Linux in Mono, left to right, with a copy button, and the docs.
      *Retry this step* (`retry_env_step`), *Skip* with a reason (`skip_env_step`; not for done
      steps, `workspace`, `readiness` or `lock`).
    - **Isolation**: host or container and why; NASAQ never lowers it on its own. When the plan is
      blocked (no Docker or Podman for a container tier or a service) the engine's options are shown
      (install guidance then *Plan again*, *Use the host tier* (confirmed, `set_isolation` with
      `confirm`), cancel).
    - **G3**: what the plan adds, fixes and checks, what needs approval or you, the tier, the
      secrets, what is already there, why *Approve* waits (`blocked`); *Approve environment plan*,
      *Approve with changes* (leave steps out from their panel, sent as `edits.remove`), *Send back
      to the assigner* with a reason and *Cancel setup* (confirmed) → `decide_env_gate`.
      `not_allowed` (an agent deciding, or a blocked plan) says why. G3 waiting raises a lasting
      notice with *Review environment*.
    - **Set up**: *Start setup* (`env_apply`), live progress and the running step; a run that stopped
      at a failed or waiting step says so; a step left `running` in the journal (the engine closed)
      shows *Resume setup*. At the end the readiness report lists each requirement, its status and
      evidence, and the project shows *Ready*. *Environment files* shows `env.toml`, `env.lock` and
      the container definition.
  - **Run** (Al-Banna and Al-Mudaqqiq, M8; Al-Munassiq, M9; execution.md §10; engine-protocol.md
    "Execution"): one brick at a time (`run_start` with `bricks`), or the whole plan in waves.
    *Preview a run of the whole plan* sends a dry run (`run_start` with `plan`, `dry_run`) and shows
    the waves, how many builders at once (− / +, `max_parallel`), the estimate against the cap with
    the 80 % pause and 100 % stop, review capacity per day and the coordinator model;
    *Run N bricks in M waves on `nasaq/run-NNNN`* starts it. The whole run shows the waves as lanes
    of live brick cards (state, model, cost, gate), the builder lanes, the budget meter, review
    used today, the integration order into the run branch with conflicts and how each is resolved
    (rebase-resolve or an integration brick), the failures and what was done (retry, fallback,
    escalation, blocked, send-back), the coordinator's judgement calls (marked as the model's, code's
    rules as code's) and a Git graph of the run and brick branches (`get_run_graph`). At a budget
    pause a card offers *Continue to the $X cap*, *Raise the cap to $Y and continue*, *Continue only
    cheap bricks* and *Stop the run* (`decide_run_budget`); *Pause new bricks* / *Resume new bricks*
    (`run_pause`, `run_resume`) and *Stop* sit in the header. The app attaches to a running waves run
    when it opens (`attach_run` after the last `live_seq` it saw), says closing the window doesn't
    stop it, shows *Resumed after a restart* when another engine recovered the run, and a brick sent
    back to the planner links to its proposal in the Plan view (it needs G1 again). The board's run
    card shows the wave, bricks done, the budget and what waits for you.
  - **Existing projects and adoption** (pipeline.md §9, §14 C7; engine-protocol.md
    § Existing projects):
    - **Project status** on the Board (`reconcile`, which changes nothing): Git (branch, short `HEAD`,
      ahead/behind its upstream), uncommitted changes, the live plan, bricks in flight, drift from
      `env.lock` and stale assignments, *Ready* or *Needs a look*, what deserves a look first, and the
      lists behind each fact under *Show details*; *Check again* reconciles again, and it refreshes on
      `flow.finished`, `adopt.applied`, `gate.decided` and new revisions. An engine without
      `reconcile` shows nothing.
    - **Adopt this repository**: a folder that isn't a NASAQ project yet gets the offer on the Board
      and an *Adopt* view in the sidebar (only then). *Discover repository* (`adopt_discover`) shows
      what was found without running anything: languages with their share, build systems, package
      managers, test commands and the file they came from, the layout, major areas, instruction files
      and README, lines that try to instruct an AI (listed, never followed), CI and its jobs, the
      names in `.env.example` (names only), Git, and runtimes and tools. The proposed `NASAQ.md` opens
      in an editor (Mono, left to right) with *Preview* (the Markdown renderer of the file preview),
      followed by what approval writes and the first plan's pillars. *Approve adoption* or, once
      edited, *Approve with my edits* (`decide_adopt` with `nasaq_md`), *Approve the original draft*,
      *Undo my edits*, and *Cancel adoption* after a confirmation. A green line says nothing in the
      repository changes before approval. `conflict` (the repository changed since discovery) shows
      what changed with *Discover again*; `not_allowed` says an agent can't approve its own
      adoption. `adopted` shows the files written and the baseline commit, then the plan, requests
      and environment are read again.
    - **Requests on an existing project**: the request shows its change type, lane (*Fast lane* /
      *Normal lane*) with why, who decided the type (the rules or a model), the plan nodes it matches
      (a click opens the Plan at the node), and its **Impact** (`get_impact`): affected pillars,
      features, stories and bricks with why, files and contracts (Mono), and conflicts with bricks in
      flight, each with its overlap and resolution (*Now waits for 1.1.1.2*, *Waits for you at G1*).
      **Run to ready** (`run_flow`) shows each stage as it runs (`flow_step`): outcome, time, time in
      models, cost and its gate (*Approved by policy* or waiting), stages not reached, the totals, and
      where it stopped with *Review G1/G2/G3*.
    - **Delta gates**: G1 on a delta revision shows what changed since the base (the tree diff, open
      conflicts, the fast-lane check); G2 the added cost, the estimate, new, changed and reassigned
      bricks and new requirements; G3 the environment diff line by line (`~` drift, `+` new, `=`
      unchanged).
    - **History (canvas C7)** in the Plan view: *History* opens a time scrubber over the project's
      moments (`history`: requests, plan, MIMAR+ and environment revisions, gates, readiness, flows),
      marked by kind, that runs right to left in Arabic; picking a moment reads `history_at` and shows
      the plan revision current then (read only) with each gate's decision then; *Back to now*.
      *Compare revisions* compares any two revisions of the plan (marked on the canvas), MIMAR+ (the
      assignment diff) or the environment (steps added and removed, changed fields side by side)
      with `compare_revisions`. Filters from `plan_facets` (state, pillar, role, model, route, wave,
      risk, each value with its count) fade the bricks they leave out on the plan and waves canvases.
  - **Roles** (pipeline.md §15.1): one card per role from `list_roles`, in order, with its name in
    the app's language and its purpose; the model it is *set to* (`provider:model` or `route:<name>`)
    and where (*This project*, *Your defaults*, *Role default*); the model it *uses now* and the route it
    came through, each choice the engine skipped (a route that isn't set, a provider that isn't
    connected) as a warning line, or why nothing can be used as an error. Roles whose stage isn't
    built say *Runs once its stage is built*; their model can still be chosen. *Change model* lists
    the routes and every connected provider's models (`list_providers`, then `list_models` for each)
    and *Use default* (`binding: null`); the change goes to `set_role` with the scope chosen at the
    top (*Defaults (all projects)* → `global`, *This project* → `project`), and the engine's error (such as a
    folder that isn't a project) shows under the card. **Routes** (fast, balanced, smart and any
    others) show their model or *Not set* and change the same way with `set_route` (*Clear route*
    sends `null`). After any change the view lists roles and routes again. Each role that can run
    (`test` for now) gets a panel: text, *Run test role* → `run_role`, then each attempt
    (`role_attempt`) and each rejected answer with the schema errors (`role_rejected`) live, and at
    the end (`role_finished`) the output JSON in Mono, left to right, with the model used, attempts
    and tokens. One run at a time; `busy` and other errors show beside the button. The app only
    sends commands and draws replies: resolving, checking and writing settings files is the engine's.
  - **Rules**, in two layers (`list_rules`): **Defaults (all projects)**, your `NASAQ.md` and
    `policy.toml` beside the engine's `config.json` (scope `default`), and **This project**, its
    `NASAQ.md` (plus `AGENTS.md` / `CLAUDE.md` when present), `.nasaq/policy.toml` and the project
    file (scope `project`). Files are read with `read_rule` and saved with `write_rule`, with the
    scope. A project file that doesn't exist *Inherits defaults*: *Customise from defaults* copies
    your default (`write_rule` with `create: true, from: "default"`; disabled until the default
    exists) and *Start from scratch* uses the engine's starter. A project file that exists has
    *Use defaults instead*, which deletes it after a confirmation (`delete_rule`). A missing default
    has *Create from starter*. A project policy with `inherit = false` says it ignores your defaults.
    The engine checks permission rules when saving; a problem shows under the editor.
  - **Activity**: the folder's event log, live: the history comes from `events`, then
    `subscribe_events` pushes each new event (from this app, a terminal session or a stage run) until
    the view closes (`unsubscribe_events`); after an engine restart it subscribes again. Filter by kind.
    Activity, Board and Requests share one subscription, ended when the last of them closes.
  - **Notices**: on a tab other than the one it concerns, an approval, a finished request or a finished
    stage run shows a toast with *Open chat* / *Open board*. Successes close after 5 s; approvals and
    failures stay until dismissed, and an approval's toast goes when it is answered.
  - **Skills**: what `list_skills` returns.
  - **Toolchain**: the installed Hiraf (`list_hiraf`) with on/off, pins, removal, installs with a
    preview, MCP imports and tests, and each Hirfa's packages (`env`): *Packages ready* or *Packages
    not prepared* with the package names, *Prepare packages* (`prepare_hirfa_env` with its `id`,
    progress until the reply, then the list again), packages that didn't install as a warning, and
    the engine's error when preparing fails.
  - **Capabilities** (القدرات): what the skills can do and how.
    - **Privacy**: the `cloud` setting as *Never* (nothing leaves this computer), *Ask first* (NASAQ
      asks before sending data to a cloud service or model) or *Allow*, with the same *Defaults (all
      projects)* / *This project* switch as Settings, *Inherits: …* and *Use default*. The switch
      also decides where pins and ability models are saved.
    - **What the skills can do** (`list_capabilities`): one card per capability with its id, summary
      and effect (*Reads* or *Makes files*), the method that would run now with each step and where it
      runs (local, self-hosted, cloud), or *Can't run here* with each method's reason. *Show methods*
      lists every method (kind, where it runs, the model ability or connection it needs, a chain's
      steps) with *Pin* / *Unpin* (`set_setting pin.<capability>`; chain-only methods can't be
      pinned). The list is fetched again after any change.
    - **Connections** (`list_connections`): one card per service or MCP server with its docs line,
      a static connected mark (several can show at once, so no live dot) and its fields. Plain fields
      start with the saved value or the default; secret fields are masked and never filled in (the
      engine only says whether one is saved, and saving again needs it typed again). *Connect* /
      *Save changes* sends `add_connection`; *Remove* asks first and sends `remove_connection`. Both
      lists are fetched again afterwards, since what can run depends on the connections.
    - **Models for abilities**: `model.vision`, `model.image`, `model.text`, `model.embed`, each
      picked from the connected providers' models (the Roles menu), with *Use default* in the
      project and *Clear* in your defaults.
  - **Settings**:
    - **Defaults and this project** (`get_settings`, `set_setting`), with a switch between
      *Defaults (all projects)* and *This project*: the start mode, provider and model (picked from
      `list_models` of the provider in use), and for the project *Use my default permission rules*
      (`inherit_rules`). In *This project* each one shows *Inherits: <default>* with *Customise*, or
      the project's own value (marked *This project*) with *Use default* (`value: null`). A default
      mode can go back to the built-in one. Outside a project, its own provider and model are
      disabled with the reason; any error the engine returns shows under the setting. The files they
      are saved in are listed.
    - **Providers** (`list_providers`): *Make default* (`set_setting provider`, scope `default`),
      remove (`remove_provider`, after a confirmation: the engine deletes the key from the OS
      keychain) and *Connect provider* (the key field is masked).
    - **This session**: the model and permission mode the open session uses now.
    - Theme (Night, Day, System), language (English, العربية), engine path, *Restart engine*.
    - **Get started**: the same checklist for this project's engine; its fixes open the view in a
      tab (or go back to the projects for *Create a project*).
  - First run without a provider (`ready.connected` is false): paste an API key, then choose a model.
  - If the engine can't start or exits: what happened, the last lines it wrote to stderr, and
    *Restart engine*.
- Keys: **Ctrl+S** stop, **Ctrl+N** new conversation, **Ctrl+K** focus the composer,
  **Shift+Tab** cycle ask → auto → plan (bypass only when chosen in the mode menu or Settings),
  **Ctrl+W** close the tab, **Ctrl+Tab** / **Ctrl+Shift+Tab** next / previous tab, **Ctrl+J** hide or
  show the chat, **Ctrl+B** collapse or expand the start sidebar.
- Night is the default theme; Arabic lays everything out right to left. Colours, type, radius and
  spacing come from the brand theme; the fonts (IBM Plex Sans Arabic, IBM Plex Mono, SIL OFL) and
  icons are bundled.

Not yet: the rest of the canvas (pipeline.md §14: environment and execution nodes),
OS notifications, macOS.

## How it finds the engine

In this order, and Settings shows which one is used:

1. the path set in Settings (or *App settings* on the projects screen),
2. the `NASAQ_BIN` environment variable,
3. `nasaq.exe` (Windows) or `nasaq` (Linux) next to the desktop executable, so a release folder can
   ship both side by side,
4. `nasaq` on `PATH` (`cargo install --path apps/cli` puts it in `~/.cargo/bin`).

App settings (theme, language, engine path) are saved in `%APPDATA%\nasaq\desktop.json` on Windows
and `$XDG_CONFIG_HOME/nasaq/desktop.json` (default `~/.config/nasaq/desktop.json`) on Linux.

## Run in development

Needs the Flutter SDK with desktop support (exactly Flutter 3.47.8, pinned in `pubspec.yaml` and used by CI; change it there and in the lock file together when moving to a newer release). On Linux also
`clang cmake ninja-build pkg-config libgtk-3-dev`.

```powershell
cd apps\desktop
flutter pub get
flutter run -d windows
```

```bash
cd apps/desktop
flutter pub get
flutter run -d linux
```

### Without the real engine

`tool/fake_engine.dart` speaks the same protocol with canned answers: it streams text, keeps a task
list, asks one approval, runs fake tools (one fails), lists conversations, providers, models, skills
and events, pushes events after `subscribe_events`, lists roles and routes and resolves them like the
engine (project bindings in memory, global ones in `FAKE_NASAQ_HOME`; `set_role --scope project`
fails in a folder that isn't a registered project), runs `run_role test` with one rejected attempt
before the answer (text containing `fail` is rejected three times and fails), lists three
capabilities and two search connections and picks methods like the engine (connections, `cloud`,
pins and ability models in memory), lists stages and runs `dummy` in four steps
(`FAKE_NASAQ_STAGE_OUTCOME` = `done`, `needs_input`, `send_back` or `failed` picks the ending), reads
and writes rule files in two layers (your defaults in `FAKE_NASAQ_HOME/defaults`, the project's in
its folder; starters, copies from the default, removal and a rough policy check), keeps settings
(defaults in `FAKE_NASAQ_HOME/settings.json`, the project's in memory), removes providers for the run,
lists and previews the real folder (`list_dir`, `read_file`: `.git` skipped, `.gitignore` names
dimmed, secrets never read; `open_path` only logs), keeps two Hiraf in memory with their package
state and answers every Hiraf command (install from any source name with a preview, on/off, pins,
removal, `verify_hiraf`, `import_mcp`, `test_connection` after a moment), prepares packages in two
seconds per Hirfa, works out `setup_status` from the provider, packages, search connections and
projects, answers the intake commands from two requests and the planning commands from a plan
at rev 2 waiting at G1 (with two questions before planning REQ-0002) and the assignment commands
from MIMAR+ revs 1 and 2 for plan rev 1 (over the $5 cap with two options, one stale brick, one brick
no Hirfa can build, G2 waiting; the assigner runs again once G1 approves the live plan) and the
environment commands once G2 approves MIMAR+ (thirteen steps; Node fails once with a diagnosis and
passes on retry, Rust is a guided install, `FAKE_NASAQ_RUST=1` has it installed, the Supabase
connection needs its key from Connections, Postgres needs Docker; `FAKE_NASAQ_NO_DOCKER=1` has no
Docker, `FAKE_NASAQ_CONTAINER=1` has MIMAR+ ask for a container, which then blocks G3 with the
options), and the existing-project commands: a project with brick 1.1.1.2 building, one stale
assignment, Node drifted from `env.lock` and two uncommitted changes; REQ-0003, a hotfix that runs
to ready on the fast lane, and REQ-0004, a new feature whose delta conflicts with the building brick
and stops at G1; a history of fourteen moments. `FAKE_NASAQ_ADOPT=1` opens the folder as a
repository to adopt, and `FAKE_NASAQ_ADOPT_CONFLICT=1` has approving find it changed once
(`tool/fake_requests.dart`, `tool/fake_planning.dart`, `tool/fake_assign.dart`, `tool/fake_env.dart`
and `tool/fake_existing.dart`, the same code the tests use), keeps the layout
in `.nasaq/canvas/layout.json`, and implements `project list | new | add | remove`. A message containing `fail` fails,
`retry` shows a retry, `slow` streams slowly. Projects it creates live in `FAKE_NASAQ_HOME`
(default: the temp folder); `FAKE_NASAQ_DISCONNECTED=1` starts without a provider to show onboarding.

```powershell
dart compile exe tool/fake_engine.dart -o build/fake_nasaq.exe
$env:NASAQ_BIN = "$PWD\build\fake_nasaq.exe"; flutter run -d windows
```

```bash
dart compile exe tool/fake_engine.dart -o build/fake_nasaq
NASAQ_BIN=$PWD/build/fake_nasaq flutter run -d linux
```

`tool/drive_main.dart` is the app plus debug service extensions (`ext.nasaq.tapText`, `ext.nasaq.tap`,
`ext.nasaq.type`) so a script can click through it over the VM service and take screenshots with
`_flutter.screenshot`, without a mouse: `flutter run -d windows -t tool/drive_main.dart`.

## Checks

```bash
flutter analyze
flutter test
```

Tests cover parsing and encoding every protocol message, the session reducer (streaming, tools,
todos, approvals, queueing, history, events, live events and resubscribing, stage runs, debounced
layout saves, rules, errors, engine exit), engine lookup, the Markdown subset, and the workspace with
a fake engine (`test/fake_link.dart` answers the board, roles, rules and event commands like the engine): a
full request with an approval, Arabic right-to-left, onboarding, engine exit, keyboard shortcuts, the
Board (nodes from `stages`, *Run test stage*, live status, dragging saves the layout, details, Arabic,
Day), Roles (`test/roles_test.dart`: parsing lines captured from the real engine, the session's roles,
routes and role runs, cards from `roles`, *Change model* sending `set_role` / `set_route` with the
scope and refreshing, inline errors, the test panel's attempts, rejections and output, `busy`,
Arabic, Day), Rules in two layers (scoped `read_rule` / `write_rule`, *Customise from defaults*,
*Start from scratch*, *Use defaults instead* with its confirmation, engine errors inline), live
Activity, notices and the folder picker. `test/protocol_files_test.dart` parses `settings`, `rules`,
`dir` and `file` lines captured from `nasaq serve`; `test/editor_tabs_test.dart` covers the tab and
file-tree state; `test/editor_test.dart` the layout (sidebars swap in Arabic, Ctrl+J, small widths),
the explorer, preview and kept tabs, closing and cycling, the tab menu and every preview kind;
`test/settings_test.dart` inherit, override and reset, the model list, *Use my default permission
rules*, a folder that isn't a project, providers, and Arabic and Day; `test/capabilities_test.dart`
parses `capabilities` and `connections` lines captured from the engine, the list with effects, picks
and reasons, pin and unpin in both scopes, connecting and removing (secrets never shown again),
privacy in both scopes, ability models, a folder that isn't a project, and Arabic at two widths. `test/protocol_setup_test.dart` parses `setup_status`,
`hirfa_env_prepared` and the Hiraf `env` from engine lines and covers the checklist model;
`test/setup_test.dart` the home checklist (not ready, *Prepare now* with progress, a provider key,
hiding and showing it, a fix opening a project's view, an engine without `setup_status`, Arabic,
Day) and the one in Settings; `test/toolchain_test.dart` also the package state.
`test/protocol_intake_test.dart` parses `task`, `tasks`, `sources`, `source_text`, `source_hits`,
`source_updated` and `source_gate` (also with missing and odd fields), encodes the intake commands and
covers the intake model; `test/intake_test.dart` (over `test/fake_intake.dart`) the Requests list and
its refresh from events, the `submit_task` payload and progress, drops into the composer, the request
detail (flags, ignored lines, needs, low confidence), approving a read and `not_allowed`, paging and
searching a source, the G0 toast, board nodes from events and their layout, and Arabic and Day.
`test/protocol_plan_test.dart` parses every planning message (`plan`, `plan_questions`,
`plan_validation`, `plan_revisions`, `plan_diff`, `plan_edited`, `plan_proposal(s)`, `plan_gate`,
`planning_modes`; also with missing and odd fields) and encodes every planning command and patch op;
`test/plan_test.dart` (over `test/fake_plan.dart`) the tree from a realistic plan (Asas, every level,
badges, collapse, dependencies, outline), the side panel's fields and history, an edit's patch and a
refused edit, add / move / supersede, a proposal's diff accepted and rejected, revisions and compare,
the questions (answer, skip one, skip all), live progress and failure, every G1 decision and
`not_allowed`, the G1 notice, the request's and board's links to the plan, and Arabic.

## Packages

Rendering is UI, so it uses packages (all MIT or BSD):

| Package | For |
|---|---|
| `re_highlight` | syntax highlighting (a highlight.js port; colours mapped to brand tokens) |
| `markdown` | parsing Markdown (GitHub flavour); the app draws the tree itself |
| `pdfrx` | PDF pages through PDFium, on Windows and Linux |
| `url_launcher` | opening web links from Markdown in the browser |
| `flutter_svg` | icons and SVG previews |
| `file_selector`, `desktop_drop`, `pasteboard` | folder dialog, dropped and pasted files |

`pdfrx` bundles PDFium as a native asset; on Windows the build needs symbolic links, so turn on
Developer Mode (Settings → System → For developers) before the first `flutter build windows`.

## Build

```powershell
flutter build windows --release
# build\windows\x64\runner\Release\nasaq_desktop.exe (ship the whole Release folder)
```

```bash
flutter build linux --release
# build/linux/x64/release/bundle/nasaq_desktop (ship the whole bundle folder)
```

To ship the engine with the app, copy `nasaq.exe` / `nasaq` into that folder.

## Layout

```text
lib/
  main.dart, app.dart     settings load, MaterialApp with the brand theme and locale
  brand/                  copy of brand/flutter/nasaq_theme.dart (keep in step with brand/)
  engine/                 protocol.dart (typed messages and commands; protocol_intake.dart for Istilam,
                          protocol_plan.dart for Al-Mukhattit, protocol_assign.dart for Al-Muwazzi,
                          protocol_env.dart for Al-Muassis, protocol_existing.dart for existing
                          projects, adoption and the history),
                          engine_link.dart (interface,
                          reply routing by req), engine_process.dart (child process, engine lookup),
                          projects_cli.dart (nasaq project …)
  state/                  settings.dart, projects_model.dart, setup_model.dart, intake_model.dart (requests,
                          sources, G0 gates), plan_model.dart (plan, revisions, edits, proposals, G1),
                          assign_model.dart (MIMAR+, revisions, pins, options, stale, G2), env_model.dart
                          (detection, environment plan, journal, G3, apply, readiness), existing_model.dart (reconcile,
                          impact, flows, adoption), history_model.dart (timeline, state at a moment,
                          compare, facets and filters), workspace_session.dart (the reducer), chat_items.dart
  l10n/strings.dart       English and Arabic side by side
  ui/                     projects/, setup/ (the getting-started checklist), workspace/ (top bar, chat, composer, attachments, inspector, board, requests, plan, assignment, environment, roles,
                          activity, rules, skills, settings, onboarding, engine down), widgets/ (mark and live dot,
                          icons, Markdown, settings pickers)
assets/                   fonts (TTF), icons and the mark from brand/assets
tool/                     fake_engine.dart (with fake_requests.dart, fake_planning.dart, fake_assign.dart, fake_env.dart,
                          fake_existing.dart), drive_main.dart
test/                     unit and widget tests
```

## What it looks like

- **Projects**: the lockup at the start of the top bar with the language, theme and app-settings
  buttons at the end; a *Projects* title, *Create project* (Tea Green on Night, Pine on Day) beside
  *Open folder*; one card per project with a folder tile, the name, the path in Mono and
  "Opened 2 h ago".
- **Workspace**: a 200-wide rail (Chat, Board, Requests, Plan, Roles, Activity, Skills, Rules, Settings) on the start side, the
  conversation in the middle with the composer at the bottom, and the inspector (380 wide,
  collapsible) on the end side showing the selected tool step's output on Pitch Black, or on the
  Board the selected stage.
- **Board**: the canvas on `sunken` with a dot grid, stage cards (`surface`, `focus` outline when
  selected, gate as an `info` pill), curved edges with arrowheads, the minimap at the bottom end and
  one primary action, *Run test stage*.
- **Requests**: rows on `surface` with the id in Mono, status as a coloured pill (`warning` for
  *Needs you*, `success` for *Ready to plan*, `danger` for *Failed*); *New request* (or *Start intake*
  in the composer) is the one primary action. Ignored instructions sit in a `warning` box, the G0
  need under a `G0` pill, and its read button is the detail's one primary action.
- **Plan**: cards on `surface`; the canvas on `sunken` like the Board; Asas in `primarySoft` with a
  start-edge mark on everything under it; validator errors as `danger` badges and borders, warnings
  in `warning`; G1 waiting outlines its card in `warning`. *Start planning*, *Send answers and plan*,
  *Approve plan* and *Save changes* are each their region's one primary action; codes, paths and
  checks are Mono and stay left to right in Arabic.
- **Roles**: cards on `surface` with the source as a pill (`primarySoft` when set in a project or
  globally), skipped choices in `warning`, errors in `danger`, *Change model* as an outlined button;
  the routes in one card; the run panel's *Run test role* is its one primary action, the live dot
  shows while a run is going, and the output is a sunken Mono code block.
  In Arabic the rail moves to the right and the inspector to the left; code, paths and tool output
  stay left to right.
