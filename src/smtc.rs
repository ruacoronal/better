//! Windows ortam denetimleri: klavye ve kulaklık tuşları, ses menüsündeki "şu an çalan" kartı.
use crate::items::Item;
use crate::loader::{Msg, Tx};
use windows::core::{factory, HSTRING};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::*;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;

#[derive(Clone, Copy, Debug)]
pub enum Key {
    Play(bool),
    Next,
    Prev,
    Seek(f64),
}
pub struct Smtc {
    c: SystemMediaTransportControls,
    state: Option<(bool, i64)>,
}
fn span(s: f64) -> TimeSpan {
    TimeSpan { Duration: (s.max(0.0) * 1e7) as i64 }
}
impl Smtc {
    pub fn new(hwnd: HWND, tx: &Tx) -> Option<Smtc> {
        let make = || -> windows::core::Result<Smtc> {
            let i: ISystemMediaTransportControlsInterop = factory::<SystemMediaTransportControls, _>()?;
            let c: SystemMediaTransportControls = unsafe { i.GetForWindow(hwnd)? };
            c.SetIsPlayEnabled(true)?;
            c.SetIsPauseEnabled(true)?;
            c.SetIsNextEnabled(true)?;
            c.SetIsPreviousEnabled(true)?;
            let t = tx.clone();
            c.ButtonPressed(&TypedEventHandler::new(move |_, a: &Option<SystemMediaTransportControlsButtonPressedEventArgs>| {
                if let Some(a) = a {
                    let k = match a.Button()? {
                        SystemMediaTransportControlsButton::Play => Key::Play(true),
                        SystemMediaTransportControlsButton::Pause => Key::Play(false),
                        SystemMediaTransportControlsButton::Next => Key::Next,
                        SystemMediaTransportControlsButton::Previous => Key::Prev,
                        _ => return Ok(()),
                    };
                    t.send(Msg::Media(k));
                }
                Ok(())
            }))?;
            let t = tx.clone();
            c.PlaybackPositionChangeRequested(&TypedEventHandler::new(move |_, a: &Option<PlaybackPositionChangeRequestedEventArgs>| {
                if let Some(a) = a {
                    t.send(Msg::Media(Key::Seek(a.RequestedPlaybackPosition()?.Duration as f64 / 1e7)));
                }
                Ok(())
            }))?;
            Ok(Smtc { c, state: None })
        };
        make().ok()
    }
    /// Çalan parçanın adını ve kapağını Windows'a bildirir.
    pub fn show(&mut self, it: &Item, title: &str, artist: &str, album: &str) {
        let c = self.c.clone();
        let (p, t, a, al) = (it.path.clone(), title.to_string(), artist.to_string(), album.to_string());
        let audio = it.kind == crate::formats::Kind::Audio;
        let url = it.url;
        let _ = c.SetIsEnabled(true);
        // Kapak okuma diski bekleyebilir, arayüz beklemez.
        std::thread::spawn(move || {
            let r = || -> windows::core::Result<()> {
                let d = c.DisplayUpdater()?;
                d.ClearAll()?;
                if audio {
                    d.SetType(MediaPlaybackType::Music)?;
                    let m = d.MusicProperties()?;
                    m.SetTitle(&HSTRING::from(&t))?;
                    m.SetArtist(&HSTRING::from(&a))?;
                    m.SetAlbumTitle(&HSTRING::from(&al))?;
                    if let Some(b) = (!url).then(|| crate::audio::cover(&p)).flatten() {
                        let s = InMemoryRandomAccessStream::new()?;
                        let w = DataWriter::CreateDataWriter(&s)?;
                        w.WriteBytes(&b)?;
                        w.StoreAsync()?.get()?;
                        w.DetachStream()?;
                        s.Seek(0)?;
                        d.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&s)?)?;
                    }
                } else {
                    d.SetType(MediaPlaybackType::Video)?;
                    d.VideoProperties()?.SetTitle(&HSTRING::from(&t))?;
                }
                d.Update()
            };
            let _ = r();
        });
        self.state = None;
    }
    /// Oynatma durumu ve konumu; yalnız değiştiğinde ya da beş saniyede bir gönderilir.
    pub fn sync(&mut self, playing: bool, pos: f64, dur: f64) {
        let s = Some((playing, pos as i64 / 5));
        if self.state == s {
            return;
        }
        self.state = s;
        let r = || -> windows::core::Result<()> {
            self.c.SetPlaybackStatus(if playing { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused })?;
            let t = SystemMediaTransportControlsTimelineProperties::new()?;
            t.SetStartTime(span(0.0))?;
            t.SetMinSeekTime(span(0.0))?;
            t.SetEndTime(span(dur))?;
            t.SetMaxSeekTime(span(dur))?;
            t.SetPosition(span(pos))?;
            self.c.UpdateTimelineProperties(&t)
        };
        let _ = r();
    }
    pub fn stop(&mut self) {
        if self.state.take().is_some() {
            let _ = self.c.SetPlaybackStatus(MediaPlaybackStatus::Stopped);
            let _ = self.c.SetIsEnabled(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::*;
    /// Görünmez bir pencereyle: parça bilgisi Windows'a ulaşıyor mu?
    #[test]
    fn now_playing() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("t"), WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap();
            let (tx, _rx) = std::sync::mpsc::channel();
            let mut s = Smtc::new(h, &Tx(tx)).expect("ortam denetimleri açılamadı");
            s.show(&Item::file(std::path::Path::new("C:/yok.mp3")), "Gülpembe", "Barış Manço", "Albüm");
            std::thread::sleep(std::time::Duration::from_millis(400));
            s.sync(true, 12.0, 200.0);
            let m = s.c.DisplayUpdater().unwrap().MusicProperties().unwrap();
            assert_eq!((m.Title().unwrap().to_string(), m.Artist().unwrap().to_string()), ("Gülpembe".into(), "Barış Manço".into()));
            assert_eq!(s.c.PlaybackStatus().unwrap(), MediaPlaybackStatus::Playing);
            s.stop();
            let _ = DestroyWindow(h);
        }
    }
}
