//! What is playing, in any app that tells Windows about it.
use crate::{
    gfx::{Pixels, picture},
    shell::{Cmd, post},
};
use std::sync::{Mutex, OnceLock, mpsc::*};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Win32::{
        Foundation::E_FAIL,
        System::{
            Com::*,
            WinRT::CreateStreamOverRandomAccessStream,
        },
    },
    core::*,
};

#[derive(Clone, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub playing: bool,
}

pub enum Order {
    /// Something changed.
    Look,
    /// Another player is in use now.
    Player,
    Toggle,
    Next,
    Previous,
}

static NOW: Mutex<Option<(Track, Session)>> = Mutex::new(None);
static ORDERS: OnceLock<Sender<Order>> = OnceLock::new();

pub fn now() -> Option<Track> {
    NOW.lock().unwrap().as_ref().map(|n| n.0.clone())
}

pub fn order(o: Order) {
    if let Some(tx) = ORDERS.get() {
        _ = tx.send(o);
    }
}

/// Follows the player from a thread of its own, as every question goes to that program.
pub fn watch() {
    let (tx, rx) = channel();
    _ = ORDERS.set(tx);
    std::thread::spawn(move || {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        _ = follow(rx); // Some editions of Windows come without this.
    });
}

/// A player, and what to give back for its events.
struct Player(Session, i64, i64);

impl Player {
    fn new(s: Session) -> Result<Self> {
        let properties = s.MediaPropertiesChanged(&TypedEventHandler::new(|_, _| {
            order(Order::Look);
            Ok(())
        }))?;
        let playback = s.PlaybackInfoChanged(&TypedEventHandler::new(|_, _| {
            order(Order::Look);
            Ok(())
        }))?;
        Ok(Player(s, properties, playback))
    }

    fn track(&self) -> Result<Track> {
        let p = self.0.TryGetMediaPropertiesAsync()?.get()?;
        let playing = self.0.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing;
        Ok(Track { title: p.Title()?.to_string(), artist: p.Artist()?.to_string(), playing })
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        _ = self.0.RemoveMediaPropertiesChanged(self.1);
        _ = self.0.RemovePlaybackInfoChanged(self.2);
    }
}

fn follow(rx: Receiver<Order>) -> Result<()> {
    let manager = Manager::RequestAsync()?.get()?;
    manager.CurrentSessionChanged(&TypedEventHandler::new(|_, _| {
        order(Order::Player);
        Ok(())
    }))?;
    let current = || manager.GetCurrentSession().and_then(Player::new).ok();
    let mut player = current();
    loop {
        let track = player.as_ref().and_then(|p| p.track().ok()).filter(|t| !t.title.is_empty());
        let next = track.zip(player.as_ref().map(|p| p.0.clone()));
        let changed = {
            let mut now = NOW.lock().unwrap();
            let changed = now.as_ref().map(|n| &n.0) != next.as_ref().map(|n| &n.0);
            *now = next;
            changed
        };
        if changed {
            post(Cmd::Stats, 0);
        }
        let Ok(o) = rx.recv() else { return Ok(()) };
        let s = player.as_ref().map(|p| &p.0);
        match (o, s) {
            (Order::Player, _) => player = current(),
            (Order::Toggle, Some(s)) => _ = s.TryTogglePlayPauseAsync(),
            (Order::Next, Some(s)) => _ = s.TrySkipNextAsync(),
            (Order::Previous, Some(s)) => _ = s.TrySkipPreviousAsync(),
            _ => {}
        }
    }
}

/// The cover of what is playing, for `load_later`.
pub fn cover() -> Result<Pixels> {
    let session = NOW.lock().unwrap().as_ref().map(|n| n.1.clone()).ok_or(E_FAIL)?;
    // Waiting for the player is not allowed on a thread for windows, as `load_later` has.
    let read = move || unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let stream = session.TryGetMediaPropertiesAsync()?.get()?.Thumbnail()?.OpenReadAsync()?.get()?;
        picture(None, Some(&CreateStreamOverRandomAccessStream(&stream)?), (128, 128))
    };
    std::thread::spawn(read).join().unwrap_or(Err(E_FAIL.into()))
}
