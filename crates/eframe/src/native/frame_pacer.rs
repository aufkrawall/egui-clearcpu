//! CLEARCPU (#22): limits a renderer that nothing else paces to the refresh rate of the display.
//!
//! A present of the CPU renderer returns at once on Windows and X11. Without a limit, everything
//! that repaints continuously (a spinner, a fading scroll bar) runs as fast as the CPU allows.

use core::time::Duration;
use std::time::Instant;

use winit::window::Window;

/// Decides when the next frame of one window may start.
///
/// Repaints that the app asks for wait for the next slot, and there is one slot per display
/// refresh. A frame that shows new input does not wait, see [`Self::on_input`].
#[derive(Default)]
pub(super) struct FramePacer {
    /// The earliest start of the next frame.
    next_slot: Option<Instant>,

    #[cfg(target_os = "windows")]
    fallback_timer: fallback_timer::FallbackTimer,
}

impl FramePacer {
    /// Call this when a frame starts. `interval_secs` is the time between two refreshes, or `None`
    /// if something else already paces this window.
    pub fn on_frame_start(&mut self, now: Instant, interval_secs: Option<f32>) {
        #[cfg(target_os = "windows")]
        self.fallback_timer.stop();

        let previous_slot = self.next_slot.take();
        let Some(interval) = interval_secs.and_then(plausible_interval) else {
            return;
        };
        // The event loop always wakes up a little late. Counting from the slot instead of from
        // `now` keeps that from adding up to a lower frame rate.
        let start = previous_slot
            .filter(|slot| *slot <= now && now.duration_since(*slot) < interval)
            .unwrap_or(now);
        self.next_slot = Some(start + interval);
    }

    /// Call this for input that has to be shown at once. The next frame does not wait.
    pub fn on_input(&mut self) {
        self.next_slot = None;
    }

    /// When a frame that is wanted `now` has to wait: until when?
    pub fn wait_until(&self, now: Instant) -> Option<Instant> {
        self.next_slot.filter(|slot| now < *slot)
    }

    /// Like [`Self::wait_until`], but also makes sure that the window is painted if the event loop
    /// cannot wake up at that time.
    #[cfg_attr(
        not(target_os = "windows"),
        expect(clippy::needless_pass_by_ref_mut, reason = "Windows starts a timer")
    )]
    pub fn postpone(&mut self, window: &Window, now: Instant) -> Option<Instant> {
        let slot = self.wait_until(now)?;
        #[cfg(target_os = "windows")]
        self.fallback_timer.start(window, slot.duration_since(now));
        #[cfg(not(target_os = "windows"))]
        let _ = window;
        Some(slot)
    }
}

/// An interval that is not a plausible duration paces nothing rather than stalling the window.
fn plausible_interval(secs: f32) -> Option<Duration> {
    Duration::try_from_secs_f32(secs)
        .ok()
        .filter(|interval| !interval.is_zero() && *interval <= Duration::from_secs(1))
}

/// Keeps animations running while the user moves or resizes the window or has its system menu open.
///
/// Windows then runs its own message loop. winit does not get to wait for
/// [`ControlFlow::WaitUntil`](winit::event_loop::ControlFlow::WaitUntil), so a postponed frame
/// would only be painted when some other event arrives. A window timer works in every loop. It is
/// too coarse to pace the frames otherwise, so it only fires if the regular wake-up is overdue.
#[cfg(target_os = "windows")]
mod fallback_timer {
    use core::{ptr, time::Duration};

    use windows_sys::Win32::{
        Foundation::HWND,
        Graphics::Gdi::{RDW_INTERNALPAINT, RedrawWindow},
        UI::WindowsAndMessaging::{KillTimer, SetTimer},
    };
    use winit::{
        raw_window_handle::{HasWindowHandle as _, RawWindowHandle},
        window::Window,
    };

    /// Any number that nothing else uses for a timer of the same window.
    const TIMER_ID: usize = 0xC1EA_2C90;

    /// How much later than the regular wake-up the timer is set to fire.
    ///
    /// Windows counts these timers in ticks of up to 15.6 ms and can fire them a tick early.
    /// With a smaller margin, some frames came before their slot.
    const MARGIN: Duration = Duration::from_millis(17);

    #[derive(Default)]
    pub struct FallbackTimer {
        /// The window with a running timer.
        running: Option<HWND>,
    }

    impl FallbackTimer {
        /// Starts or restarts the timer.
        pub fn start(&mut self, window: &Window, delay: Duration) {
            let Ok(handle) = window.window_handle() else {
                return;
            };
            let RawWindowHandle::Win32(handle) = handle.as_raw() else {
                return;
            };
            let hwnd = handle.hwnd.get() as HWND;
            let delay_ms = u32::try_from((delay + MARGIN).as_millis()).unwrap_or(u32::MAX);
            // SAFETY: `hwnd` is a live window of this thread, and `on_timer` has the signature
            // of a `TIMERPROC`.
            #[expect(unsafe_code)]
            let timer = unsafe { SetTimer(hwnd, TIMER_ID, delay_ms, Some(on_timer)) };
            self.running = (timer != 0).then_some(hwnd);
        }

        pub fn stop(&mut self) {
            if let Some(hwnd) = self.running.take() {
                // SAFETY: only takes plain values. It fails harmlessly if the timer or the
                // window is gone.
                #[expect(unsafe_code)]
                unsafe {
                    KillTimer(hwnd, TIMER_ID);
                }
            }
        }
    }

    #[expect(unsafe_code)]
    unsafe extern "system" fn on_timer(hwnd: HWND, _message: u32, id: usize, _time: u32) {
        // SAFETY: Windows calls this on the thread of the live window `hwnd`. The null pointer
        // stands for the whole window. This only posts a `WM_PAINT`, like
        // `Window::request_redraw`.
        unsafe {
            KillTimer(hwnd, id);
            RedrawWindow(hwnd, ptr::null(), ptr::null_mut(), RDW_INTERNALPAINT);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui::mutex::Mutex;

    use super::*;

    const REFRESH_RATE: f32 = 60.0;
    const INTERVAL: f32 = 1.0 / REFRESH_RATE;

    /// Runs `ui` for one second on a simulated clock, the way the event loop does: a frame starts
    /// once it was requested and the pacer lets it. Returns the number of frames.
    fn frames_per_second(paced: bool, mut ui: impl FnMut(&mut egui::Ui)) -> usize {
        /// A frame costs this much, and the event loop wakes up late by as much.
        const FRAME_COST: Duration = Duration::from_micros(200);

        let ctx = egui::Context::default();
        let requested_delay = Arc::new(Mutex::new(Some(Duration::ZERO)));
        ctx.set_request_repaint_callback({
            let requested_delay = Arc::clone(&requested_delay);
            move |info| {
                let mut requested = requested_delay.lock();
                *requested = Some(requested.map_or(info.delay, |delay| delay.min(info.delay)));
            }
        });

        let mut pacer = FramePacer::default();
        let start = Instant::now();
        let mut now = start;
        let mut frames = 0;
        loop {
            // Not `while let`: that would hold the lock while the frame runs.
            let requested = requested_delay.lock().take();
            let Some(delay) = requested else {
                break; // nothing left to animate
            };
            now += delay;
            now = pacer.wait_until(now).unwrap_or(now) + FRAME_COST;
            let time = now - start;
            if Duration::from_secs(1) <= time {
                break;
            }
            pacer.on_frame_start(now, paced.then_some(INTERVAL));
            frames += 1;
            ctx.run_ui(
                egui::RawInput {
                    time: Some(time.as_secs_f64()),
                    predicted_dt: INTERVAL,
                    ..Default::default()
                },
                &mut ui,
            )
            .drop_without_applying_deltas();
        }
        frames
    }

    fn spinner(ui: &mut egui::Ui) {
        ui.spinner();
    }

    #[test]
    fn a_spinner_draws_one_frame_per_refresh() {
        let frames = frames_per_second(true, spinner);
        assert!((59..=61).contains(&frames), "{frames} frames at 60 Hz");

        // The simulation does not limit anything by itself.
        let unpaced = frames_per_second(false, spinner);
        assert!(1000 < unpaced, "{unpaced} frames without a pacer");
    }

    #[test]
    fn an_animation_draws_one_frame_per_refresh_and_then_stops() {
        // Half a second, so that it ends within the simulated one.
        let mut visible = true;
        let fade = |ui: &mut egui::Ui| {
            ui.animate_bool_with_time(egui::Id::unique("fade"), visible, 0.5);
            visible = false; // the first frame shows it, the second one starts to fade it out
        };
        let frames = frames_per_second(true, fade);
        assert!((20..=40).contains(&frames), "{frames} frames at 60 Hz");
    }

    #[test]
    fn a_frame_with_new_input_does_not_wait() {
        let mut pacer = FramePacer::default();
        let t0 = Instant::now();
        let soon = t0 + Duration::from_millis(1);
        pacer.on_frame_start(t0, Some(INTERVAL));
        assert!(pacer.wait_until(soon).is_some());

        pacer.on_input();
        assert_eq!(pacer.wait_until(soon), None);

        // The frame for the input is a frame like any other: an animation waits for its end.
        pacer.on_frame_start(soon, Some(INTERVAL));
        assert_eq!(
            pacer.wait_until(soon),
            Some(soon + Duration::from_secs_f32(INTERVAL))
        );
    }

    #[test]
    fn the_first_frame_after_a_pause_does_not_wait() {
        let mut pacer = FramePacer::default();
        let t0 = Instant::now();
        assert_eq!(pacer.wait_until(t0), None);

        pacer.on_frame_start(t0, Some(INTERVAL));
        let later = t0 + Duration::from_millis(500);
        assert_eq!(pacer.wait_until(later), None);

        // A new series of slots starts with this frame.
        pacer.on_frame_start(later, Some(INTERVAL));
        assert_eq!(
            pacer.wait_until(later),
            Some(later + Duration::from_secs_f32(INTERVAL))
        );
    }

    #[test]
    fn implausible_intervals_pace_nothing() {
        let t0 = Instant::now();
        for interval in [
            None,
            Some(0.0),
            Some(-1.0),
            Some(f32::NAN),
            Some(f32::INFINITY),
            Some(5.0),
        ] {
            let mut pacer = FramePacer::default();
            pacer.on_frame_start(t0, interval);
            assert_eq!(pacer.wait_until(t0), None, "{interval:?}");
        }
    }
}
