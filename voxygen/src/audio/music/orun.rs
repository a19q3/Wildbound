//! Two local, non-looping phrases. Only the sound effects supply the four
//! knocks.
use super::{
    AudioFrontend, Client, ClockTime, MusicActivity, MusicChannelTag, MusicMgr, MusicState,
    time_f64,
};
use client::orun::{nell::TITLE_AT, pump};
use common_net::msg::orun::voyage::Port;

struct Cue {
    title: &'static str,
    path: &'static str,
    length: f32,
}

const CLIMB: Cue = Cue {
    title: "The Uncounted Shore / Three Marks",
    path: "voxygen.audio.soundtrack.orun.three_marks",
    length: 24.,
};
const ANSWER: Cue = Cue {
    title: "The Uncounted Shore / The Fourth",
    path: "voxygen.audio.soundtrack.orun.the_fourth",
    length: 10.,
};

#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
enum Page {
    #[default]
    Closed,
    Knocks,
    Title,
}

#[derive(Default)]
pub(super) struct Score {
    climbed: bool,
    page: Page,
}

impl Score {
    pub(super) fn reading(&self) -> bool { self.page != Page::Closed }

    fn arrive(&mut self, metres: f32) -> bool {
        if self.climbed || metres > 34. {
            return false;
        }
        self.climbed = true;
        true
    }

    // The HUD clock can pause, including in the silence before the fourth
    // stroke. Never schedule the resolution off wall time or room age.
    fn turn(&mut self, elapsed: Option<f32>) -> Option<Page> {
        let next = match elapsed {
            None => Page::Closed,
            Some(t) if t >= TITLE_AT => Page::Title,
            Some(_) => Page::Knocks,
        };
        if self.page == next {
            return None;
        }
        self.page = next;
        self.climbed |= self.reading();
        Some(next)
    }
}

impl MusicMgr {
    pub(super) fn approach_overlook(&mut self, audio: &mut AudioFrontend, client: &Client) -> bool {
        if self.score.climbed
            || client.expedition_chart().port != Port::Orun
            || client.orun_pulse().is_none()
        {
            return false;
        }
        if let Some(at) = client.position()
            && self.score.arrive(at.distance(pump::ring()))
        {
            self.play_cue(audio, CLIMB);
            return true;
        }
        false
    }

    pub(crate) fn nell_reply(&mut self, audio: &mut AudioFrontend, elapsed: Option<f32>) {
        match self.score.turn(elapsed) {
            Some(Page::Knocks) => {
                // Give the first three taps and the reply a quiet music bus.
                // Leave ambience, effects and the keeper's volume settings alone.
                if let Some(channels) = audio.channels_mut() {
                    for channel in &mut channels.music {
                        channel.fade_out(0.9, None);
                    }
                }
                self.current_track = "None".into();
                self.current_artist = "None".into();
                self.last_activity = MusicState::Activity(MusicActivity::Explore);
                self.song_end = audio.get_clock_time();
                self.loop_points = None;
                self.track_length = 0.;
            },
            Some(Page::Title) => self.play_cue(audio, ANSWER),
            _ => {},
        }
    }

    fn play_cue(&mut self, audio: &mut AudioFrontend, cue: Cue) {
        let Some(now) = audio.get_clock_time().filter(|_| audio.music_enabled()) else {
            return;
        };
        self.began_playing = Some(now);
        self.song_end = Some(ClockTime::from_ticks_f64(
            now.clock,
            time_f64(now) + f64::from(cue.length),
        ));
        self.is_gap = false;
        self.track_length = cue.length;
        self.current_track = cue.title.into();
        self.current_artist = "Wildbound".into();
        self.last_activity = MusicState::Activity(MusicActivity::Explore);
        self.loop_points = None;
        audio.play_music(cue.path, MusicChannelTag::Score, cue.length);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::soundcache::{AnySoundData, load_ogg};

    #[test]
    fn the_walk_is_once_per_visit_and_the_reply_follows_the_visible_title() {
        let mut score = Score::default();
        assert!(!score.arrive(35.));
        assert!(score.arrive(30.));
        assert!(!score.arrive(36.) && !score.arrive(2.));
        assert_eq!(score.turn(Some(0.)), Some(Page::Knocks));
        for t in [1.6, 2.45, 3.3, 5., 5., 5.9, TITLE_AT - 0.01] {
            assert_eq!(score.turn(Some(t)), None);
            assert!(score.reading());
        }
        assert_eq!(score.turn(Some(TITLE_AT)), Some(Page::Title));
        assert_eq!(score.turn(Some(11.)), None);
        assert_eq!(score.turn(None), Some(Page::Closed));
        assert!(!score.reading());
        assert_eq!(score.turn(Some(0.)), Some(Page::Knocks));
        assert_eq!(score.turn(Some(8.)), Some(Page::Title));
        let mut late = Score::default();
        late.turn(Some(0.));
        late.turn(None);
        assert!(!late.arrive(1.));
    }

    #[test]
    fn silent_playback_does_not_queue_a_late_entry_or_change_the_volume() {
        let mut audio = AudioFrontend::no_audio();
        let mut mgr = MusicMgr::new(&common::calendar::Calendar::from_events(vec![]));
        mgr.nell_reply(&mut audio, Some(0.));
        mgr.nell_reply(&mut audio, Some(TITLE_AT));
        assert_eq!(audio.get_music_volume(), 0.);
        assert_eq!(mgr.current_track(), "None");
        audio.set_music_volume(0.42);
        mgr.nell_reply(&mut audio, Some(TITLE_AT + 1.));
        mgr.nell_reply(&mut audio, None);
        assert_eq!(audio.get_music_volume(), 0.42);
        assert_eq!(mgr.current_track(), "None");
        assert!(!mgr.score.reading());
        mgr.reset_track(&mut audio);
        assert!(mgr.score.arrive(3.));
    }

    #[test]
    fn both_cues_stream_and_decode_at_the_scored_length() {
        for cue in [CLIMB, ANSWER] {
            assert!(matches!(
                load_ogg(cue.path, true),
                AnySoundData::Streaming(_)
            ));
            let AnySoundData::Static(sound) = load_ogg(cue.path, false) else {
                unreachable!()
            };
            assert!((sound.duration().as_secs_f32() - cue.length).abs() < 0.05);
            assert_eq!(sound.sample_rate, 48_000);
            let mut stereo = false;
            let mut peak = 0_f32;
            for frame in sound.frames.iter() {
                assert!(frame.left.is_finite() && frame.right.is_finite());
                stereo |= (frame.left - frame.right).abs() > 0.01;
                peak = peak.max(frame.left.abs()).max(frame.right.abs());
            }
            assert!(stereo && (0.1..0.95).contains(&peak));
        }
    }
}
