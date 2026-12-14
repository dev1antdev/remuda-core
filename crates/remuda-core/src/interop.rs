//! herdr-core's names that remuda-core keeps on purpose, for the programs that read them.
//!
//! `scripts/rebrand.sh` renames `HC_*` to `RC_*` across the tree and leaves this file out, so a
//! name here survives every upstream merge as it is.

use std::collections::BTreeMap;

/// herdr-core's name for a terminal's address. Codex CLI forwards its copies through OSC 52 when
/// it is set and non-empty (openai/codex #65898), and it knows nothing of `RC_TERMINAL_ID`; a copy
/// made in a Codex pane on another machine then reaches the client watching it. `TERM_PROGRAM` is
/// kept as `ghostty` for the same reason.
pub const UPSTREAM_TERMINAL_ID: &str = "HC_TERMINAL_ID";

/// Marks a terminal's environment with [`UPSTREAM_TERMINAL_ID`], the address `RC_TERMINAL_ID`
/// carries.
pub(crate) fn mark(env: &mut BTreeMap<String, String>, address: &str) {
    env.insert(UPSTREAM_TERMINAL_ID.into(), address.into());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_sets_the_upstream_id() {
        let mut env = BTreeMap::new();
        mark(&mut env, "t7");
        assert_eq!(env[UPSTREAM_TERMINAL_ID], "t7");
    }

    // Renamed, the terminal would carry no id Codex reads, and nothing else would say so.
    #[test]
    fn the_rebrand_leaves_this_file_out() {
        let rebrand = include_str!("../../../scripts/rebrand.sh");
        assert!(rebrand.contains("':!crates/remuda-core/src/interop.rs'"), "{rebrand}");
    }
}
