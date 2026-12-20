# remuda-core API

`rc.openrpc.json` is the whole request/response API as an
[OpenRPC](https://open-rpc.org) document: every method with its params,
result and errors in JSON Schema. It is generated from the Rust types (a
test fails when it is stale), and `rc schema` or the `rpc.discover` method
returns the same document from a running core.

This file covers what OpenRPC does not describe: the two connection modes,
the attach stream, and event notifications.

Status: preview (protocol generation 1, version 0.x).

The API only grows. `released.openrpc.json` is the API as last released;
a test fails on any change that would break a client of it: a removed
method, param or result field, a new required input, an input that accepts
less, or an answer that can carry a new kind of value or loses its type.
At each release, copy `rc.openrpc.json` over it. A real break needs a new
protocol generation, decided on purpose.

## Connecting

On Unix, core listens on a Unix socket; on Windows, it uses a named pipe.
See [endpoint rules](../docs/security.md#state-and-endpoints) for default paths,
fallbacks, and overrides. `rc connect` speaks the same protocol over
stdin/stdout, so `ssh box rc connect` is a remote core.

A connection starts in **plain mode**: JSON-RPC 2.0, one message per line.
Any language or `socat` works.

```
→ {"jsonrpc":"2.0","id":1,"method":"terminal.list","params":{}}
← {"jsonrpc":"2.0","id":1,"result":{"terminals":[...],"hidden_finished":0,"machines":[]}}
```

Errors are JSON-RPC errors with a stable kind and a hint:

```
{"code":-32000,"message":"no terminal t9","data":{"kind":"not_found","hint":"..."}}
```

`hello` with `{"framed": true}` switches the connection to **framed mode**
after its reply. Use framed mode for `terminal.attach` and the four upload
methods `terminal.put_begin`, `terminal.put_chunk`, `terminal.put_finish` and
`terminal.put_abort`. Other methods work in both modes.

## Framed mode

Every frame: `[channel u32 LE][kind u8][len u32 LE][payload]`, payload at
most 16 MiB.

| kind | name | payload |
|---|---|---|
| 0 | DATA | channel 0: one JSON-RPC message; other channels: stream bytes |
| 1 | CREDIT | u32 LE: bytes the receiver consumed |
| 2 | CLOSE | the channel is over; from the core, a JSON reason |
| 3 | RESIZE | u16 LE cols, u16 LE rows: viewer → core, core → observer |
| 4 | FOCUS | viewer → core: 1 gained focus, 0 lost it |
| 5 | FACTS | viewer → core: JSON display facts (`Display` in the schema) |
| 6 | AUTOMATIC_INPUT | viewer → core: terminal-generated reply bytes, not human activity |
| 7 | SIZE_CONTROL | core → viewer: u16 LE cols, u16 LE rows, u8 flags (bit 0 means this viewer leads) |

Channel 0 carries JSON-RPC both ways. Calls on it run side by side.

### Attach streams

`terminal.attach` returns a `channel`. On it the core sends the first paint
(the current screen, optional history, the latest status report and title,
and `CSI ?9001h` or `l`: whether the program asked for win32-input-mode,
as Windows' ConPTY does when it starts), then the program's raw output,
minus terminal queries the core already answered. The first paint keeps the
newest history rows that fit the stream's queue (4 MiB of pending DATA, see
Flow control): past that, the oldest history is dropped, so the screen and the
state still reach the viewer. A soft-wrapped row arrives as one line — no row
break inside the wrap, and the row's width written out — so a viewer that finds
text over its own rows crosses a word broken at the wrap, where the viewer's
grid is the terminal's (it set the size, or is told the grid before the paint),
the row below a wrapped one carries the wrap and holds text, and no wide
character forces the wrap. A viewer that draws joined rows counts a cell's width
as the core does — an emoji with a variation selector is two cells, which
Unicode 11 widths give — because a joined row is wrapped by the viewer, not by
the core, and its columns are the viewer's to get right. A screen that
alone passes the queue cannot be sent at all: the stream drops a paint that size
whole. A viewer applies a paint at the grid it set or was told: the rows are
drawn at the terminal's own width, and one that took another size meanwhile holds
a paint of the old grid. The core never encodes keys: a viewer that honors 9001
sends key events in that format itself.
The viewer sends keys as DATA on the same channel, and RESIZE,
FOCUS and FACTS as it changes. An active attach, typing, a resize or gaining
focus claims control of the grid and display facts. Detaching leaves the
applied grid and display facts in place. If the leader leaves, control stays
vacant until another viewer claims it. Observers never type or resize.
Automatic query answers (including mode 2048 reports, kitty graphics and XTGETTCAP
replies) use AUTOMATIC_INPUT, not DATA. These replies do not take size/display ownership
or reset the human quiet period. They follow the same input serialization as DATA.
Tag replies at their source, never by inspecting their bytes; arbitrary splits are valid.
Cores advertise `automatic_input` in `hello.features`; `terminal.attach` confirms
`automatic_input: true` only for a supporting path. Clients must require both before
sending kind 6; absent/false means send DATA (legacy activity behavior). Old cores
ignore unknown local frame kinds, so sending kind 6 without negotiation loses input.
Relays preserve the tag and close a previously capable stream if support is lost
on reconnect; attach again to negotiate the fallback.

### Ordered size control

A viewer can request `size_control: true` on `terminal.attach` when
`hello.features` includes `size_control`. Require `size_control: true` in the attach
reply before using this contract. Each relay checks both directions of hello
and the downstream attach reply. If a relayed channel loses support while
reconnecting, it closes with `{"reason":"size_control_lost"}`. Attach again
to negotiate the available behavior.

Apply SIZE_CONTROL at its position in the byte stream, before the following
DATA. The first notice gives the actual grid and control state before the
attach paint. Each applied resize sends a notice even when the program has no
output. A same-size handoff sends a notice to the previous and new leaders.
Ordinary resizes have no replacement paint. On reconnect or lost output, the
core sends the latest notice followed by a recovery paint. Negotiated paints
preserve soft wraps so the viewer and core can reflow the same grid. Notices
use no DATA credit.

A viewer can include `"size":{"cols":80,"rows":24}` alongside the display fields
of FACTS. This updates its preferred grid without claiming control. The core
applies the preference while that viewer leads. RESIZE, entering focus, and
human DATA claim control. Attach with `resumed: true` to join passively. A
passive viewer takes control only if there is no leader and the terminal
either has no explicit or previously claimed size or already matches the
viewer's grid.

With a negotiated leader, the core sends mode 2048 geometry on subscription
and when the grid or cell pixels change. With vacant control and at least
one non-observer follower, the core answers a new subscription with the
current geometry. If nobody can answer when the program subscribes, the
core defers its report until a negotiated viewer takes control, even at
the same geometry. Negotiated viewers suppress their locally generated
mode 2048 replies. A legacy leader sends its own reports.

### Legacy observer resize notifications

Observers may opt in with `resize_notifications: true` on `terminal.attach`:
the client must apply incoming RESIZE before consuming subsequent DATA.
The reply confirms `resize_notifications: true` only when every core on the path
supports it. False or an absent field means the client must track size through
size events instead; no replacement paints are injected for this request.
Cores advertise `resize_notifications` in both hello requests and replies, so an
older intermediate relay cannot silently drop the grid announcements. If a
previously capable path loses support on reconnect, its stream closes; attach
again to negotiate the fallback.
These confirmed observers receive the terminal's actual grid before their first paint.
When that grid changes, pending output is superseded by RESIZE followed by an
authoritative paint (starting with CAN to cancel any unfinished sequence).
Size/paint pairs share stream ordering and wait for DATA credit; RESIZE itself
does not consume credit. Intermediate unsent grids are coalesced, and a paint is
serialized only when the observer has credit. The attach reply precedes stream
frames, including on core-to-core relays and reconnects.
Without this opt-in, existing event-driven observers keep their previous output
behavior: no additional resize paints or RESIZE frames.
`keep_size: true` on `terminal.attach` is a viewer that types but never claims control
of the grid: attaching, typing, RESIZE and FOCUS leave control where it is, and its
display facts never apply. It opts in to `resize_notifications` like an observer (with
`size_control` it is told the grid and never leads); with `observe` it is an observer.
Cores advertise `keep_size` in `hello.features`;
a relay refuses it towards a core that does not (`needs_update`), rather than let that core
hand it the size, and a stream it reattaches over such a path closes with the error as its
CLOSE reason (`{"error": …}`). Clients send it only to a core that lists it: an older core
ignores the field and gives the viewer the size.

Flow control: a stream starts with 256 KiB of credit. The viewer sends
CREDIT for the bytes it has written out. A viewer that falls more than
4 MiB behind gets a fresh repaint instead of the backlog. A stalled stream
never blocks channel 0 or other streams.

A viewer detaches by sending CLOSE. The core discards queued output and
answers with an empty CLOSE, including on relayed streams.
When the program ends, the core sends CLOSE with
`{"reason":"exited","exit_code":0,"signal":null}` (`reason` as in the
terminal record: exited, killed, server_stop, ...).

## Call options newer cores add

`foreground: <pid>` on `terminal.send` types only while that process group leads
the terminal (the `pid` of its `foreground`, the core's own pick on Windows, where
a pseudo console has no foreground group: check its `name` is the program you
mean). Refused as `status_mismatch` when the core's last look already saw another,
then looked at afresh before the paste (`status_mismatch`: nothing typed) and again
before Enter (`not_submitted`: the text may have reached the terminal and the send
held back its own Enter, though a key a person pressed meanwhile still goes, so read
the terminal before sending again). Its Enter is written only while the program
stayed unblocked (unless `force`) and, for `if`, on that same word: a dialog that
came up during the pause keeps its Enter, the text staying in its input line. Each
look is the holder's answer to that very
request, never an earlier sample; a terminal still run by a holder from before
this release (one kept across `rc update`) cannot promise that, so a send naming
`foreground` there is refused as `needs_update` and types nothing. It narrows, it cannot close: between a look and the
write, and for a program that stops reading while still in front, what was typed
goes to whatever reads the terminal next. Cores advertise `send_foreground` in `hello.features`; a relay
refuses the field towards a core that does not (`needs_update`). Clients send it
only to a core that lists it: an older core ignores it and types whatever is in
front. The CLI has no flag for it.

`literal: true` on `terminal.run` starts `argv` as it is: no template is looked up
by its first word and no first message is sent, so a program named like a template
runs itself, and a missing one is `spawn_failed`. It needs `argv`: with `line`, or
with neither, it is `invalid_params`. Cores advertise `run_literal` in
`hello.features`. A relay to an added machine checks `literal` as that core
would (`invalid_params`) and refuses it towards a core that does not list the
feature (`needs_update`), so neither a malformed nor an unknown `literal` reaches
a core; a core that added this one is never asked to run (`machine_unknown`). Clients send it only to
a core that lists it: an older core ignores it and may start a template in the
program's place. The CLI has no flag for it.

`if` on `terminal.send` takes every status word a program reports (`idle`,
`working`, `done`, `blocked`, `error`), where it took `idle` and `working` alone.
The latest status the core has seen is looked at when the send's turn comes, after
any draft a person is finishing, and again as the paste is written (after the look
`foreground` asks for): another word, or none, is `status_mismatch` and nothing is
typed, so a send for a program at rest (`done`, say) never lands in a turn a person
started meanwhile. A program found `blocked` is still refused as `blocked` first
unless `force`, whatever `if` names. Cores advertise `send_if_any_status` in
`hello.features`. An older core refuses the three newer words as `invalid_params`
and types nothing, and a relay refuses them the same way, its hint naming the
update, when the core that would type does not list the feature: read
`invalid_params` as an older core, whatever the first core's hello said.

## Fields newer cores add

`started_ms` in a terminal's `foreground` is when that process was created, unix
milliseconds, as the OS records it, a floor: on macOS the start `ps -o lstart`
prints; on Linux the start since boot, to the kernel's tick, after the boot time
(`/proc/stat`'s whole second, as ps counts it, with the fraction the clocks
tell, read within a millisecond), so its second is `ps -o lstart`'s or the next,
and a step of the wall clock moves it as it moves ps's (the core tells each
terminal's foreground again once); on Windows the creation FILETIME. A look the
core took is told only while the terminal still runs the program it was taken
under (the same pid, from the same spawn). It tells the process in front from a later one given the same pid, so a
client that reads a process itself (its session files, say) can check that it
read the one the core saw: a start that differs is another process, or one it
cannot tell, never the same. A second alone does not tell two processes that
took one pid within it apart, so a client also checks a finer time the process
records itself when it has one (Claude Code's `startedAt`, in ms, is never
before `started_ms`); on Linux a program's own record of its start does not
follow a step of the clock as `started_ms` and `ps` do, so after a step such a
check cannot tell, which reads as no match. Times alone cannot tell a record a
crashed process left from one of a later process given its pid, when a step of
the clock put both starts in one second: `started_ms` is what the OS keeps, and
no more than wall-clock times can be compared with a program's own record of
them. The process is read between two of the terminal's own answers naming it in
front, its start before and after the rest, and on Unix it must be in the
terminal's session (that of its program, which every process in front of it is
in): a look where the start moved, the terminal named another, or the process is
another terminal's (its pid given out again while the terminal still names the
group it led) tells no foreground. Cores advertise `foreground_started` in `hello.features`; a
terminal relayed from an added machine carries its own core's foreground, so a
missing `started_ms` means unknown for that terminal (an older core there, or an
OS that would not tell), whatever the first core's hello said.

`started_since_boot` in a terminal's `foreground`, on Linux alone, is that
process's start as its boot counts it, `{boot_id, time_ns, ticks}`: the boot
(`/proc/sys/kernel/random/boot_id`), the time namespace the core read it in
(the link `/proc/self/ns/time` names; a core that cannot read that link, a
kernel without time namespaces or a sandbox hiding it, tells no
`started_since_boot`) and the clock ticks from the boot to the start
(`/proc/<pid>/stat`'s starttime). No
step of the wall clock moves it, where `started_ms` moves with one: after the
clock went back by as much as a later process was born after the one before,
both carry one `started_ms`, and only this tells them apart, compared whole
with what the client reads of the process. Linux adds the reader's time
namespace's boot-time offset to the ticks it shows, so a client compares the
ticks only when it reads them in the namespace `time_ns` names; read in
another, or where it cannot name its own, they tell nothing. It is read with `started_ms`, both the same before and after the rest
of the look. On macOS and Windows this field is absent: `started_ms` there is
the creation the OS stored when the process began (`proc_pidinfo`'s start, the
creation FILETIME), which no later step moves, but a step back between two
births still gives the later process the earlier one's `started_ms`, and
nothing there tells the two apart (a known limit). Cores advertise
`foreground_since_boot` in `hello.features`; a terminal relayed from an added
machine carries its own core's `started_since_boot`, counted from that
machine's boot, so a missing one means unknown for that terminal and a present
one may arrive through a first core that does not advertise the feature.

## Events

`events.subscribe` replies with a snapshot (`seq`, matching terminals) and,
in framed mode, a channel; in plain mode the connection then carries only
notifications. Notifications are JSON-RPC messages without an id:

```
{"jsonrpc":"2.0","method":"event","params":{"seq":42,"type":"status","terminal":"t7","data":{...}}}
{"jsonrpc":"2.0","method":"heartbeat","params":{"seq":42}}
{"jsonrpc":"2.0","method":"missed","params":{"seq":57,"terminals":[...]}}
```

Each event's `data`, and how to apply it to a snapshot:

| type | data | apply |
|---|---|---|
| `created` | the whole `Terminal` record | add it |
| `lost` | `{reason, exit_code, signal, finished_ms: null}` | kept terminal remains `live`; set these, clear `pid` and drop `foreground` |
| `restarted` | the whole `Terminal` record | replace it; reattach to the new shell |
| `keep` | `{keep}` | set `keep` |
| `finished` | `{reason, exit_code, signal, finished_ms}` | set `state: "finished"` and these, and drop `foreground`; status is cleared just before (a `status` event) |
| `removed` | `{}` | drop it |
| `status` | `{status, records, reported, status_ms}`: the root status (null when cleared), every record by key, whether it ever reported, and when the effective state last changed (epoch ms, or null) | replace all fields present, keeping the last known timestamp for older peers that omit it |
| `turn` | `{turn, state}`: the turn counter after a turn ended, and the word it ended on | set `turn` |
| `title` | `{title}` | set `title` |
| `labels` | `{labels}`: all labels now; plus `record` (the whole `Terminal`) when it newly matches your filter | replace `labels`; with `record`, add it; with a label filter, a terminal that no longer matches leaves your view (you still get this event) |
| `size` | `{cols, rows}` | set both |
| `foreground` | `{pid, name, argv, cwd, started_ms, started_since_boot}`, or null: what runs in it now (the foreground process group's leader) and its folder; read about twice a second | set `foreground` |
| `output` | `{watch, line, pos, fresh, cut?, lost?}`: a row that came into one of your `output` watches' last rows matching it; `pos` its place in the terminal's history and screen, so the same text at another place is another row; `fresh` for a row already there when you subscribed; `cut` when `line` is only the part of a longer row around what matched; `lost`, when present, how many of its rows before this one were dropped unsent | act on it |

`events.subscribe {output: [{id, terminal, match: {type: "substring" | "regex", value}, lines}]}`
watches terminals here (not `machine/t7`: subscribe to that machine's core). Each
row of a terminal's last `lines` (default 40; trailing blank rows of the screen
left out, history above it on the main screen) that matches a watch is told once
while it stands there, and again if it comes back; a regex is Rust's `regex`
syntax, `\d` and `\w` Unicode's. At most 256 watches, 1 to 200 rows, 4 KB a
pattern, 256 bytes an id; an invalid regex is `invalid_regex`, naming the watch.
They are read four times a second, so a row that passes through faster may be
missed. Rows seen wait in their watch's queue and are told one at a time from
each watch in turn, at most 256 (1 MB) a look; past 1000 rows or 64 KB still
waiting after a look, a watch drops its oldest (never its newest) and its next row
carries `lost`. A row over 64 KB is told as the 64 KB around what matched (from
its start when the match is longer), with `cut`. A terminal that
finished, or a kept one between shells, is looked at in the screen it left; one
removed meanwhile (`--rm`) is not. Output
events go only to the subscription that set the watches, whatever its
`terminal`, `children_of` or label filter. Rows told while a subscriber was
behind are not told again after `missed`: subscribe again to hear the rows that
stand. Cores advertise `output_watches` in `hello.features`; clients send
`output` only to a core that lists it, since an older core accepts the field
and never tells.

On Linux, if the core can identify the process but is denied access to its
working directory, it uses the terminal's latest OSC 7 directory report if it
names an absolute path on this machine. This is a hint from the terminal;
the OS directory takes precedence whenever it can be read.

Terminals on machines this core added are in the same stream, addressed as
seen from here (`rohan/t7`), in the same order and filters (`terminal`,
`children_of`, labels). When a machine's line comes back, its terminals that
changed meanwhile arrive as `created` again (replace the record) and those
that went as `removed`; forgetting the machine removes its terminals.

`run --keep` or `terminal.keep {terminal, keep}` keeps a lost terminal live
without a program until this machine's shell can start in its last observed
folder (then its start folder, then home). The original command is never
re-run. Loss closes existing attach streams with its reason; wait for
`restarted` and attach again. An exit with a code and explicit kill stay final.
Death by signal without an exit code is loss (`signaled`) for kept terminals;
non-kept behavior is unchanged. Windows reports no signals, so `signaled` never
fires there: native termination normally reports an exit code. A replacement
killed by a shutdown signal is lost again instead of closing its record.
Repeated failures back off by 1.5, 3, 6, 12, 30, then 60 seconds forever; a
program that lived at least 10 seconds resets the delay. Recovery
runs on every OS after a grace delay, but not while the core stops/restarts
or Windows reports session shutdown. During recovery, send/keys/interrupt/attach
return `unavailable`: "lost, waiting for its new shell"; retry after `restarted`.
Server stop parks kept terminals; the next core start gives them fresh shells.
Waits end on `lost` as on `finished`: they follow the program, not the kept record.

A terminal's record carries `literal`: true for a terminal a `literal: true`
run started, false for any other, and false once keep's shell has started in
place of that program (`restarted` carries it). It stays true while the terminal
waits for that shell (`pid` null, a `reason` set), through replacements that
fail, and once it has finished, though nothing runs then: read `pid` and
`reason` with it. So a client tells the program it started as it is, a shell's
`sh -c '…'` among them, from the shell keep later gave the terminal, whatever
their argv. Cores advertise `literal_record` in `hello.features`. A record a
core without it wrote has no `literal`, and keeps none when an update adopts
the terminal (a rollback and an update again included): unknown, not false.
So a client runs `literal` only on a core that lists both `run_literal` and
`literal_record`, and reads a missing `literal` as unknown; a record relayed
from an added machine is that core's own.

An initial spawn that times out remains claimed with `reason: "spawn_pending"`;
input/attach are unavailable until the holder answers. It may already be running,
so core does not clear the claim or start another program on a guess. Explicit
kill cancels it; a core restart reconciles the holder. A late spawn failure clears
the claim and retries if kept, or finishes if keep was disabled.

`reason` on a finished terminal: `exited`, `killed`, `server_stop`,
`host_shutdown`, `holder_lost`, `stopped_by_restart`. Kept live records may
also have `reason: "signaled"` while waiting for a new shell. `seq` rises by one per event, in order. A `heartbeat`
arrives every 15 s with the current `seq` (when no events are queued for you). A subscriber that falls behind
gets `missed` with a fresh snapshot: drop events whose `seq` is not above
it. `seq` restarts with each core process; take a fresh snapshot after
reconnecting.

## Documents

`doc.get {name, on?}` reads opaque JSON and its version. An unwritten name
returns `{value: null, version: 0}`. `doc.set {name, value, version, on?}`
writes only if the version matches, returning the new version. A stale write
fails with kind `conflict` and the current version in its message; read again
before retrying. Writing null deletes the value but retains the version, so
an old writer cannot recreate it unnoticed.

Names follow the terminal name rules. Each value is limited to 1 MiB of
serialized JSON. Documents persist atomically in `docs.json` in core state,
survive restart and handover, and disappear when that state is wiped. Core
never interprets their contents. A broken document file is warned about and
renamed to `docs.json.bad`; the core starts with empty documents rather than
making terminals unavailable. These methods are API-only, with no CLI verb.

Unfiltered event subscribers receive changes as:

```
{"jsonrpc":"2.0","method":"event","params":{"seq":43,"type":"doc","data":{"name":"herdr-app","version":2}}}
```

There is no `terminal` on a doc event. Changes on an added machine arrive in
the same stream with `machine: "rohan"` (this core's name for it). Terminal,
parent and label filters exclude doc events. A subscription may also name the
documents it wants — `docs: ["name", "prefix*"]`, where a name ending in `*`
is a prefix — and hears theirs; naming narrows, as it does in every other
dimension. Naming documents alone gives an empty terminal list in the initial
snapshot and every `missed` snapshot. Naming documents and terminal filters
receives both kinds of events. The event carries no value;
call `doc.get` to read it, using `on` for another machine.

Subscribe before reading. Read documents after subscribing or reconnecting,
a `missed` notification, or a remote machine reconnect: snapshots contain
terminals only, not documents, and changes while disconnected are not replayed.
A remote stream's `missed`, and each successful establishment of its event
subscription (including the first connection), are reported locally as `missed`
to unfiltered and document subscribers, using the local sequence. Refetch documents on all
watched machines after it.

## Status

A terminal's status is whatever its program reported through OSC 7501, the
Program Status Protocol (`idle`, `working`,
`done`, `blocked`, `error`, ...), stored as reported. rc never infers status
from the screen. Programs that don't speak 7501 have no status.
