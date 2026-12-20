//! remuda's own addition (REMUDA.md): a first paint cut to what a stream's queue can carry.

use crate::runtime::{Core, State};
use crate::wire::{Conn, FirstPaint, MAX_PENDING};
use ghostty_vt::Terminal;
use std::io::{self, Write};
use std::sync::Arc;

/// The first paint of a screen: the newest `history` rows that fit a stream's queue (the kept rows clamped to what
/// the painter replays, a full-screen program's hidden primary screen restored once) with `state` about the
/// screen, the unfinished input sequence (the continuation) appended. `within` chooses how many rows fit.
pub(crate) fn fitting(
    screen: &Terminal,
    history: usize,
    size_control: bool,
    wrap: bool,
    state: impl Fn(Vec<u8>) -> Vec<u8>,
) -> Vec<u8> {
    // A full-screen program's paint replays its hidden primary screen; restoring that copy once keeps every
    // candidate below from restoring it again.
    let primary = (history > 0).then(|| screen.primary_screen()).flatten();
    // Past the rows the painter replays, the count wraps as u32 and the cut below stops being monotone;
    // asking for more than there are is the same as asking for all of them.
    let kept = primary.as_ref().map_or_else(|| screen.kept_history_rows(), |primary| primary.kept_history_rows());
    let history = history.min(kept as usize);
    within(history, |rows| {
        let mut paint = state(screen.paint_with(rows, primary.as_ref(), wrap, size_control));
        if let Some(continuation) = screen.continuation() {
            paint.extend(continuation);
        }
        paint
    })
}

/// A first paint, as `Core::attach` takes it under the core's lock.
pub(crate) enum First {
    /// Painted under the lock, as always: no history was asked, or the screen could not be snapshotted.
    Painted(Vec<u8>),
    /// A history to choose rows from: painted off the lock from the screen's snapshot, then placed by
    /// [`Core::place_first_paint`].
    Pending(Pending),
}

/// A first paint worked out off the core's lock: the screen's bytes and state as they stood under the lock, and
/// what `first_paint` would have painted from them. Restoring the snapshot and choosing the rows under the lock
/// would hold every other terminal's input and output for as long as the paints took.
pub(crate) struct Pending {
    snapshot: Vec<u8>,
    history: usize,
    size_control: bool,
    wrap: bool,
    state: Vec<u8>,
}

/// Takes a terminal's first paint under the lock: no history, or no snapshot to work it out from, comes painted
/// already; otherwise the bytes to paint it from off the lock.
pub(crate) fn begin(core: &Core, st: &State, id: u32, history: usize, size_control: bool, wrap: bool) -> First {
    let snapshot = (history > 0).then(|| core.screen_bytes(st, id)).flatten();
    let Some(snapshot) = snapshot else {
        return First::Painted(crate::viewers::first_paint(st, id, history, size_control, wrap));
    };
    First::Pending(Pending { snapshot, history, size_control, wrap, state: crate::viewers::state_tail(st, id) })
}

impl Pending {
    /// The paint `first_paint` would have made from the screen the snapshot was taken of; None when the snapshot
    /// does not restore. The restore and the paints run here, off the core's lock.
    pub(crate) fn paint(self) -> Option<Vec<u8>> {
        let restored = Terminal::restore_retaining_continuation(&self.snapshot, usize::MAX)?;
        Some(fitting(&restored, self.history, self.size_control, self.wrap, |screen| {
            crate::viewers::with_state(screen, &self.state)
        }))
    }
}

impl Core {
    /// Places the first paint worked out off the lock into the channel the attach opened, ahead of the live bytes
    /// that queued there meanwhile, under the state lock so no live byte lands between the two. A stream no longer
    /// held is left as it is, as a queued paint would have been; one still held that cannot take the paint gets a
    /// repaint of its screen as it stands, history zero (None: the snapshot did not restore, or its task failed).
    pub(crate) fn place_first_paint(&self, conn: &Arc<Conn>, id: u32, channel: u32, paint: Option<Vec<u8>>) {
        let mut st = self.lock();
        let mut outcome = FirstPaint::Superseded;
        conn.with(|out| outcome = out.put_first_paint(channel, paint.as_deref()));
        if outcome != FirstPaint::Cleared {
            return;
        }
        if paint.is_none() {
            let _ = writeln!(
                io::stderr(),
                "core: the first paint of {} could not be worked out from its snapshot; repainted its screen",
                crate::terminals::address(id)
            );
        }
        let Some(viewer) =
            st.viewers.get(&id).and_then(|vs| vs.iter().find(|v| Arc::ptr_eq(&v.conn, conn) && v.channel == channel))
        else {
            return;
        };
        let slot = viewer.paint_slot();
        if !st.screens.contains_key(&id) {
            return;
        }
        let paints = crate::viewers::recovery_paints(&st, id, std::iter::once(viewer));
        let repaint = paints[slot].as_deref().expect("a live screen paints every slot");
        let recovering = st.screens.get(&id).is_some_and(|screen| screen.continuation().is_none());
        let Some(t) = st.reg.terminals.get(&id) else { return };
        let (cols, rows) = (t.cols, t.rows);
        let Some(v) = st
            .viewers
            .get_mut(&id)
            .and_then(|vs| vs.iter_mut().find(|v| Arc::ptr_eq(&v.conn, conn) && v.channel == channel))
        else {
            return;
        };
        v.recovering = recovering;
        v.conn.with(|out| v.recover_paint(out, cols, rows, repaint));
    }
}

/// A paint with the newest `history` rows that fit a stream's queue, the oldest cut: `paint` renders it with
/// that many rows, and the screen and the state always come with it. A paint past the queue is dropped whole
/// (`wire::Outbox::data`), and a viewer would get nothing at all. A screen that alone is past the queue is
/// returned as it is: there is no history left to cut. The rows are not told apart by size, so the cut keeps
/// the most that fit: the average cost is tried first, then the boundary found between what fits and what does
/// not.
pub(crate) fn within(history: usize, paint: impl Fn(usize) -> Vec<u8>) -> Vec<u8> {
    let whole = paint(history);
    if whole.len() <= MAX_PENDING || history == 0 {
        return whole;
    }
    let screen = paint(0);
    if screen.len() >= MAX_PENDING || history <= 1 {
        return screen;
    }
    let room = MAX_PENDING - screen.len();
    let (mut fits, mut over) = (0, history);
    let mut best = screen;
    let mut rows = (room * history / (whole.len() - best.len())).clamp(1, history - 1);
    loop {
        let painted = paint(rows);
        if painted.len() <= MAX_PENDING {
            fits = rows;
            best = painted;
        } else {
            over = rows;
        }
        if over <= fits + 1 {
            return best;
        }
        rows = fits + (over - fits) / 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::CoreInfo;
    use crate::holder_proto as proto;
    use crate::paths::Paths;
    use crate::viewers::{AttachRequest, Display, first_paint, with_state, wraps_join};
    use crate::wire::{CLOSE, DATA, HEADER, RESIZE};

    const SCREEN: usize = 1_000;
    const ROW: usize = 100;

    fn history_rows() -> Vec<u8> {
        (0..40).flat_map(|i| format!("line {i}\r\n").into_bytes()).collect()
    }

    fn core_with_screen(rows: &[u8]) -> (Arc<Core>, u32, std::path::PathBuf) {
        let root = crate::test_tmp().join(format!("rc-first-paint-{}", crate::platform::random_hex()));
        let paths = Paths {
            socket: root.join("core.sock"),
            holder_socket: root.join("holder.sock"),
            state: root.clone(),
            config: root.join("config.toml"),
        };
        paths.create_dirs().unwrap();
        let core = Core::start(paths, CoreInfo { id: "test".into(), name: "test".into() }).unwrap();
        let mut screen = Terminal::new(80, 24, 1 << 20);
        screen.write(rows);
        let id = {
            let mut st = core.lock();
            let id = st
                .reg
                .create(
                    crate::terminals::NewTerminal { argv: vec!["sh".into()], cols: 80, rows: 24, ..Default::default() },
                    0,
                )
                .unwrap();
            st.screens.insert(id, screen);
            id
        };
        (core, id, root)
    }

    fn request(history: usize) -> AttachRequest {
        AttachRequest {
            observe: false,
            keep_size: false,
            resize_notifications: false,
            size_control: false,
            history,
            size: (80, 24),
            display: Display::default(),
            resumed: false,
        }
    }

    fn drain(conn: &Arc<Conn>) -> Vec<Vec<u8>> {
        let mut sent = Vec::new();
        conn.with(|out| {
            while let Some(frame) = out.next_frame() {
                sent.push(frame);
            }
        });
        sent
    }

    fn frames(conn: &Arc<Conn>, channel: u32) -> Vec<Vec<u8>> {
        conn.with(|out| out.resume(channel));
        drain(conn)
    }

    #[test]
    fn a_paint_worked_out_from_a_snapshot_equals_the_live_screens_paint() {
        let mut live = Terminal::new(40, 10, 1 << 20);
        for i in 0..30u32 {
            let (r, g, b) = ((i * 7) % 256, (i * 13) % 256, (i * 3) % 256);
            live.write(format!("\x1b[38;2;{r};{g};{b}m\x1b[48;2;{b};{r};{g}m#{i}\x1b[0m\r\n").as_bytes());
        }
        // A soft-wrapped line, and a wide character that does not fit before the edge.
        live.write(format!("{}\r\n", "w".repeat(55)).as_bytes());
        live.write(format!("{}界tail\r\n", "x".repeat(39)).as_bytes());
        // Title, modes, the kitty keyboard stack, a moved, hidden and styled cursor, a hyperlink.
        live.write(b"\x1b]2;snapshot title\x07\x1b[?2004h\x1b[?1002h\x1b[?1006h\x1b[?1004h\x1b[?1h\x1b[>1u");
        live.write(b"\x1b[5;7H\x1b[?25l\x1b[4 q\x1b]8;;https://example.com\x1b\\link\x1b]8;;\x1b\\");
        // An unfinished escape sequence.
        live.write(b"\x1b[3");
        let state = |screen: Vec<u8>| with_state(screen, b"\x1b[?9001l");
        let check = |screen: &Terminal| {
            let snapshot = screen.snapshot().expect("snapshot");
            let copy = Terminal::restore_retaining_continuation(&snapshot, usize::MAX).expect("restore");
            for history in [0, 3, screen.kept_history_rows() as usize, screen.kept_history_rows() as usize + 100] {
                for wrap in [true, false] {
                    for size_control in [false, true] {
                        let under_the_lock = fitting(screen, history, size_control, wrap, state);
                        let off_the_lock = fitting(&copy, history, size_control, wrap, state);
                        assert_eq!(
                            under_the_lock, off_the_lock,
                            "history {history}, wrap {wrap}, size_control {size_control}"
                        );
                    }
                }
            }
        };
        check(&live);
        // And on the alternate screen, with its hidden primary screen carrying the history.
        live.write(b"\x1b[?1049h\x1b[2;3H\x1b[31mALT\x1b[0m");
        check(&live);
    }

    #[test]
    fn a_first_paint_worked_out_off_the_lock_goes_ahead_of_the_live_bytes_it_waited_for() {
        let (core, id, root) = core_with_screen(&history_rows());
        let conn = Arc::new(Conn::default());
        let (channel, pending) = core.attach(&conn, id, request(20)).unwrap();
        let pending = pending.expect("a history is chosen off the lock");
        let expected = {
            let st = core.lock();
            first_paint(&st, id, 20, false, wraps_join(&st, id))
        };
        core.output(&mut core.lock(), id, b"LIVE");
        let painted = pending.paint().expect("the snapshot restores");
        assert_eq!(painted, expected, "the snapshot paints what the live screen would have");
        core.place_first_paint(&conn, id, channel, Some(painted));
        let mut data = Vec::new();
        for frame in frames(&conn, channel) {
            if frame[4] == DATA {
                data.extend_from_slice(&frame[HEADER..]);
            }
        }
        assert_eq!(
            data,
            [&expected[..], b"LIVE"].concat(),
            "the paint first, then the live bytes, none lost or duplicated"
        );
        drop(core);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_notified_resize_while_the_first_paint_is_worked_out_supersedes_it() {
        let (core, id, root) = core_with_screen(&history_rows());
        let leader_conn = Arc::new(Conn::default());
        let (leader, _) = core.attach(&leader_conn, id, request(0)).unwrap();
        let observer_conn = Arc::new(Conn::default());
        let mut observer_request = request(20);
        observer_request.observe = true;
        observer_request.keep_size = true;
        observer_request.resize_notifications = true;
        let (observed, pending) = core.attach(&observer_conn, id, observer_request).unwrap();
        let pending = pending.expect("a history is chosen off the lock");
        core.viewer_resize(&leader_conn, leader, 100, 24);
        let painted = pending.paint();
        core.place_first_paint(&observer_conn, id, observed, painted);
        let expected = {
            let st = core.lock();
            first_paint(&st, id, 0, false, wraps_join(&st, id))
        };
        observer_conn.with(|out| out.resume(observed));
        core.prepare_repaints(&observer_conn);
        let sent = drain(&observer_conn);
        assert_eq!(
            sent.iter().map(|f| f[4]).collect::<Vec<_>>(),
            [RESIZE, DATA],
            "the notified grid change repaints instead"
        );
        assert_eq!(&sent[1][HEADER..], expected.as_slice(), "the superseded paint is not queued");
        drop(core);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_terminal_that_finishes_while_its_first_paint_is_worked_out_still_delivers_the_paint_and_ends() {
        let (core, id, root) = core_with_screen(&history_rows());
        let conn = Arc::new(Conn::default());
        let (channel, pending) = core.attach(&conn, id, request(20)).unwrap();
        let pending = pending.expect("a history is chosen off the lock");
        core.record_finish(&mut core.lock(), id, proto::Exit { code: Some(0), signal: None }, "exited");
        let painted = pending.paint().expect("the snapshot restores");
        core.place_first_paint(&conn, id, channel, Some(painted));
        let sent = frames(&conn, channel);
        assert_eq!(sent.iter().map(|f| f[4]).collect::<Vec<_>>(), [DATA, CLOSE], "the first paint, then the end");
        let close: serde_json::Value = serde_json::from_slice(&sent[1][HEADER..]).unwrap();
        assert_eq!(close["reason"], "exited");
        drop(core);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_first_paint_with_no_paint_for_a_finished_terminal_only_closes_the_stream() {
        let (core, id, root) = core_with_screen(&history_rows());
        let conn = Arc::new(Conn::default());
        let (channel, pending) = core.attach(&conn, id, request(20)).unwrap();
        assert!(pending.is_some(), "a history is chosen off the lock");
        core.record_finish(&mut core.lock(), id, proto::Exit { code: Some(0), signal: None }, "exited");
        core.place_first_paint(&conn, id, channel, None);
        let sent = frames(&conn, channel);
        assert_eq!(sent.iter().map(|f| f[4]).collect::<Vec<_>>(), [CLOSE], "the end alone, and no panic");
        drop(core);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_first_paint_that_cannot_be_worked_out_repaints_the_screen_with_no_history() {
        let (core, id, root) = core_with_screen(&history_rows());
        let conn = Arc::new(Conn::default());
        let (channel, pending) = core.attach(&conn, id, request(20)).unwrap();
        assert!(pending.is_some(), "a history is chosen off the lock");
        let expected = {
            let st = core.lock();
            first_paint(&st, id, 0, false, wraps_join(&st, id))
        };
        core.place_first_paint(&conn, id, channel, None);
        let sent = frames(&conn, channel);
        let mut data = Vec::new();
        for frame in &sent {
            if frame[4] == DATA {
                data.extend_from_slice(&frame[HEADER..]);
            }
        }
        assert_eq!(data, expected, "the screen as it stands, no history");
        drop(core);
        let _ = std::fs::remove_dir_all(root);
    }
    fn render(rows: usize) -> Vec<u8> {
        vec![b'a'; SCREEN + rows * ROW]
    }

    #[test]
    fn a_paint_that_fits_is_the_one_painted() {
        assert_eq!(within(10, render).len(), SCREEN + 10 * ROW);
    }

    #[test]
    fn a_paint_past_the_queue_keeps_the_most_rows_that_fit() {
        let out = within(100_000, render);
        assert!(out.len() <= MAX_PENDING, "{} is past the queue", out.len());
        assert!(out.len() > MAX_PENDING - ROW, "cut short by more than a row: {}", out.len());
    }

    #[test]
    fn denser_newest_rows_do_not_cost_rows_that_fit() {
        // the newest rows weigh twice the rest, so the average over the history understates them
        const WIDE: usize = 2_000;
        let render = |rows: usize| {
            let mut out = vec![b'a'; SCREEN];
            out.extend(std::iter::repeat_n(b'a', rows * WIDE));
            out.extend(std::iter::repeat_n(b'a', rows.saturating_sub(1000) * WIDE));
            out
        };
        let kept = std::cell::Cell::new(0);
        let out = within(3000, |rows| {
            let painted = render(rows);
            if painted.len() <= MAX_PENDING {
                kept.set(rows);
            }
            painted
        });
        assert!(out.len() <= MAX_PENDING, "{} is past the queue", out.len());
        assert!(kept.get() > 1000, "kept only {} rows", kept.get());
        assert!(render(kept.get() + 1).len() > MAX_PENDING, "kept {} rows, one more would fit", kept.get());
    }

    #[test]
    fn no_history_is_one_paint() {
        let calls = std::cell::Cell::new(0);
        let out = within(0, |rows| {
            calls.set(calls.get() + 1);
            render(rows)
        });
        assert_eq!((out.len(), calls.get()), (SCREEN, 1));
    }

    #[test]
    fn one_row_that_does_not_fit_leaves_the_screen() {
        let out = within(1, |rows| vec![b'a'; if rows == 1 { MAX_PENDING + 1 } else { SCREEN }]);
        assert_eq!(out.len(), SCREEN);
    }

    #[test]
    fn a_screen_alone_past_the_queue_is_painted_as_it_is() {
        let out = within(10, |rows| vec![b'a'; MAX_PENDING + rows * ROW]);
        assert_eq!(out.len(), MAX_PENDING);
    }
}
