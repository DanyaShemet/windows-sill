//! Музика, що грає в будь-якій програмі: System Media Transport Controls. Окремий потік, лише події.

use crate::{icons, util::log};
use serde::{Deserialize, Serialize};
use std::{
    sync::{
        OnceLock,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Media::MediaPlaybackAutoRepeatMode,
    Storage::Streams::{DataReader, IRandomAccessStreamReference},
    Win32::System::Com::*,
    core::*,
};

const TICKS: f64 = 10_000_000.0;
/// Мілісекунд між 1601 і 1970 роком.
const EPOCH: i64 = 11_644_473_600_000;
const MAX_COVER: u64 = 8 * 1024 * 1024;
/// Між піснями програма може на мить зникнути або віддати порожню назву.
const BETWEEN_SONGS: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Media {
    /// AppUserModelID програми, а без нього назва її файлу.
    #[serde(skip)]
    pub app: String,
    pub title: String,
    pub artist: String,
    pub cover: Option<String>,
    pub playing: bool,
    pub previous: bool,
    pub next: bool,
    pub seek: bool,
    /// `None`, якщо програма цього не вміє.
    pub shuffle: Option<bool>,
    pub repeat: Option<bool>,
    /// Секунди. Нуль, якщо програма не каже тривалості.
    pub duration: f64,
    pub position: f64,
    /// Коли позиція була точною, мілісекунди Unix.
    pub at: i64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Toggle,
    Next,
    Previous,
    Seek(f64),
    Shuffle(bool),
    Repeat(bool),
}

enum Event {
    Session,
    Changed,
    Do(Action),
}

static EVENTS: OnceLock<Sender<Event>> = OnceLock::new();

fn post(event: Event) {
    if let Some(s) = EVENTS.get() {
        let _ = s.send(event);
    }
}

pub fn act(action: Action) {
    post(Event::Do(action));
}

pub fn start(listener: impl Fn(Option<Media>) + Send + 'static) {
    let (send, receive) = channel();
    let _ = EVENTS.set(send);
    thread::spawn(move || {
        if let Err(e) = run(receive, listener) {
            log(format!("media controls are not available: {e}"));
        }
    });
}

fn run(events: Receiver<Event>, listener: impl Fn(Option<Media>)) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let manager = Manager::RequestAsync()?.join()?;
    manager.CurrentSessionChanged(&TypedEventHandler::new(|_, _| {
        post(Event::Session);
        Ok(())
    }))?;
    let mut current: Option<Watched> = None;
    let mut last = None;
    let mut silent: Option<Instant> = None;
    post(Event::Session);
    loop {
        let first = match silent {
            None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(since) => events.recv_timeout(BETWEEN_SONGS.saturating_sub(since.elapsed())),
        };
        let first = match first {
            Ok(event) => event,
            Err(RecvTimeoutError::Timeout) => Event::Changed,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        // Зміна пісні приносить кілька подій поспіль, читаємо стан один раз.
        let mut sought = None;
        for event in std::iter::once(first).chain(events.try_iter()) {
            match event {
                Event::Session => current = manager.GetCurrentSession().ok().map(Watched::new),
                Event::Changed => {}
                Event::Do(action) => {
                    let Some(w) = &current else { continue };
                    match (perform(&w.session, action), action) {
                        (Ok(()), Action::Seek(seconds)) => sought = Some(seconds),
                        (Ok(()), _) => {}
                        (Err(e), _) => log(format!("media action {action:?}: {e}")),
                    }
                }
            }
        }
        let mut now = current.as_ref().and_then(|w| read(&w.session).ok()).filter(|m| !m.title.is_empty());
        // На паузі програма повідомляє нову позицію лише після відтворення.
        if let (Some(m), Some(seconds)) = (&mut now, sought) {
            m.position = seconds;
            m.at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        }
        if now.is_none() && last.is_some() && silent.get_or_insert_with(Instant::now).elapsed() < BETWEEN_SONGS {
            continue;
        }
        silent = None;
        if now != last {
            last.clone_from(&now);
            listener(now);
        }
    }
    Ok(())
}

/// Підписки сеансу. Знімаються разом із ним.
struct Watched {
    session: Session,
    tokens: [Result<i64>; 3],
}

impl Watched {
    fn new(session: Session) -> Self {
        let tokens = [
            session.MediaPropertiesChanged(&TypedEventHandler::new(|_, _| {
                post(Event::Changed);
                Ok(())
            })),
            session.PlaybackInfoChanged(&TypedEventHandler::new(|_, _| {
                post(Event::Changed);
                Ok(())
            })),
            session.TimelinePropertiesChanged(&TypedEventHandler::new(|_, _| {
                post(Event::Changed);
                Ok(())
            })),
        ];
        Self { session, tokens }
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        let [media, playback, timeline] = &self.tokens;
        if let Ok(t) = media {
            let _ = self.session.RemoveMediaPropertiesChanged(*t);
        }
        if let Ok(t) = playback {
            let _ = self.session.RemovePlaybackInfoChanged(*t);
        }
        if let Ok(t) = timeline {
            let _ = self.session.RemoveTimelinePropertiesChanged(*t);
        }
    }
}

fn read(session: &Session) -> Result<Media> {
    let properties = session.TryGetMediaPropertiesAsync()?.join()?;
    let info = session.GetPlaybackInfo()?;
    let controls = info.Controls()?;
    let timeline = session.GetTimelineProperties()?;
    let start = timeline.StartTime()?.duration;
    Ok(Media {
        app: session.SourceAppUserModelId()?.to_string_lossy(),
        title: properties.Title()?.to_string_lossy(),
        artist: properties.Artist()?.to_string_lossy(),
        cover: properties.Thumbnail().ok().and_then(|t| cover(&t).ok()),
        playing: info.PlaybackStatus()? == Status::Playing,
        previous: controls.IsPreviousEnabled()?,
        next: controls.IsNextEnabled()?,
        seek: controls.IsPlaybackPositionEnabled()?,
        shuffle: controls.IsShuffleEnabled()?.then(|| info.IsShuffleActive().and_then(|v| v.Value()).unwrap_or(false)),
        repeat: controls.IsRepeatEnabled()?.then(|| info.AutoRepeatMode().and_then(|v| v.Value()).is_ok_and(|m| m != MediaPlaybackAutoRepeatMode::None)),
        duration: (timeline.EndTime()?.duration - start).max(0) as f64 / TICKS,
        position: (timeline.Position()?.duration - start).max(0) as f64 / TICKS,
        at: timeline.LastUpdatedTime()?.universal_time / 10_000 - EPOCH,
    })
}

fn cover(source: &IRandomAccessStreamReference) -> Result<String> {
    let stream = source.OpenReadAsync()?.join()?;
    let size = stream.Size()?;
    if size == 0 || size > MAX_COVER {
        return Err(Error::empty());
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let loaded = reader.LoadAsync(size as u32)?.join()?;
    let mut bytes = vec![0; loaded as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(icons::store_image(bytes))
}

fn perform(session: &Session, action: Action) -> Result<()> {
    match action {
        Action::Toggle => session.TryTogglePlayPauseAsync()?,
        Action::Next => session.TrySkipNextAsync()?,
        Action::Previous => session.TrySkipPreviousAsync()?,
        Action::Shuffle(on) => session.TryChangeShuffleActiveAsync(on)?,
        Action::Repeat(on) => session.TryChangeAutoRepeatModeAsync(if on { MediaPlaybackAutoRepeatMode::List } else { MediaPlaybackAutoRepeatMode::None })?,
        Action::Seek(seconds) => {
            let start = session.GetTimelineProperties()?.StartTime()?.duration;
            session.TryChangePlaybackPositionAsync(start + (seconds * TICKS) as i64)?
        }
    }
    .join()?;
    Ok(())
}
