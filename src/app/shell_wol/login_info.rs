//! Local data for recorded shell fixtures. There is no login or stats poll.

pub use crate::app::services_protocol::LobbyStats;

#[derive(Default)]
pub struct LoginInfo {
    stats: Option<LobbyStats>,
}

impl LoginInfo {
    pub fn players_online(&self) -> Option<u32> {
        self.stats.map(|stats| stats.online)
    }

    /// The page's count rows, top first: the players online, then the last
    /// day's games, each by its text key. A count of none is left out, as
    /// the legacy layout did.
    pub fn counts(&self) -> impl Iterator<Item = (&'static str, u32)> {
        let stats = self.stats;
        [
            ("VERA:PlayersOnline", self.players_online()),
            ("VERA:RecentGames", stats.map(|stats| stats.games_24h)),
        ]
        .into_iter()
        .filter_map(|(key, count)| Some((key, count.filter(|count| *count > 0)?)))
    }

    /// The counts as they arrive. Captures read nothing: they set them here.
    pub fn set(&mut self, stats: Option<LobbyStats>) {
        self.stats = stats;
    }
}

pub(super) fn refresh(login_info: &mut LoginInfo) {
    login_info.stats = None;
}

#[cfg(all(test, tests_app_online_wol))]
mod tests {
    use super::*;

    #[test]
    fn online_count_distinguishes_empty_and_unavailable() {
        let mut info = LoginInfo::default();
        assert_eq!(info.players_online(), None);
        info.set(Some(LobbyStats {
            online: 0,
            games_24h: 8,
        }));
        assert_eq!(info.players_online(), Some(0));
        info.set(Some(LobbyStats {
            online: 3,
            games_24h: 8,
        }));
        assert_eq!(info.players_online(), Some(3));
        info.set(None);
        assert_eq!(info.players_online(), None);
    }

    #[test]
    fn the_page_counts_players_and_the_last_days_games_but_never_none() {
        let mut info = LoginInfo::default();
        let rows = |info: &LoginInfo| info.counts().collect::<Vec<_>>();
        assert_eq!(rows(&info), [], "nothing read yet");
        let counts = |online, games_24h| Some(LobbyStats { online, games_24h });
        info.set(counts(3, 14));
        assert_eq!(
            rows(&info),
            [("VERA:PlayersOnline", 3), ("VERA:RecentGames", 14)]
        );
        info.set(counts(0, 14));
        assert_eq!(rows(&info), [("VERA:RecentGames", 14)]);
        info.set(counts(0, 0));
        assert_eq!(rows(&info), []);
    }
}
