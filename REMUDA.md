# remuda-core

This repository is [remuda](https://github.com/dev1antdev/remuda)'s own clone of
[herdr-core](https://github.com/herdrdev/herdr-core) (Apache-2.0), taken at its tag v0.1.21 and
following its releases since (v0.1.22 and v0.1.23 so far): the
terminal runtime remuda runs on the machines it manages. It is not part of Herdr, and Herdr does not
maintain it. Its owner, dev1antdev, does: where AGENTS.md says to ask the maintainer, ask the owner.

AGENTS.md and CONTRIBUTING.md hold here too. Where this file says otherwise, this file wins.

## What is different here

- **Pull requests and issues** go to this repository, never upstream: pass
  `--repo dev1antdev/remuda-core` to every `gh` command, since this clone also has an `upstream`
  remote and gh may pick it. The owner reviews and merges pull requests, squashed (an upstream merge
  is the one exception, below); no one else's approval is needed, and the owner agrees to behaviour
  changes.
- **Commits** keep upstream's lowercase conventional subject, may carry a body and may end with a
  `Co-Authored-By:` trailer for the agent that wrote them: AGENTS.md's "single line, no AI co-author
  lines" does not hold here.
- **Releases** are ours, on this repository's GitHub Releases, which `rc update`, the installers and
  `rc machine add` read. The owner runs `scripts/release X.Y.Z` on master: it sets the version, marks
  the API as released, pushes, waits for CI and tags `remuda-vX.Y.Z`, and
  `.github/workflows/remuda-release.yml` builds the five targets and publishes them. The version line
  is our own: it begins at 0.2.0, a patch for each of our releases, a minor for each upstream merge.
  macOS releases are signed by `scripts/remuda-mac-sign` with remuda-core's own self-signed
  code-signing certificate (no Apple Developer ID, no notarization): its SHA-1 is pinned in
  `crates/remuda-core/src/platform/macos_bundle.rs`, `distribution/install.sh` and the script.
  The certificate and its password live in this repository's `release` environment as
  `REMUDA_SIGNING_P12` (base64 .p12) and `REMUDA_SIGNING_PASSWORD`, which only `remuda-v*` tags
  may use; keep an offline backup of the key, since losing it means a new certificate and new
  pins. macOS keys the privacy access it gave to that certificate, so a permission survives
  later releases; PR and manual builds stay ad-hoc. Windows builds are unsigned. Upstream's
  `.github/workflows/release.yml` signs
  with Herdr's secrets and publishes to Herdr's servers: it stays disabled, never enable it; the
  justfile's `release-prepare` and `release-publish` are its recipes (a `v*` tag, a CHANGELOG entry):
  never run them. CHANGELOG.md is upstream's history; our release notes are GitHub's, from the pull
  requests. If `scripts/release` fails, run it again, after a fix on master too: once Cargo.toml says
  that version, it waits for HEAD's CI and tags HEAD, and it stops if the tag is on origin already;
  a flaky job is rerun first (`gh run rerun <run> --failed`, the run it names). If the publish fails, look before acting:
  `gh release view remuda-vX.Y.Z --repo dev1antdev/remuda-core --json isDraft,assets`; a draft is
  deleted (`gh release delete … --yes`, the tag stays) and the tag's whole run re-run, a published
  release is left as it is. Publishes wait for each other, and an older version published after a
  newer one is not made latest.
- **Names** are ours, never Herdr's: the binary `remuda-core` with the command `rc`, `RC_*`
  variables, our own socket and state paths, the bundle id `dev.mardeus.remuda-core`.
  `scripts/rebrand.sh` puts them in. The one name of theirs a terminal carries is
  `HC_TERMINAL_ID`, beside our own, for the programs that read it (`src/interop.rs`).
- **The API** differs from herdr-core's in names: the error kind `rc_missing` (theirs
  `hc_missing`), the `<rc …>` notes an agent is typed, and the `RC_*` variables; and in what we
  add, listed below (`terminal.keys`'s `now`, `terminal.attach`'s `keep_size`, `terminal.read`'s
  `format`, `events.subscribe`'s `output`, `terminal.send`'s `foreground`, `terminal.run`'s
  `literal`, every status word in `terminal.send`'s `if`, the record's `literal`, the foreground's
  `started_ms` and `started_since_boot`).

## Keeping upstream's fixes applying

- New behaviour goes into new methods in new files. Do not rewrite holder, restart or platform code,
  or the body of an existing method; when one has to change, change the fewest lines.
- Every upstream file we change is listed below with what changed: our record of the changes
  Apache-2.0 §4(b) asks us to state. A fix of upstream's ported before its tag is listed under
  "Ported ahead of a tag" instead (in "Taking upstream's changes").

### Upstream files we changed

- Every file upstream's names reach, renamed and moved by `scripts/rebrand.sh`, which also points
  CI's upgrade test at our `remuda-v*` tags. A file of ours that names upstream on purpose goes on
  the script's list of exclusions.
- `AGENTS.md`, `README.md`: one line each pointing here; README's Install names our installers.
- `scripts/install-local.sh`: makes the `rc` link only when no other `rc` is on PATH.
- Our releases' addresses and their check: `crates/remuda-core/src/releases.rs` (the GitHub layout,
  `latest/download` and `download/remuda-v<version>`), `distribution/install.sh` and `install.ps1`,
  `scripts/manifest`, the tests' fake releases, our certificate and the ad-hoc signature accepted in
  `platform/mod.rs`, `platform/macos_bundle.rs` and `install.sh` (which checks ours, or the identifier
  ad-hoc, before anything in the bundle runs, for any release address); `scripts/remuda-mac-sign` and
  the workflow's `release` environment pin and use that certificate; `docs/security.md` says so.
  `macos_bundle.rs` still tries Herdr's team first, upstream's lines kept as they are: no build of ours carries it.
- `distribution/macos-signing.md`: a line saying it describes upstream's release, not ours.
- `terminal.keys` takes `now` (`rc keys --now`): keys a person pressed in remuda go without the
  quiet pause after their typing, and past a `keys` call already waiting for that pause. They take no
  turn in the terminal's one input queue, only the write that keeps them out of an active send, keys
  sequence or history read (`type_in`'s `ahead` and the `writes` lock in `runtime.rs`, which
  `stitch.rs` takes too); `interrupt` goes the same way (`api/types.rs`, `input.rs`, `api.rs`, a line
  in `src/SKILL.md`, the generated docs and schema; the tests are ours, `tests/remuda.rs`). A core
  older than this on an added machine ignores `now` and waits as before.
- `terminal.attach` takes `keep_size`: a viewer that types but never claims control of the grid —
  attaching, typing, RESIZE and FOCUS leave the grid where it is, and when only such viewers are
  left it stays. It is a thin layer on upstream's claim model (the next bullet): `viewers.rs`'s
  `attach` keeps `claim` false for it, `touch` and `viewer_input` record its RESIZE and type its
  bytes without calling `apply_size`, and its `resize_notifications` is granted as to an observer,
  never with `size_control` (with which it is told the grid and never leads); with `observe` it is
  an observer. `api/types.rs`, `api.rs` with its `keep_size` feature in hello, `remote/viewers.rs`
  calling our `remote/remuda.rs`, which refuses it towards a core without that feature and holds
  its test; a reattach that any core on the path refuses as `needs_update` now ends after the
  queued output with that error as its CLOSE reason, and the refusal sits on upstream's per-key
  loop (v0.1.22), which reads each `Relayed` again under the lock before the call, as our test's
  literal does with its `terminal`, `active_at` and `size_pending`, `remote.rs` declaring that
  module, a paragraph in `schema/README.md`, the generated schema, `keep_size: false` in the
  `AttachRequest` literals of `src/runtime/tests.rs` and `src/viewers/tests.rs`; the tests are
  ours, in `tests/remuda.rs`.
- Upstream's size control and claim model, hand-ported ahead of the tag that carries them (469c7c3
  "stream terminal size and control changes" and 659a754 "keep terminal size when viewers detach",
  both on upstream master after v0.1.23): an active attach, typing, RESIZE or entering focus claims
  control of the grid and display facts, a detach leaves the applied grid and facts, a leader
  leaving leaves control vacant and nothing falls back to the headless size any more; ordered
  SIZE_CONTROL notices (kind 7), `size_control` in hello and attach, `FACTS.size`, the record's
  private `sized`, `geometry_owed` in `relay.rs`, the paint's reflow for a negotiated viewer, the
  relay's `negotiate_size` and `size_control_lost` (`viewers.rs`, `relay.rs`, `wire.rs`,
  `terminals.rs`, `api.rs`, `api/types.rs`, `api/run.rs`, `config.rs`, `runtime.rs`,
  `remote.rs`, `remote/viewers.rs`, `stitch.rs`, `schema/README.md`, the generated schema and
  `docs/commands.md`; their tests in `tests/m2.rs`, `tests/resize_compat.rs`, `tests/remote.rs`,
  `tests/viewer_activity.rs`, `tests/common/framed.rs`, `src/remote/tests.rs`,
  `src/terminals.rs`, `ghostty-vt/src/tests.rs`, `wire.rs`). At the merge of that tag: take
  upstream's side of their hunks and keep ours on top — `keep_size`'s gate in `viewers.rs`,
  `ghostty-vt/src/lib.rs`'s `paint_with` (`wrap`, `primary`; upstream's `paint_with_reflow` calls
  it), `viewers.rs`'s `first_paint` (its `wrap` param with `paint::within` and `primary`),
  `Viewer::knows_the_grid`'s `size_control`, and `wire.rs`'s `now` (the next bullet). 0c5908c
  (DSR `0n` behind an image query), between them upstream, is not taken.
- `terminal.read` takes `format: "vt"` (`rc read --format vt`): a live terminal's rows with their
  colors as SGR, each starting with a style reset, history above the screen on the main screen
  only (a full-screen program is not scrolled for it), as many of the newest rows as the caller asks
  for while their JSON fits half a frame (8 MiB) and at most 5000 of them, which is as far as a
  client's find asks: a page's find reads deeper than its own rows, and `complete` says only that
  rows were really dropped — read off the terminal's `scrolled` counter, rows its output pushed into
  the history (what the history grew by, and one for a write that left it no larger: a wrapped line
  with no line break counts too, where `printed` counting line breaks saw nothing); a finished terminal answers
  its plain text. **A read is worked out on a blocking thread, its lock held only for the screen's
  snapshot** (`runtime.rs`'s `screen_bytes`, one call into libghostty; `restored` rebuilds it
  outside): the core's runtime runs its tasks on one thread, so a deep history formatted there
  would hold every other terminal's input and output for as long as it took (in `api.rs`'s
  `terminal_read`, plain text through `plain_read` the same; `TestADeepReadLeavesTheOtherTerminalsAnswering`).
  A core older than this on an added machine still stops at 1000 rows and calls the
  read incomplete whenever more are asked. The rows are encoded cell by cell from
  libghostty-vt's cell styles (its formatter drops a blank cell's background), a row walked along
  its page from its first cell; the underline color is left out. Ours: `ghostty-vt/src/styled.rs` (`styled_screen`, `styled_history`, with their
  tests) and `remuda-core/src/styled.rs` (`ReadFormat`, the read and its budget, `rc read`'s notes
  on stderr for vt); in upstream's files `mod styled;` in `ghostty-vt/src/lib.rs`,
  `pub mod styled;` in `lib.rs`, the param in `api/types.rs`, its branch in `api.rs`, the default
  in `api/run.rs`, the print call in `cli.rs`, the generated docs and schema; the other tests are
  ours, in `tests/remuda.rs`. A core
  older than this on an added machine ignores `format` and answers plain text (no row starts with
  `ESC[0m`).
- A **reply is one frame** (`rpc.rs`'s `reply_bytes`, `MAX_REQUEST_ID`): one larger than `wire::MAX_PAYLOAD`
  is answered instead by the `too_large` error, so a big result never ends a connection, and a request whose
  id is longer than 1024 bytes of JSON is refused before dispatch (`invalid_request`, with a null id) — an id
  comes back whole in its reply, so a request of megabytes used to make its own reply past the frame and the
  receiver dropped the line (`an_id_too_long_for_a_reply_is_an_error_not_a_broken_connection`). Ours: in
  upstream's `rpc.rs` the bound and the id length, in `server.rs` the check before dispatch and the two
  writes — one framed, one plain — that go through it.
- `events.subscribe` takes `output` watches (`output_watches` in hello's features): each row that
  comes into a watch's last rows of a terminal here matching its substring or regex (the `regex`
  crate, Unicode `\d` and `\w`) is an `output` event carrying the row's `pos`, its place in the
  terminal's history and screen (the same text at another place is another row), the rows already
  there `fresh`; at most 256
  watches, 1 to 200 rows, 4 KB a pattern, 256 bytes an id; rows seen wait in their watch's queue
  and are told in turn across watches, 256 events (1 MB) a look; what still waits past 1000 rows
  or 64 KB loses its oldest (never its newest), counted as `lost` on the next row told; a row over
  64 KB is told as the 64 KB around what matched, with `cut`; a terminal without a live screen (finished, or kept between shells) is read from
  its snapshot, restored once a look on a blocking thread — the lock is held only to choose what each watch reads and again to tell what
  it found (`watches.rs`'s `look`; `an_output_watch_on_a_finished_deep_terminal_leaves_the_others_typing`); `invalid_regex` names the
  watch; a terminal on another machine is refused. Ours: `remuda-core/src/watches.rs` (the watches, a task per subscription
  looking every 250 ms at the terminals that printed) and `recent_rows` in
  `ghostty-vt/src/styled.rs` (the last rows' text with soft wraps joined, as `plain_text` reads it);
  in upstream's files `#[derive(Clone)]` on `Sink` in `events.rs`, the param in `api/types.rs`, the compile and
  start in `api.rs`'s `events_subscribe` with its errors, description and the feature,
  `pub mod watches;` in `lib.rs`, `regex` in `remuda-core/Cargo.toml` and `Cargo.lock`, the
  regenerated `THIRD-PARTY-NOTICES` and schema, the `output` row and a paragraph in
  `schema/README.md`; the tests are ours, in `watches.rs`,
  `styled.rs` and `tests/remuda.rs`.
- `events.subscribe` refuses a call whose framed connection is already gone: detaching the whole
  connection marks it ended under the state lock, so a call still in flight sees it and registers
  nothing — no subscription, no heartbeat, no watches (`wire.rs`'s `Conn::end`, `viewers.rs`'s
  `detach`, `api.rs`'s `events_subscribe`; the test is in `api.rs`).
- `terminal.send` takes `foreground` (API only, no CLI flag; `send_foreground` in hello's features):
  it types only while that process group leads the terminal — refused as `status_mismatch` when the
  last look already saw another, then looked at afresh before the paste (refused `status_mismatch`,
  nothing typed, or `cancelled` if the caller left) and again before Enter (refused `not_submitted`,
  its Enter held back) — so an agent that left while the send waited for a person's draft never has
  its message run by the shell behind it; a relay refuses the field towards a core without the
  feature (`needs_update`). Ours: `remuda-core/src/front.rs` (`send_for`, `guard`, `last_seen`,
  `submit`, `in_front`, `ask`, `Asked`, `answering`, `link_ended`, `linked`, with their tests) and
  `refused` with the shared `older` in `remote/remuda.rs` (with its test); in
  upstream's files the `Front` and `Submit` steps and their arms in `input.rs`'s `type_in` (a
  refusal still ends the step's turn and hands the person's held keys over; the Enter is checked
  under the lock it is written under, blocked first unless `force`, then the `if` word),
  `send_message` made `pub(crate)` with a
  `front` param and its check in the prepare closure (`send` and `send_first_task` pass `None`),
  `Core::foreground` asking through `front::ask` (the request sent and its lookup noted with the
  holder asked, under one lock; none without a link) and the import it no longer uses; in
  `runtime.rs` the waiting lookups typed `front::Asked`, a reply answering only the oldest lookup
  asked of its holder (`front::answering`, where it answered every lookup waiting) and a holder's
  ended link dropping its lookups (`front::link_ended`), a command read after a newer core's hello
  getting no reply, so a look is never an earlier sample (ours in `holder.rs`'s `FOREGROUND` arm
  until upstream's fair output, below, whose check before every command in `commands` does it now,
  for `FOREGROUND` as for any command, so `holder.rs` keeps no line of ours for it); `own_replies`
  in `holder_proto.rs`'s `Welcome` (true in `holder.rs`, `false` in the four literals of
  `runtime/tests.rs`), noted per holder in `State.own_replies` by
  `front::linked` where `runtime.rs` keeps a new link, and a guarded send refused as `needs_update`
  on a terminal whose holder lacks it (a holder kept across `rc update`), each of its looks asking
  only such a holder (`front::ask` with `trusted`); the param in `api/types.rs`, `send_for` with its
  description, the `not_submitted` and `needs_update` errors and the feature in `api.rs`, the two
  refusal calls in `remote/run.rs`'s `forward_once` (where upstream moved it in v0.1.22) and
  `remote.rs`'s relay, `mod front;` in `lib.rs`, a paragraph in `schema/README.md`, the
  generated schema; the end-to-end test is ours, in `tests/remuda.rs`.
- `terminal.run` takes `literal` (API only, no CLI flag: the CLI says no hello, so it could not tell
  whether the core takes it; `run_literal` in hello's features): argv starts as it is, no template
  looked up by its first word and no first message sent, so a program named like a template runs
  itself and a missing one is `spawn_failed`; it needs argv (`invalid_params` with `line` or with
  neither); a relay to an added machine checks it as that core would (`invalid_params`) and refuses it
  towards a core without the feature (`needs_update`), which would start the template instead (a core
  that added us is never asked to run, upstream's rule). remuda lays a scene's pane command out with
  it. Ours: `refused`'s `terminal.run` arm and `literal_invalid` in `remote/remuda.rs` (with their
  tests and `test_core`, which the keep-size test now shares); in upstream's files the param in
  `api/types.rs`, the check and the template lookup skipped in `api/run.rs`, the description, the
  `needs_update` error and the feature in `api.rs`, a paragraph in `schema/README.md` under a section
  of its own, "Call options newer cores add", before Events (the `foreground` paragraph moved there
  too), the generated schema; the end-to-end tests are ours, in `tests/remuda.rs`.
- `terminal.send`'s `if` (`rc send --if`) takes every status word a program reports, `done`,
  `blocked` and `error` besides `idle` and `working` (`send_if_any_status` in hello's features): a
  send for a program at rest whose status moved while it waited for a person's draft, or by the time
  its paste is written (checked under the lock it is written under, after any `foreground` look), is
  refused as `status_mismatch`, nothing typed, rather than land in the turn that person started
  (`blocked` keeps its own refusal first, unless `force`). An older core refuses the newer words as `invalid_params`, nothing typed, and a relay
  refuses them the same way, with the update in its hint, towards the core that would type when it
  lacks the feature (the kind kept, since remuda reads `invalid_params` as an older core). Ours:
  `refused`'s `if` arm in `remote/remuda.rs`, and `conditional`, `paste_if` and `still` in
  `front.rs` (with their tests); in upstream's files the three variants and a doc line on
  `IdleOrWorking` in `api/types.rs` (its name kept, so upstream's lines still apply), the `Paste`
  step and its arm in `input.rs`'s `type_in` with the line in `send_message` that makes a send's
  paste one, the feature in `api.rs`, a paragraph in `schema/README.md`, the generated docs and
  schema; the end-to-end tests are ours, in `tests/remuda.rs`.
- A terminal's record carries `literal` (`literal_record` in hello's features): true for a terminal
  a `literal` run started, false for any other and once keep's shell has started in place of that
  program (true still while it waits for that shell, through a failed replacement, or has finished:
  `pid` and `reason` say whether anything runs), so remuda tells a scene pane's command (a shell's
  `sh -c '…'` too) from the shell a reboot gives that pane, whatever their argv; a record a core
  without the feature wrote has none, also once an update adopts it (unknown, never false), so
  remuda runs `literal` only on a core with both features and reads a missing one as unknown. In upstream's files the field in `terminals.rs`'s `Terminal` and
  `NewTerminal` with its line in `Registry::create`, `literal: p.literal` in `api/run.rs`, its
  reset in `runtime.rs`'s `spawn_result` for a spawn ending a loss (a `reason` other than
  `spawn_pending`, the adoption after a core crash included), the feature in `api.rs`, a paragraph
  in `schema/README.md`'s Events after keep's, the generated schema; the tests are ours, in
  `tests/remuda.rs`.
- A terminal's `foreground` carries `started_ms` (`foreground_started` in hello's features): when
  that process was created, unix ms, a floor, as the OS records it (Linux `/proc/<pid>/stat`'s
  start after the boot time, `/proc/stat`'s whole second with the fraction the clocks tell (the
  real clock read between two looks at the time since boot a millisecond apart at most,
  `bracketed`), kept until either moves past a reading's jitter, so its second is ps's
  `lstart` or the next, and a step moves it as it moves ps's, the core telling each foreground
  again once; macOS `proc_pidinfo`'s BSD info; Windows `GetProcessTimes`), read between two of the
  holder's answers naming that process group, its start before and after the rest, and on Unix
  only for a process of the terminal's session (`getsid`, its program being its session's
  leader), a look where either moved or that found another terminal's process telling none; so
  remuda tells the process the core saw from a later one given its pid before it reads that
  process's session. Ours: `remuda-core/src/started.rs` (`of`, `boot_ms`, `bracketed`, `settle`,
  `in_session`, `Program` and `Core::foreground_now`, with their tests); in upstream's files the field and
  its literals in `foreground.rs`, which hold `..Default::default()` since `started_since_boot`
  (below), `watch_foreground` calling `foreground_now` where it asked the holder and read `about`, and
  keeping its look only while the terminal's program is the one it was read under (`Program`: its
  pid and which of the core's spawns started it, counted in memory and never back, so a `lost` or
  a restart meanwhile, the same pid's too whatever the clock says, leaves it for the next look),
  `spawn_result` in `runtime.rs` noting each spawn (`crate::started::spawned`) and `Core::remove`
  forgetting it (`crate::started::forget`),
  `pub mod started;` in `lib.rs`, the feature in `api.rs`, the `foreground` row and a section of
  its own, "Fields newer cores add", in `schema/README.md`, the generated schema; the end-to-end
  test is ours, in `tests/remuda.rs`.
- A terminal's `foreground` carries `started_since_boot` on Linux (`foreground_since_boot` in
  hello's features): that process's start as its boot counts it, `{boot_id, time_ns, ticks}`
  (`/proc/sys/kernel/random/boot_id` through `platform::boot_id`, which the restart reads too, the
  core's own time namespace from `/proc/self/ns/time`, whose boot-time offset Linux adds to the
  ticks a reader sees — none told when that link cannot be read — and `/proc/<pid>/stat`'s
  starttime), which no step
  of the wall clock moves, so a process born as much later as the clock went back is not taken for
  the one before, as `started_ms` alone would take it; read with `started_ms`, the look kept only
  while both are the same before and after it; absent on macOS and Windows, whose `started_ms` is
  the creation the OS stored, which no later step moves, though a step back between two births
  still gives both one `started_ms` there (a known limit, said in `schema/README.md`). Ours:
  `SinceBoot`, `since_boot` and `start_ticks` (which `of` now reads through) in
  `remuda-core/src/started.rs` with their test, `foreground_now` there reading it, and
  `impl Default for Foreground` there; in upstream's files the field, and `..Default::default()`
  in place of `started_ms: None` in the three `about`s of `foreground.rs` and its test's literal, so
  a later field of ours touches none of them (rustfmt lays the test's `root` literal out a field a
  line, 123 columns being past the width, so that whole literal is ours), the feature in `api.rs`,
  the `foreground` row and a paragraph in `schema/README.md`'s "Fields newer cores add", the
  generated schema; the end-to-end test is ours, in `tests/remuda.rs`.
- `terminal.attach`'s first paint is bounded by the stream's queue: `first_paint` asks our
  `paint::within` (`remuda-core/src/paint.rs`) for the newest history rows that fit
  `wire::MAX_PENDING` (4 MiB of pending DATA), the oldest cut, so the screen and the state always go
  with it; and `history` itself is taken at most as far as the rows the painter replays
  (`kept_history_rows` and `primary_screen`, ours in `ghostty-vt/src/styled.rs`: the primary screen,
  restored once, which a full-screen program hides, so a client's number can neither wrap the painter's
  `u32` nor make the cut search rows that are not there) — a paint past the queue
  was dropped whole and the attach never checked, so a densely coloured history left a viewer blank.
  A screen that alone passes the queue still cannot be sent: there is no history left to cut. A first
  paint with history is worked out off the core's lock: under the lock `Core::attach` takes the
  screen's snapshot (`Core::screen_bytes`) and the state after the screen (`state_tail`), opens the
  channel on pause holding its place for the paint (`wire.rs`'s `hold_first_paint`), then
  `terminal_attach` restores the copy with continuation tracking kept
  (`restore_retaining_continuation` in `ghostty-vt/src/lib.rs`, which sets libghostty's decoder
  options to retain it, so the copy's paint ends with the unfinished sequence as the live screen's
  would) and runs `paint::fitting` on a blocking thread. The finished paint goes ahead of the live
  bytes the channel queued meanwhile (`put_first_paint`; a size marker queued since moves past it as
  queued bytes would), or is dropped exactly where a paint queued at attach would have been: a
  `repaint` (a notified resize) or a queue overflow clears the hold, and a paint that with the
  waiting bytes is past `MAX_PENDING`, or none at all (a snapshot that does not restore, a failed
  task: one stderr line names the terminal), drops the backlog as an overflow does and gets a
  repaint of the screen as it stands (history 0, its viewer's own size-control slot, its
  `recover_paint` markup). A paint with no history is still made under the lock, with no snapshot.
  Ours: `paint.rs` (`fitting`, `First`, `Pending`, `begin`, `place_first_paint`, their tests) with
  `viewers.rs`'s `first_paint`, and `paint_with` in `ghostty-vt/src/lib.rs` (the prepared primary
  above goes in, so a candidate restores nothing; upstream's `reflow` flag sits beside our `wrap`,
  `fitting` carrying the viewer's `size_control`); in upstream's files `paint` delegating to
  `paint_with_reflow` and `mod paint;` in `lib.rs`; `viewers.rs`'s `Core::attach` (painted or held
  with `paint::begin`, returning the pending paint, `pub(crate)`), `paint_state` split with
  `state_tail` and `with_state`; `wire.rs`'s held-stream fields, the hold methods and a line each
  in `repaint` and `data`; `api.rs`'s `terminal_attach` waiting for the paint off the lock and
  placing it; the attach call sites in `runtime/tests.rs` and `viewers/tests.rs`; the `history`
  param, the generated schema and `docs/commands.md`, one paragraph in `schema/README.md`; the
  ghostty-vt decoder option declarations and `restore_retaining_continuation` in `lib.rs` with its
  test in `tests.rs`; the tests are ours, in `paint.rs`, `wire.rs` and `tests/remuda.rs` (another
  terminal's key echo during a dense first paint). A core older than this on an added machine still
  drops the paint whole, so a blank viewer there means an update.
- The paint keeps the rows a program soft-wrapped: `paint_with` joins them (`unwrap`, the row's width written
  out) so a client's own find crosses a word broken at the wrap — in the history, on the screen and in
  `replay` — and leaves them as rows where the grid forbids it: a row whose wrap flag and the row below it
  disagree, or that holds no text (the formatter writes a blank row no cells, so its one break would stand
  for two rows), a wrap a wide character forces (the guard that keeps a client without Unicode 11 widths from
  re-wrapping the row elsewhere), a client whose own width is not the grid and that was not told it before
  the paint, and a history block ending on such a spacer (the formatter moves that end onto the glyph below,
  which the screen would then paint twice). A client that draws joined rows counts a cell's width as we do,
  a promise `schema/README.md` makes and remuda keeps with xterm's Unicode 11 widths. Autowrap off is the
  program's, but the rows are drawn while it is on, a joined row continuing only by wrapping: it goes back
  after the last cell. Ours: `ghostty-vt/src/wrap.rs`
  (`joins_wraps`, `ends_on_a_spacer_head`, `ALL_ROWS`, with their tests), `viewers.rs`'s
  `Viewer::knows_the_grid` with `wraps_join`, and inside upstream's `paint_with` the `wrap` gates
  beside its `reflow` (with `reflow`, upstream's `paint_with_reflow` is byte for byte the paint;
  without it the `wrap` is ours as before; `paint` is upstream's own and no longer joins); in
  upstream's files the `trim` line in `format_with`, `continues_wrap` and `cell_size` with the two
  FFI row declarations, `mod wrap;`, and `paint_with`/`paint_with_reflow` in `ghostty-vt/src/lib.rs`,
  and a sentence in `schema/README.md`'s attach paragraph, where a viewer applies a paint at the grid
  it set or was told. A core older than this on an added machine still paints a soft-wrapped row as
  two lines.
- A relayed resize with no output ahead of it goes at once: `wire.rs`'s `Outbox` keeps our `now`
  beside upstream's `markers` -- a RESIZE `size_marker` with nothing pending is due as soon as the
  stream can send and before its CLOSE, where upstream held it for credit; SIZE_CONTROL notices
  follow upstream's rule (`remote.rs`'s relayed RESIZE was the #29 stall; ours: `Stream.now`,
  `size_marker`, `next_frame` and our tests in `wire.rs`).
- The styled read joins on request: `styled_screen_joined` and `styled_history_joined` (ours,
  `ghostty-vt/src/styled.rs`) join a row that continues the wrap above it (`continues_previous` in `wrap.rs`);
  `terminal.read` takes `join` (API only, no CLI flag) and joins the rows when it is set, so a find crosses a
  word the program wrapped on the screen and in the history — the adapter's `PaneRecent` asks for it for the
  page's find over the scrollback. Without it the read is the physical rows it always was.
- Every terminal carries herdr-core's `HC_TERMINAL_ID` beside `RC_TERMINAL_ID`, the same address, for a
  program that knows only that name: Codex CLI forwards its copies through OSC 52 when it is set and non-empty
  (openai/codex #65898), so a copy in a Codex pane on another machine reaches the viewer's clipboard. The name is
  upstream's on purpose, as `TERM_PROGRAM=ghostty` is, and it sits in a file of ours that `rebrand.sh` leaves out.
  Ours: `remuda-core/src/interop.rs` (`UPSTREAM_TERMINAL_ID`, `mark`, the unit tests and the rebrand tripwire)
  and the end-to-end test in `tests/remuda.rs`; in upstream's files the `mark` line in `api/run.rs`'s
  `terminal_env` (a first spawn and keep's replacement shell both pass through it) and `pub mod interop;` in
  `lib.rs`; the exclusion in `scripts/rebrand.sh`.
- `crates/remuda-core/src/sweep.rs`'s tests: `members_settled` wants a process found on three reads
  25 ms apart, since macOS's python3 is a stub that execs the developer directory's python3 and then
  the framework's Python, each image readable for a few milliseconds with none at all in between; a
  sweep called on a lone sighting of such an image found nothing to end, and the test then waited out
  the sleeper's 30 s. The end the test waits for is bounded at 2 s, so a miss fails at once.
- Windows state files are this account's alone: `platform/windows.rs`'s `private_file` and
  `open_state_temp` set a DACL of the owner and SYSTEM, protected from the directory's inherited
  ACEs (`restrict`), where upstream leaves them inherited; a file that cannot be restricted is
  removed. `paths.rs` keeps only its test of the state temp.
- The hints and help say how to start our core, not Herdr's: `platform/windows.rs`,
  `platform/windows_session.rs`, `platform/macos_session.rs`, `cli/server.rs`'s `--fresh` help and
  its line about this shell's environment, `src/SKILL.md`'s Windows conflict, macOS login and
  `--fresh` sentences, `docs/machines.md`'s add-machine note, and `skills/remuda-core/SKILL.md`,
  which no longer offers Herdr's window or mods; `tests/windows.rs` checks the new Windows hint.
  The line on macOS privacy keeps naming Herdr.app, the app whose grants do not transfer.
- Upstream's `8789776` ("fix(windows): report win32 input mode so codex preserves pasted messages",
  after v0.1.23), taken before its tag: on Windows a program's `CSI ? 9001 $ p` is answered set or
  reset (`;1$y`, `;2$y`) by the mode its output last asked for, in output order, where libghostty
  answers not recognized and Codex then lost pasted messages. Upstream's lines as they are in
  `ghostty-vt/src/lib.rs` (`replace_response`), `platform/mod.rs` (`CONPTY`), `relay.rs`
  (`win32_input` a `bool`, `feed_pty`, its two tests), `runtime.rs` (upstream's `runtime/holders.rs`)
  and `viewers.rs`'s `output`; ours: the `scrolled` count there writes through upstream's `terminal`,
  and the tests call our two-argument `take_replies`. At the merge of the tag that carries it, take
  upstream's side of those hunks, keep our `scrolled` line on `terminal`, and drop this entry.
- Holder discovery (upstream's `platform::holder_endpoints`, ported from herdr-core #534 before its
  release): a holder directory that cannot be listed is an error on Unix too — `unix.rs`'s
  `holder_endpoints` reads `read_dir(dir)?` where upstream drops the error into an empty list — and
  `runtime.rs`'s `attach_all` answers any discovery error, on both platforms, by leaving the
  terminals pending (`core: cannot list holder sockets`) where upstream stops the core's start;
  the test is ours, in `unix.rs`. #534's guard against a core endpoint named like a holder
  (`take_over` skipping it) comes with the upstream tag that brings its `BufReader`.
- Upstream's fair holder output (herdr-core 8519dde, #577: a bounded queue per terminal, drained
  in 8 KiB turns in turn) is taken by hand ahead of the tag that carries it: `holder.rs` and
  `holder/output.rs` are upstream's (our `FOREGROUND` guard went with its per-command check,
  `terminal.send`'s `foreground` above), `runtime/holders.rs`'s `BufReader` lines sit in our
  `runtime.rs`, the two Windows tests `tests/windows/restart.rs` adds sit in our `tests/windows.rs`
  after `restart_and_a_core_crash_keep_terminals_and_stop_leaves_nothing`, and `tests/common/holder.rs`
  and `tests/holder_output.rs` are added, with `m1.rs`'s raw-holder helpers moved there. At the
  merge of the tag that carries it, take upstream's side of those lines.

## Taking upstream's changes

For each upstream release tag, on a branch of its own, as one chain so nothing merges into the
wrong branch when a step fails. The merge stops before committing, even when it is clean, so the
rename goes into the merge commit:

```sh
git fetch origin && git fetch upstream tag vX.Y.Z --no-tags &&
  git switch -c upstream-vX.Y.Z origin/master &&
  git merge --no-ff --no-commit vX.Y.Z
```

When `upstream-vX.Y.Z` already exists (a sync begun before), do not run the chain again: switch to
that branch, check `git branch --show-current` names it, and go on from where it stopped.

Most conflicts are only the rename. In a file that carries nothing of ours but the rename, take
upstream's side: `git checkout --theirs -- <file> && git add -- <file>`. A modify/delete at an old
path (git did not see the rename) is upstream's copy over ours:
`git checkout --theirs -- <old path> && git add -- <old path> && git mv -f <old path> <new path>`.
A "file location" conflict needs only `git add` of the file where git put it. In a file with
changes of ours beyond the rename, keep upstream's change and apply ours on top of it, never taking
our side of a whole hunk or file (`-X ours`, `checkout --ours`), then `git add` it. A hunk of a
commit listed under "Ported ahead of a tag" is upstream's already: take upstream's side of it,
wherever upstream put it.

When `git ls-files -u` prints nothing, put our version line back (the one exception to the rule
above: our `version` in `crates/remuda-core/Cargo.toml` and our `schema/released.openrpc.json`, both
from the pre-merge HEAD, whether git merged them or not), rename, stage, look, and commit the merge:

```sh
v=$(git show HEAD:crates/remuda-core/Cargo.toml | sed -n 's/^version = "\(.*\)"/\1/p') &&
  sed -i.bak "s/^version = \".*\"/version = \"$v\"/" crates/remuda-core/Cargo.toml &&
  rm crates/remuda-core/Cargo.toml.bak && git checkout HEAD -- schema/released.openrpc.json &&
  scripts/rebrand.sh && git add -A && git diff --cached --stat &&
  git commit -m "chore: merge upstream vX.Y.Z"
```

The script stops, naming them, when a file still has a copy at both its old and its new place, and
regenerates `Cargo.lock`; the next `scripts/release` takes the next minor. Update the list above if
the files we change moved, take off "Ported ahead of a tag" each line whose commit the tag carries
(`git merge-base --is-ancestor <commit> vX.Y.Z` succeeds), and bring any change upstream made to the
build job of
`.github/workflows/release.yml` into ours, `remuda-release.yml`. This must print nothing:
`git grep -n releases.herdr.dev -- ':!.github/workflows/release.yml' ':!CHANGELOG.md' ':!REMUDA.md'
':!crates/remuda-core/tests/distribution.rs'`. Run `just check` and `just docs-check`, open a pull
request to `master` and merge it with a merge commit, never squashed or rebased: a squash drops
their history, and the next merge conflicts on the same lines again.

```sh
gh pr merge <n> --repo dev1antdev/remuda-core --merge --subject "chore: merge upstream vX.Y.Z (#<n>)"
```

CI green, then our release. Origin already holds upstream's tags up to v0.1.21 from the clone; push
no more of them (never `git push --tags`): branches and our `remuda-v*` tags only.

### Ported ahead of a tag

A fix remuda needs before upstream tags it is ported by hand, one pull request a fix, keeping
upstream's lines as they are but for the rename, so the tag's merge resolves it to upstream's side.
A hunk upstream put in a file we do not have yet goes into the file it came from (one of
`runtime/holders.rs` into `runtime.rs`, which upstream split after v0.1.23). The pull request adds a
line here: the upstream commit, what it fixes, the pull request, and where its lines differ from
upstream's. This list is our record of those changes under Apache-2.0 §4(b) too; the merge of the
tag that carries a commit takes its line off.

- `74d904e` "fix: treat rootless blocked child status records as blocked" (#44): a blocked child
  status record counts as blocked while the terminal's root record has not reported, so a startup
  dialog refuses a send, ends waits, notes and news, and shows in `ls`. Its lines as they are but
  for the rename, except `notes.rs`'s `note` keeps our three parameters and `tests/m7.rs` keeps
  both tests; ours: `front.rs`'s `paste_if` and the `Submit` arm of `input.rs`'s `type_in` check
  `status::active`, a clause in `src/SKILL.md`, and the end-to-end test in `tests/remuda.rs`.
- `1bd90b3` (herdr-core #386): on Linux, when reading a foreground process's folder is denied
  (`/proc/<pid>/cwd`), `foreground.cwd` falls back to the terminal's latest valid local OSC 7
  report; the OS folder still wins when readable. Ported in #46. Differs from upstream in: our
  `watch_foreground` hands `foreground_now` (`started.rs`, which takes the facts read as a closure)
  upstream's `about` call with its report closure, where upstream calls `about` in its loop; the
  README paragraph sits after our output-watch paragraphs, before the one upstream puts it before;
  our older manual (`src/SKILL.md`) gets upstream's last sentence only. Upstream's files as theirs:
  `foreground.rs` (`read_process_cwd`, `reported_directory`, `about`'s `reported_cwd`), `DATA_PWD`
  and `reported_pwd` in `ghostty-vt/src/lib.rs`, the test in `tests/foreground.rs`, the paragraph in
  `schema/README.md`, the generated schema.
- `e2feb90` "feat: add sandbox tcp/proxy/ca support, --hidden flag, and short-ttl ticket fix": its
  two accept-loop hunks, and nothing else: an accept error no longer ends the core (`server.rs`) or
  the holder with every terminal it holds (`holder.rs`): it is logged (`core: accept failed: …`,
  `holder: accept failed: …`), waited out 25 ms, and the next accept goes on. Ported in #52. Its
  lines as they are but for the rename; the holder hunk replaces our #29 arm for `Interrupted |
  ConnectionAborted`. The rest of the commit (sandbox tcp/proxy/ca, `--hidden`, the ticket ttl,
  `supports_half_close`, `CORE_INPUTS`) is not taken. Ours: the tests in `tests/nofile.rs` (a core
  and a raw holder out of file descriptors keep serving and keep their terminals) and
  `tests/windows.rs` (a client that opens and closes the core's pipe before the listener waits, then
  the next is answered; and one that left before the holder's listener waits is an empty connection,
  `Pipe::io` reading `ERROR_NO_DATA` as EOF, with the next client taken at once, in #53).

### Upstream after v0.1.23: the herdr network

Decided 2026-12-20: v0.1.23 stays the last upstream tag merged until v0.1.24 is tagged. Until then
upstream's `master` is not merged, and the fixes remuda needs are ported as above.

From "herdr home" (`0b968a2`) on, upstream's `master` carries the herdr network in the core itself:
iroh, hyper, rustls with aws-lc-rs, hosted relays (`cloud.herdr.dev`, `relay-eu1.herdr.dev`,
`relay-us1.herdr.dev`), invites and port forwarding, behind no cargo feature. Its `Cargo.lock` grows
from 60 packages at v0.1.23 to 436 and its `THIRD-PARTY-NOTICES` from about 19,600 lines to 82,300,
and it splits `runtime.rs` (`runtime/holders.rs`), so of the 14 upstream fixes after v0.1.23 only
`3ecbc6a`, a macOS test's, cherry-picks onto our tree. The network starts nothing until a machine
joins one (`network::reload` returns without a stored network), and upstream's CI already builds
aws-lc-sys for musl and for the Windows clippy check (`scripts/zig-cc-cross.sh`,
`AWS_LC_SYS_PREBUILT_NASM`).

When v0.1.24 is tagged, look first whether upstream put the network behind a cargo feature. If it
did, merge the tag whole and build ours with the feature off. If it did not, the owner chooses before
the merge, and writes the choice here: merge it whole, the network shipped and dormant; or merge it
with the network taken out, a divergence every later merge pays for.
