//! Offline match metadata and cleanup routines used by the shell fixtures.

use super::{LiveService, wire};
use crate::app::external_launch::ExternalMatchResult;
use crate::util::time::Instant;

/// The user whose seat a watcher takes: the first in source order who plays
/// rather than observes, or, where only AI play and everyone observes, the
/// first one, whose seat shows the observer's sidebar and the whole map.
pub fn followed_user<'a>(
    users: &'a [wire::WatchedUser],
    humans: &[crate::skirmish_launch::SkirmishHumanSlot],
) -> Option<&'a str> {
    let plays = |user: &&wire::WatchedUser| {
        humans
            .iter()
            .any(|human| human.name.eq_ignore_ascii_case(&user.name) && !human.is_observer())
    };
    users
        .iter()
        .find(plays)
        .or_else(|| {
            users
                .first()
                .filter(|_| humans.iter().all(|human| human.is_observer()))
        })
        .map(|user| user.name.as_str())
}

pub fn begin_spawned_exit_cleanup(
    service: &mut LiveService,
    result: ExternalMatchResult,
    opponents_left: bool,
    now: Instant,
) {
    if service.spawned_watch.is_some() {
        // A watch is no match of this player's: it finishes and leaves
        // nothing (docs/en/spawn.md "Watching").
        return;
    }
    let pending = service.pending.take();
    if service.match_id.is_some() {
        if service.finishing.is_none() {
            service.finish_result = Some(result.as_str());
            service.finish_opponents_left = opponents_left;
            service.begin_finish(now);
        }
    } else if let Some(pending) = pending.filter(|pending| pending.resume_pings.is_none()) {
        if service.back_to_room {
            // Abort a fresh pending match on the lobby without leaving the custom room.
            service.hold_match(Some(pending.match_id));
            service.begin_finish(now);
        } else {
            service.begin_leave(now);
        }
    } else if !service.back_to_room {
        service.begin_leave(now);
    }
}
