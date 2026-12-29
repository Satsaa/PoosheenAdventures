//! The window, on a desktop and on a page alike: hands input to the viewer and shows what it draws.
//! What differs between the two is a [`Host`].

use crate::frame::Overlay;
use crate::render::{Renderer, features, limits};
use crate::settings::{Level, What};
use crate::trail::Trail;
use crate::viewer::{Switch, Took, Viewer};
use crate::watch::{Next, Rescue, Watch, tried};
use crate::work;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use web_time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, Touch, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowAttributes, WindowId};

/// Where the viewer lives: what a desktop and a page do differently.
pub trait Host: 'static {
    fn window(&self) -> WindowAttributes;
    /// Called before each frame, to pass on what was wished for and to make worlds.
    fn turn(&mut self, viewer: &mut Viewer);
    /// Called after each frame.
    fn drawn(&mut self, _viewer: &Viewer, _took: Option<Took>, _card: &str) {}
    /// Something to lay over the picture.
    fn overlay(&mut self, _viewer: &Viewer, _window: (u32, u32)) -> Option<&Overlay> {
        None
    }
    /// A key the host wants for itself. True keeps it from the viewer.
    fn key(&mut self, _key: KeyCode, _text: Option<&str>, _viewer: &mut Viewer) -> bool {
        false
    }
    /// Pixels of the picture to one that the pointer is told of in: browsers may draw at another size than the
    /// screen's.
    fn stretch(&self) -> f64 {
        1.0
    }
    /// There is no picture any more, and none will come.
    fn failed(&mut self, why: &str);
    /// Something is wrong while the picture goes on or is about to come back. `None`: it is over.
    fn trouble(&mut self, says: Option<&str>);
    /// The number of what the window is drawn to: a page may lose it and get a new one. `None` in between.
    fn context(&self) -> Option<u32> {
        Some(0)
    }
    /// The picture can be no larger than this on either side, in pixels.
    fn at_most(&mut self, _side: u32) {}
    /// Whether it is a device held in one hand, with a card to match.
    fn hand(&self) -> bool {
        false
    }
    /// Whether somebody wants something, so that the next picture should not wait.
    fn wished(&self) -> bool {
        false
    }
}

struct Card {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
    info: wgpu::AdapterInfo,
    name: String,
    watch: Watch,
    /// See [`Host::context`].
    context: Option<u32>,
    /// When it was got.
    since: Instant,
    way: UnderWay,
    trail: Trail,
    /// Whether its times were taken in the last picture, and which area that showed.
    timed: bool,
    area: Option<usize>,
}

/// The pictures a card was given and has not finished. A page is called for every picture of the screen, however far
/// behind the card is, and each one that waits keeps all it needs: without an end to it a slow card falls minutes behind
/// and runs out of memory.
struct UnderWay {
    many: Arc<AtomicU32>,
    /// When the last one was given.
    last: Instant,
}

impl UnderWay {
    /// One that is drawn and one that is ready, so that the card never waits.
    const MOST: u32 = 2;
    /// A card that says nothing for so long is given another all the same.
    const SILENT: Duration = Duration::from_secs(5);

    fn new() -> Self {
        Self {
            many: Arc::default(),
            last: Instant::now(),
        }
    }

    fn full(&self) -> bool {
        self.many.load(Ordering::Relaxed) >= Self::MOST && self.last.elapsed() < Self::SILENT
    }

    /// Everything given to the card so far belongs to one more picture.
    fn add(&mut self, queue: &wgpu::Queue, done: impl FnOnce() + Send + 'static) {
        self.last = Instant::now();
        self.many.fetch_add(1, Ordering::Relaxed);
        let many = self.many.clone();
        queue.on_submitted_work_done(move || {
            many.fetch_sub(1, Ordering::Relaxed);
            done();
        });
    }
}

enum News {
    Card(Box<Result<Card, String>>),
}

/// After so long without anybody doing anything, pictures come more slowly.
const REST: Duration = Duration::from_secs(1);
/// Between two pictures then: of the world, where leaves and water move, and of what hardly shows it: the
/// map, where nothing moves, and a world behind something else.
const SLOW: [Duration; 2] = [Duration::from_millis(50), Duration::from_secs(1)];

struct App<H> {
    host: H,
    viewer: Viewer,
    window: Option<Arc<Window>>,
    card: Option<Card>,
    rescue: Rescue,
    news: EventLoopProxy<News>,
    last: Instant,
    /// When somebody last did something, or a picture was not yet whole.
    stirred: Instant,
    held: Vec<KeyCode>,
    mouse: PhysicalPosition<f64>,
    /// Where the button went down, and whether it has moved enough since to be a drag.
    pressed: Option<(PhysicalPosition<f64>, bool)>,
    fingers: BTreeMap<u64, PhysicalPosition<f64>>,
    /// The wheel's way since the last step, for wheels that count in pixels.
    wheel: f64,
}

/// Opens a window and stays until it is closed. On a page it returns at once and goes on by itself.
///
/// # Errors
/// When there is no screen.
pub fn run<H: Host>(host: H, viewer: Viewer) -> Result<(), String> {
    let events = EventLoop::<News>::with_user_event()
        .build()
        .map_err(|e| e.to_string())?;
    let app = App {
        host,
        viewer,
        window: None,
        card: None,
        rescue: Rescue::default(),
        news: events.create_proxy(),
        last: Instant::now(),
        stirred: Instant::now(),
        held: Vec::new(),
        mouse: PhysicalPosition::default(),
        pressed: None,
        fingers: BTreeMap::new(),
        wheel: 0.0,
    };
    #[cfg(target_arch = "wasm32")]
    {
        use winit::platform::web::EventLoopExtWebSys as _;
        events.spawn_app(app);
        Ok(())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut app = app;
        events.run_app(&mut app).map_err(|e| e.to_string())
    }
}

async fn card(window: Arc<Window>, context: Option<u32>) -> Result<Card, String> {
    let text = |e: &dyn std::fmt::Display| e.to_string();
    let instance = wgpu::util::new_instance_with_webgpu_detection(
        wgpu::InstanceDescriptor::new_without_display_handle_from_env(),
    )
    .await;
    let size = window.inner_size();
    let surface = instance
        .create_surface(wgpu::SurfaceTarget::from(window))
        .map_err(|e| text(&e))?;
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        })
        .await
        .map_err(|e| text(&e))?;
    // What goes by the name of a clock in OpenGL is there for few cards, and in no browser.
    let without = if adapter.get_info().backend == wgpu::Backend::Gl {
        wgpu::Features::TIMESTAMP_QUERY
    } else {
        wgpu::Features::empty()
    };
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            required_features: features(&adapter) - without,
            required_limits: limits(&adapter),
            ..Default::default()
        })
        .await
        .map_err(|e| text(&e))?;
    let watch = Watch::over(&device);
    let mut config = surface
        .get_default_config(&adapter, size.width.max(1), size.height.max(1))
        .ok_or("this card cannot draw to this window")?;
    // Colors are final when they leave the renderer, so a plain format is preferred.
    let formats = surface.get_capabilities(&adapter).formats;
    if let Some(f) = formats.iter().find(|f| **f == f.remove_srgb_suffix()) {
        config.format = *f;
    }
    config.present_mode = wgpu::PresentMode::AutoVsync;
    surface.configure(&device, &config);
    let info = adapter.get_info();
    let format = config.format;
    let renderer = tried(&device, || Renderer::new(device.clone(), queue, format)).await?;
    Ok(Card {
        renderer,
        surface,
        config,
        name: format!("{} ({:?})", info.name, info.backend),
        info,
        watch,
        context,
        since: Instant::now(),
        way: UnderWay::new(),
        trail: Trail::default(),
        timed: false,
        area: None,
    })
}

/// What a card can draw of a window.
fn fits((w, h): (u32, u32), most: u32) -> (u32, u32) {
    (w.min(most), h.min(most))
}

impl<H: Host> App<H> {
    fn resize(&mut self, w: u32, h: u32) {
        let Some(c) = &mut self.card else {
            return self.viewer.resize(w, h);
        };
        let most = c.renderer.device().limits().max_texture_dimension_2d;
        self.host.at_most(most);
        // The same for both, or the pixels would not be whole ones.
        let (w, h) = fits((w, h), most);
        self.viewer.resize(w, h);
        if w > 0 && h > 0 {
            (c.config.width, c.config.height) = (w, h);
            c.surface.configure(c.renderer.device(), &c.config);
            c.trail.event(format!("window {w}x{h}"));
        }
    }

    /// Asks for a card, which comes as [`News`].
    fn get_card(&self) {
        let Some(window) = self.window.clone() else {
            return;
        };
        let (news, context) = (self.news.clone(), self.host.context());
        let get = async move {
            let got = card(window, context).await;
            // Failing to tell means the window is already gone.
            let _ = news.send_event(News::Card(Box::new(got)));
        };
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(get);
        #[cfg(not(target_arch = "wasm32"))]
        pollster::block_on(get);
    }

    /// Hears what the card has to say, and sees to a new one when it is gone.
    fn look_after(&mut self, seconds: f64, events: &ActiveEventLoop) {
        let context = self.host.context();
        if let Some(c) = &self.card {
            let said = c.watch.take();
            let taken = context != c.context;
            let lost = said
                .lost
                .or_else(|| taken.then(|| ("the browser took it away".into(), Instant::now())));
            if let Some((why, end)) = lost {
                // The card's own words are long and cut short, and tell little.
                let (held, most) = crate::owned::held();
                let long = c.since.elapsed().as_secs();
                let trail = c.trail.tell(end);
                let place = self.viewer.whereabouts();
                let why = format!(
                    "after {long} s with {held} MB on it, {most} at most: {why}).\n\n{}\n{place}\n{trail}",
                    c.name
                );
                self.viewer.lost = Some(why.clone());
                self.card = None;
                if self.rescue.lose() {
                    self.host.trouble(Some(&format!(
                        "The graphics card was lost, and the picture begins again by itself. A picture of this helps to find out why.\n\nLost {why}"
                    )));
                } else {
                    self.host
                        .failed(&format!("the graphics card was lost again {why}"));
                    events.exit();
                }
                return;
            }
            if let Some(why) = said.wrong {
                self.host.trouble(Some(&format!(
                    "The graphics card refused a part of the picture: {why}"
                )));
            }
        }
        match self.rescue.pass(seconds, context.is_some()) {
            Next::Wait => {}
            Next::Begin => self.get_card(),
            Next::GiveUp => {
                self.host
                    .failed("the graphics card was lost and did not come back");
                events.exit();
            }
        }
    }

    fn middle(&self) -> (f64, f64) {
        self.card.as_ref().map_or((0.0, 0.0), |c| {
            (
                f64::from(c.config.width) / 2.0,
                f64::from(c.config.height) / 2.0,
            )
        })
    }

    fn held_keys(&mut self, seconds: f64) {
        let way = |k: &KeyCode| match k {
            KeyCode::ArrowLeft | KeyCode::KeyA => (1.0, 0.0),
            KeyCode::ArrowRight | KeyCode::KeyD => (-1.0, 0.0),
            KeyCode::ArrowUp | KeyCode::KeyW => (0.0, 1.0),
            KeyCode::ArrowDown | KeyCode::KeyS => (0.0, -1.0),
            _ => (0.0, 0.0),
        };
        let (x, y) = self
            .held
            .iter()
            .map(way)
            .fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
        if x != 0.0 || y != 0.0 {
            let by = 900.0 * seconds;
            self.viewer.drag(x * by, y * by);
        }
        let turn = |k: &KeyCode| match k {
            KeyCode::BracketLeft | KeyCode::Comma => -1.0,
            KeyCode::BracketRight | KeyCode::Period => 1.0,
            _ => 0.0,
        };
        let turn: f64 = self.held.iter().map(turn).sum();
        if turn != 0.0 {
            let hour = self.viewer.settings.hour + (turn * seconds * 4.0) as f32;
            self.viewer.set_hour(hour);
        }
    }

    fn key(&mut self, key: KeyCode) {
        let (x, y) = self.middle();
        let v = &mut self.viewer;
        match key {
            KeyCode::Equal | KeyCode::NumpadAdd => v.step_zoom(1, x, y),
            KeyCode::Minus | KeyCode::NumpadSubtract => v.step_zoom(-1, x, y),
            KeyCode::KeyL => v.flip(Switch::Lamps),
            KeyCode::KeyH => v.flip(Switch::Shadows),
            KeyCode::KeyP => v.flip(Switch::Particles),
            KeyCode::Space => v.flip(Switch::Playing),
            KeyCode::KeyM => v.flip_map(),
            KeyCode::KeyX => v.draw_by(|g| g.turn(What::Density, 1)),
            KeyCode::KeyB | KeyCode::Backspace => v.back(),
            KeyCode::KeyF => {
                if v.following().is_some() {
                    v.follow(None);
                } else {
                    v.follow_near(x, y);
                }
            }
            KeyCode::PageDown | KeyCode::PageUp => {
                let (n, now) = (v.areas().0.len(), v.areas().1);
                if n > 0 {
                    let step = if key == KeyCode::PageDown { 1 } else { n - 1 };
                    v.go((now + step) % n, None);
                }
            }
            KeyCode::KeyN => v.set_hour(v.settings.hour + 24.0),
            KeyCode::KeyV => v.set_hour(v.settings.hour - 24.0),
            KeyCode::Digit0 => v.turn_page(),
            KeyCode::Escape => {
                if !v.leave_sheets() {
                    v.give_up();
                }
            }
            _ => {
                let digits = [
                    KeyCode::Digit1,
                    KeyCode::Digit2,
                    KeyCode::Digit3,
                    KeyCode::Digit4,
                    KeyCode::Digit5,
                    KeyCode::Digit6,
                    KeyCode::Digit7,
                    KeyCode::Digit8,
                    KeyCode::Digit9,
                ];
                let name = digits
                    .iter()
                    .position(|d| *d == key)
                    .and_then(|i| v.events().get(v.page() + i).map(|e| e.0.to_owned()));
                if let Some(name) = name {
                    v.press_event(&name);
                }
            }
        }
    }

    fn on_picture(&self, at: PhysicalPosition<f64>) -> PhysicalPosition<f64> {
        let by = self.host.stretch();
        PhysicalPosition::new(at.x * by, at.y * by)
    }

    fn moved(&mut self, to: PhysicalPosition<f64>) {
        let from = std::mem::replace(&mut self.mouse, to);
        let Some((start, dragging)) = &mut self.pressed else {
            return;
        };
        let far = (to.x - start.x).hypot(to.y - start.y) > 6.0;
        if !*dragging && far {
            *dragging = true;
            let start = *start;
            self.viewer.drag(to.x - start.x, to.y - start.y);
        } else if *dragging {
            self.viewer.drag(to.x - from.x, to.y - from.y);
        }
    }

    fn released(&mut self) {
        if let Some((at, false)) = self.pressed.take() {
            self.viewer.click(at.x, at.y);
        }
    }

    fn touch(&mut self, t: Touch) {
        let spread = |f: &BTreeMap<u64, PhysicalPosition<f64>>| {
            let mut p = f.values();
            let (a, b) = (p.next()?, p.next()?);
            Some((
                (a.x - b.x).hypot(a.y - b.y).max(1.0),
                PhysicalPosition::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0),
            ))
        };
        let before = spread(&self.fingers);
        match t.phase {
            TouchPhase::Started => {
                self.fingers.insert(t.id, t.location);
                if self.fingers.len() == 1 {
                    self.mouse = t.location;
                    self.pressed = Some((t.location, false));
                } else {
                    // The first finger is no longer about to click.
                    self.pressed = None;
                }
            }
            TouchPhase::Moved => {
                self.fingers.insert(t.id, t.location);
                if let (Some((was, middle)), Some((is, now))) = (before, spread(&self.fingers)) {
                    self.viewer.drag(now.x - middle.x, now.y - middle.y);
                    self.viewer.pinch(is / was, now.x, now.y);
                } else {
                    self.moved(t.location);
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.fingers.remove(&t.id);
                self.viewer.pinch_ends();
                if t.phase == TouchPhase::Ended && self.fingers.is_empty() {
                    self.released();
                }
                self.pressed = None;
                // The finger that stays goes on dragging from where it is.
                if let Some(p) = self.fingers.values().next() {
                    self.mouse = *p;
                    self.pressed = Some((*p, true));
                }
            }
        }
    }

    fn draw(&mut self, events: &ActiveEventLoop) {
        let now = Instant::now();
        let timed = self.viewer.gauge.wants();
        let busy = !self.held.is_empty() || self.viewer.settings.playing;
        if busy || timed || self.host.wished() {
            self.stirred = now;
        }
        let resting = self.viewer.behind || now - self.stirred > REST;
        let mut held = self.viewer.graphics().between();
        if resting {
            held = held.max(SLOW[usize::from(self.viewer.behind || self.viewer.on_map())]);
        }
        let left = held.saturating_sub(now - self.last);
        if !left.is_zero() {
            // A page is called again with the next picture of the screen; a window would be at once.
            #[cfg(not(target_arch = "wasm32"))]
            std::thread::sleep(left.min(Duration::from_millis(15)));
            return;
        }
        if let Some(c) = &self.card {
            // Only a browser with a card of its own tells by itself.
            let _ = c.renderer.device().poll(wgpu::PollType::Poll);
            if c.way.full() {
                #[cfg(not(target_arch = "wasm32"))]
                std::thread::sleep(Duration::from_millis(1));
                return;
            }
        }
        let seconds = (now - self.last).as_secs_f64();
        self.last = now;
        self.host.turn(&mut self.viewer);
        self.held_keys(seconds.min(0.1));
        self.viewer.advance(seconds);
        self.look_after(seconds, events);
        let Some(c) = &mut self.card else { return };
        use wgpu::CurrentSurfaceTexture as Got;
        let begun = Instant::now();
        let (target, stale) = match c.surface.get_current_texture() {
            Got::Success(t) => (t, false),
            Got::Suboptimal(t) => (t, true),
            Got::Outdated | Got::Lost => {
                c.surface.configure(c.renderer.device(), &c.config);
                return;
            }
            _ => return,
        };
        let mut wait = begun.elapsed();
        let view = target.texture.create_view(&Default::default());
        let window = (c.config.width, c.config.height);
        let overlay = self.host.overlay(&self.viewer, window);
        c.renderer.take_time(timed);
        let mut took = self.viewer.draw(&mut c.renderer, &view, overlay);
        if took.is_none() {
            c.renderer.blank(&view, overlay);
        }
        let begun = Instant::now();
        c.renderer.queue().present(target);
        let shadows = took.as_ref().map_or(0, |t| t.stats.anew);
        c.way
            .add(c.renderer.queue(), c.trail.give(&work::take(), shadows));
        if timed != c.timed {
            c.timed = timed;
            c.trail.event(if timed {
                "begins to take times"
            } else {
                "takes no more times"
            });
        }
        let area = self.viewer.area_shown();
        if area != c.area {
            c.area = area;
            c.trail.event(format!("goes to {area:?}"));
        }
        wait += begun.elapsed();
        if let Some(took) = &mut took {
            took.wait = wait;
        }
        if let Some(took) = took.filter(|_| timed) {
            let ratio = self.window.as_ref().map_or(1.0, |w| w.scale_factor());
            let times = c.renderer.card_time(false);
            self.viewer.timed(seconds, &took, times, (&c.name, ratio));
        }
        if stale {
            c.surface.configure(c.renderer.device(), &c.config);
        }
        if took.is_some_and(|t| t.stats.waiting > 0) {
            // Making what is still missing takes time of its own.
            self.stirred = now;
        } else {
            self.viewer.paced(seconds, held.as_secs_f64(), resting);
        }
        self.host.drawn(&self.viewer, took, &c.name);
    }
}

impl<H: Host> ApplicationHandler<News> for App<H> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let window = match events.create_window(self.host.window()) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.host.failed(&e.to_string());
                return events.exit();
            }
        };
        self.window = Some(window);
        self.get_card();
    }

    fn user_event(&mut self, events: &ActiveEventLoop, News::Card(got): News) {
        match *got {
            Ok(c) => {
                let level = Level::first(&c.info, self.host.hand());
                self.viewer.draw_by(|g| g.begin(level));
                self.card = Some(c);
                if self.rescue.was_needed() {
                    self.host.trouble(None);
                }
                self.last = Instant::now();
                if let Some(w) = self.window.clone() {
                    let size = w.inner_size();
                    self.resize(size.width, size.height);
                    w.request_redraw();
                }
            }
            Err(e) => {
                self.host.failed(&e);
                events.exit();
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if !matches!(event, WindowEvent::RedrawRequested) {
            self.stirred = Instant::now();
        }
        match event {
            WindowEvent::CloseRequested => {
                self.host.turn(&mut self.viewer);
                events.exit();
            }
            WindowEvent::Resized(s) => self.resize(s.width, s.height),
            WindowEvent::RedrawRequested => {
                self.draw(events);
                // Everything moves, so there is always a next frame.
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::Focused(false) => self.held.clear(),
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key) = event.physical_key else {
                    return;
                };
                if event.state == ElementState::Released {
                    self.held.retain(|k| *k != key);
                    return;
                }
                if self.host.key(key, event.text.as_deref(), &mut self.viewer) {
                    return;
                }
                if !event.repeat {
                    self.held.push(key);
                    self.key(key);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let position = self.on_picture(position);
                self.moved(position);
                let at = self.pressed.is_none().then_some((position.x, position.y));
                self.viewer.point(at);
            }
            WindowEvent::CursorLeft { .. } => self.viewer.point(None),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                if state == ElementState::Pressed {
                    self.pressed = Some((self.mouse, false));
                } else {
                    self.released();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let way = match delta {
                    MouseScrollDelta::LineDelta(_, y) => f64::from(y),
                    MouseScrollDelta::PixelDelta(p) => p.y / 100.0,
                };
                // A turn the other way starts afresh.
                if way * self.wheel < 0.0 {
                    self.wheel = 0.0;
                }
                self.wheel += way;
                while self.wheel.abs() > 0.99 {
                    let step = self.wheel.signum();
                    self.viewer
                        .step_zoom(step as i32, self.mouse.x, self.mouse.y);
                    self.wheel -= step;
                }
            }
            WindowEvent::PinchGesture { delta, phase, .. } => {
                self.viewer.pinch(1.0 + delta, self.mouse.x, self.mouse.y);
                if phase == TouchPhase::Ended {
                    self.viewer.pinch_ends();
                }
            }
            WindowEvent::Touch(t) => self.touch(Touch {
                location: self.on_picture(t.location),
                ..t
            }),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fits;

    #[test]
    fn a_window_is_cut_to_what_the_card_can_draw() {
        assert_eq!(fits((5120, 1440), 4096), (4096, 1440));
        assert_eq!(fits((800, 600), 4096), (800, 600));
        assert_eq!(fits((0, 0), 4096), (0, 0));
    }
}
