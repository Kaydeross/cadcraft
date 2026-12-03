//! Autosave for a hosted CADCraft (`?host=parent`). The browser has no file system for the
//! engine's `.sv$` autosave files, so the host page is the safety net: while a drawing has
//! unsaved changes, a copy is sent to the host as a DXF about every [`INTERVAL_MS`], under a name
//! that starts with [`PREFIX`] so the host can tell it from a save the user asked for (it must
//! keep the copy, not download it). The drawing's own dirty state is untouched.
//!
//! [`Autosaver::due`] decides which drawings to copy (no I/O, so it is testable); `main.rs` does
//! the writing and posting.

use std::collections::HashMap;

/// Names of autosaved copies start with this, so a host can keep them apart from a SAVE.
pub const PREFIX: &str = "~autosave~";
/// The least time between two autosaves of the app, in milliseconds.
pub const INTERVAL_MS: f64 = 30_000.0;
/// A write that took `t` ms delays the next autosave to at least `SLOWDOWN * t`, so a very large
/// drawing never spends more than about one frame in `SLOWDOWN` writing.
const SLOWDOWN: f64 = 30.0;

/// What the app knows of one open drawing.
#[derive(Clone, Copy, Debug)]
pub struct DocInfo {
    pub uid: u64,
    pub revision: u64,
    pub dirty: bool,
}

#[derive(Default)]
pub struct Autosaver {
    /// The revision of each drawing last sent.
    sent: HashMap<u64, u64>,
    /// When the next autosave may run, in the host's clock (ms).
    next_at: f64,
}

impl Autosaver {
    /// The drawings to send now (`now` in ms): dirty ones whose revision differs from the last
    /// one sent. Empty before the next autosave time. Forgets drawings that are gone or clean,
    /// so reopening one is copied again.
    pub fn due(&mut self, now: f64, docs: &[DocInfo]) -> Vec<u64> {
        self.sent.retain(|uid, _| docs.iter().any(|d| d.uid == *uid && d.dirty));
        if now < self.next_at {
            return Vec::new();
        }
        docs.iter().filter(|d| d.dirty && self.sent.get(&d.uid) != Some(&d.revision)).map(|d| d.uid).collect()
    }

    /// Record that `uid` at `revision` was sent.
    pub fn sent(&mut self, uid: u64, revision: u64) {
        self.sent.insert(uid, revision);
    }

    /// Schedule the next autosave after a round that took `write_ms` (0 when nothing was sent).
    pub fn finish(&mut self, now: f64, write_ms: f64) {
        self.next_at = now + INTERVAL_MS.max(write_ms * SLOWDOWN);
    }
}

/// The name an autosaved copy of the drawing titled `title` is sent under.
pub fn copy_name(title: &str) -> String {
    let stem = title.rsplit_once('.').filter(|(_, ext)| ext.len() <= 4).map_or(title, |(s, _)| s);
    let stem = stem.trim();
    format!("{PREFIX}{}.dxf", if stem.is_empty() { "Drawing" } else { stem })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(uid: u64, revision: u64, dirty: bool) -> DocInfo {
        DocInfo { uid, revision, dirty }
    }

    /// Only a changed, unsaved drawing is copied, and not again until it changes again.
    #[test]
    fn copies_each_unsaved_change_once() {
        let mut a = Autosaver::default();
        assert_eq!(a.due(0.0, &[doc(1, 5, true), doc(2, 3, false)]), vec![1]);
        a.sent(1, 5);
        assert!(a.due(1.0, &[doc(1, 5, true)]).is_empty());
        assert_eq!(a.due(1.0, &[doc(1, 6, true)]), vec![1]);
    }

    /// A save (clean again) forgets the copy, so the next edit is copied even at an old revision.
    #[test]
    fn saving_resets_the_drawing() {
        let mut a = Autosaver::default();
        a.sent(1, 5);
        assert!(a.due(0.0, &[doc(1, 5, false)]).is_empty());
        assert_eq!(a.due(0.0, &[doc(1, 5, true)]), vec![1]);
    }

    /// The wait is never shorter than the interval, and grows with a slow write.
    #[test]
    fn slow_writes_delay_the_next_autosave() {
        let mut a = Autosaver::default();
        a.finish(0.0, 10.0);
        assert!(a.due(INTERVAL_MS - 1.0, &[doc(1, 1, true)]).is_empty());
        assert_eq!(a.due(INTERVAL_MS, &[doc(1, 1, true)]), vec![1]);
        a.finish(0.0, 5_000.0);
        assert!(a.due(INTERVAL_MS * 2.0, &[doc(1, 1, true)]).is_empty());
    }

    #[test]
    fn copy_name_drops_the_extension_and_marks_the_copy() {
        assert_eq!(copy_name("plan.dwg"), "~autosave~plan.dxf");
        assert_eq!(copy_name("Drawing1"), "~autosave~Drawing1.dxf");
        assert_eq!(copy_name(""), "~autosave~Drawing.dxf");
    }
}
