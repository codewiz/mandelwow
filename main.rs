use cgmath::conv::array4x4;
use cgmath::{Euler, Matrix4, Rad, SquareMatrix, Vector3, Vector4, Zero};
use glium::{uniform, Program, Surface};
use glutin::context::NotCurrentGlContext;
use glutin::display::{GetGlDisplay, GlDisplay};
use mandelwow_lib::*;
use raw_window_handle::HasWindowHandle;
use std::f32::consts::PI;
use std::num::NonZeroU32;
use std::rc::Rc;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

#[cfg(target_os = "emscripten")]
use std::os::raw::{c_int, c_void};

fn gl_info(display: &Display) {
    if cfg!(feature = "logging") {
        let version = *display.get_opengl_version();
        let api = match version {
            glium::Version(glium::Api::Gl, _, _) => "OpenGL",
            glium::Version(glium::Api::GlEs, _, _) => "OpenGL ES",
        };
        println!(
            "{} context verson: {}",
            api,
            display.get_opengl_version_string()
        );
    }
}

const SEA_XSIZE: usize = 40;
const SEA_ZSIZE: usize = 25;

struct World {
    mandelwow_program: Rc<Program>,
    mandelwow_bounds: Cube,
    mandelwow_bbox: BoundingBox,
    bounding_box_enabled: bool,

    shaded_cube: ShadedCube,
    text: Text,

    sea: [[Vector3<f32>; SEA_ZSIZE]; SEA_XSIZE],

    // For the zoom animation synchronized to the drum-hits
    hit_time: f32,
    last_hit: f32,
}

impl World {
    pub fn new(display: &Display) -> World {
        let mandelwow_program = Rc::new(mandelwow::program(display));
        let bounding_box_program = Rc::new(bounding_box::solid_fill_program(display));
        let shaded_program = Rc::new(shaded_cube::shaded_program(display));

        // These are the bounds for the 3D slice of the 4D Mandelwow
        let mandelwow_bounds = Cube {
            xmin: -2.0,
            xmax: 0.7,
            ymin: -1.0,
            ymax: 1.0,
            zmin: -1.1,
            zmax: 1.1,
        };

        // Generate a wavy sea made of cubes
        let sea_xmin = -20.0f32;
        let sea_xmax = 20.0f32;
        let sea_y = -2.5;
        let sea_zmin = -2.0f32;
        let sea_zmax = -27.0f32;
        let sea_xstep = (sea_xmax - sea_xmin) / (SEA_XSIZE as f32);
        let sea_zstep = (sea_zmax - sea_zmin) / (SEA_ZSIZE as f32);
        println!("xstep={} ystep={:?}", sea_xstep, sea_zstep);

        let mut sea = [[Vector3::zero(); SEA_ZSIZE]; SEA_XSIZE];
        #[allow(clippy::needless_range_loop)]
        for x in 0..SEA_XSIZE {
            for z in 0..SEA_ZSIZE {
                sea[x][z] = Vector3 {
                    x: sea_xmin + (x as f32) * sea_xstep,
                    y: sea_y,
                    z: sea_zmin + (z as f32) * sea_zstep,
                };
            }
        }

        World {
            mandelwow_program,
            mandelwow_bbox: BoundingBox::new(display, &mandelwow_bounds, bounding_box_program),
            mandelwow_bounds,
            bounding_box_enabled: true,

            shaded_cube: ShadedCube::new(display, shaded_program),
            text: text::Text::new(display),
            sea,

            hit_time: 0.0,
            last_hit: 0.0,
        }
    }

    fn draw_frame(&self, display: &Display, camera: &support::camera::CameraState, t: f32) {
        let perspview = camera.get_perspview();

        let hit_delta = t - self.hit_time;
        let hit_scale = 1. / (1. + hit_delta * hit_delta * 15.0) + 1.;

        // Vary the wow factor to slice the Mandelwow along its 4th dimension.
        let wmin = -0.8;
        let wmax = 0.8;
        let wsize = wmax - wmin;
        let wow = (((t * 0.7).sin() + 1.0) / 2.0) * wsize + wmin;

        //println!("t={} w={:?} camera={:?}", t, w, camera.get_pos());

        let mut frame = display.draw();
        frame.clear_color_and_depth((0.1, 0.1, 0.1, 1.0), 1.0);

        let rotation = Matrix4::from(Euler {
            x: Rad(t.sin() / 3.),
            y: Rad(t.sin() / 2.),
            z: Rad(t / 1.5),
        });
        let z_trans = -3.0; // Send the model back a little bit so it fits the screen.
        let scale = Matrix4::from_diagonal(Vector4::new(hit_scale, hit_scale, hit_scale, 1.0));
        let model2 = Matrix4::from_translation(Vector3::unit_z() * z_trans) * rotation * scale;
        let model = array4x4(model2);

        // Draw the bounding box before the fractal, when the Z-buffer is still clear,
        // so the lines behind the semi-translucent areas will be drawn.
        if self.bounding_box_enabled {
            let uniforms = uniform! {
                model: model,
                view:  camera.get_view(),
                perspective: camera.get_perspective(),
            };
            self.mandelwow_bbox.draw(&mut frame, &uniforms);
        }

        let text_rot = Matrix4::from_angle_x(cgmath::Deg(-90.0f32));
        let text_pos = Matrix4::from_translation(Vector3 {
            x: 0.0,
            y: 0.501,
            z: 0.0f32,
        }) * text_rot;
        for x in 0..SEA_XSIZE {
            for z in 0..SEA_ZSIZE {
                let wave = ((x as f32 / SEA_XSIZE as f32 * PI * 5.0 + t * 2.0).sin()
                    + (z as f32 / SEA_ZSIZE as f32 * PI * 3.0 + t * 3.0).sin())
                    * 0.3;
                let model = Matrix4::from_translation(
                    self.sea[x][z]
                        + Vector3 {
                            x: 0.,
                            y: wave,
                            z: 0.,
                        },
                );
                let uniforms = uniform! {
                    model: array4x4(model),
                    perspview: perspview,
                    col: [(1. - wave).abs() * 0.5, 0.2, wave.abs()],
                };
                self.shaded_cube.draw(&mut frame, &uniforms);
                let model = model * text_pos;
                let c = (x + z * SEA_XSIZE) as u8 as char;
                self.text.draw(&mut frame, c, &model, &perspview);
            }
        }

        mandelwow::draw(
            display,
            &mut frame,
            &self.mandelwow_program,
            model,
            camera,
            &self.mandelwow_bounds,
            wow,
        );

        frame.finish().unwrap();
    }
}

#[cfg(target_os = "emscripten")]
#[allow(non_camel_case_types)]
type em_callback_func = unsafe extern "C" fn();
#[cfg(target_os = "emscripten")]
extern "C" {
    fn emscripten_set_main_loop(func: em_callback_func, fps: c_int, simulate_infinite_loop: c_int);
}

#[cfg(target_os = "emscripten")]
thread_local!(static MAIN_LOOP_CALLBACK: std::cell::RefCell<*mut c_void> =
              std::cell::RefCell::new(std::ptr::null_mut()));

#[cfg(target_os = "emscripten")]
pub fn set_main_loop_callback<F>(callback: F)
where
    F: FnMut() -> support::Action,
{
    MAIN_LOOP_CALLBACK.with(|log| {
        *log.borrow_mut() = &callback as *const _ as *mut c_void;
    });

    unsafe {
        emscripten_set_main_loop(wrapper::<F>, 0, 1);
    }

    unsafe extern "C" fn wrapper<F>()
    where
        F: FnMut() -> support::Action,
    {
        MAIN_LOOP_CALLBACK.with(|z| {
            let closure = *z.borrow_mut() as *mut F;
            (*closure)();
        });
    }
}

#[cfg(not(target_os = "emscripten"))]
pub fn set_main_loop_callback<F>(callback: F)
where
    F: FnMut() -> support::Action,
{
    support::start_loop(callback);
}

// Created in ApplicationHandler::resumed(), as winit 0.30 requires.
struct Graphics {
    window: Window,
    display: Display,
    world: World,
}

impl Graphics {
    fn new(event_loop: &ActiveEventLoop) -> Graphics {
        let window_attributes = Window::default_attributes()
            .with_title("MandelWow")
            //.with_inner_size(winit::dpi::LogicalSize::new(1280, 720))
            .with_visible(true);
        let config_template_builder = glutin::config::ConfigTemplateBuilder::new();
        let display_builder =
            glutin_winit::DisplayBuilder::new().with_window_attributes(Some(window_attributes));

        let (window, gl_config) = display_builder
            .build(event_loop, config_template_builder, |mut configs| {
                // Just use the first configuration since we don't have any special preferences here
                configs.next().unwrap()
            })
            .unwrap();
        let window = window.unwrap();
        let raw_window_handle = window.window_handle().unwrap().as_raw();
        let context_attributes = glutin::context::ContextAttributesBuilder::new();
        // macOS has no OpenGL ES; use a desktop core profile instead. The shaders
        // are adapted to it at load time (see shaders.rs).
        #[cfg(target_os = "macos")]
        let context_attributes = context_attributes
            .with_profile(glutin::context::GlProfile::Core)
            .with_context_api(glutin::context::ContextApi::OpenGl(Some(
                glutin::context::Version::new(3, 3),
            )));
        #[cfg(not(target_os = "macos"))]
        let context_attributes =
            context_attributes.with_context_api(glutin::context::ContextApi::Gles(None));
        let context_attributes = context_attributes.build(Some(raw_window_handle));
        let not_current_gl_context = unsafe {
            gl_config
                .display()
                .create_context(&gl_config, &context_attributes)
                .unwrap()
        };

        let (width, height) = window.inner_size().into();
        let attrs =
            glutin::surface::SurfaceAttributesBuilder::<glutin::surface::WindowSurface>::new()
                .build(
                    raw_window_handle,
                    NonZeroU32::new(width).unwrap(),
                    NonZeroU32::new(height).unwrap(),
                );

        let surface = unsafe {
            gl_config
                .display()
                .create_window_surface(&gl_config, &attrs)
                .unwrap()
        };
        let gl_context = not_current_gl_context.make_current(&surface).unwrap();
        let display = Display::from_context_surface(gl_context, surface).unwrap();

        gl_info(&display);
        let world = World::new(&display);

        Graphics {
            window,
            display,
            world,
        }
    }
}

struct App {
    soundplayer: sound::SoundPlayer,
    timer: Timer,
    camera: support::camera::CameraState,
    fullscreen: bool,
    graphics: Option<Graphics>,
}

impl App {
    // Called for every event: the camera moves by a fixed step per update.
    fn update(&mut self) {
        if let Some(g) = &mut self.graphics {
            let new_hit = sound::hit_event(&mut self.soundplayer);
            if new_hit > g.world.last_hit {
                g.world.hit_time = self.timer.t;
            }
            g.world.last_hit = new_hit;
        }
        self.camera.update();
    }

    fn key_pressed(&mut self, event_loop: &ActiveEventLoop, key: KeyCode) {
        let Some(g) = &mut self.graphics else {
            return;
        };
        match key {
            KeyCode::Escape | KeyCode::KeyQ => event_loop.exit(),
            KeyCode::KeyB => g.world.bounding_box_enabled ^= true,
            KeyCode::KeyP => self.timer.pause ^= true,
            KeyCode::PageUp => self.timer.t += 0.1,
            KeyCode::PageDown => self.timer.t -= 0.2,
            KeyCode::F10 => screenshot::take_screenshot(&g.display),
            KeyCode::F11 | KeyCode::Enter => {
                self.fullscreen ^= true;
                let fs = if self.fullscreen {
                    Some(winit::window::Fullscreen::Borderless(None))
                } else {
                    None
                };
                g.window.set_fullscreen(fs);
            }
            _ => (),
        }
    }
}

impl ApplicationHandler for App {
    fn new_events(&mut self, _event_loop: &ActiveEventLoop, _cause: StartCause) {
        self.update();
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.graphics.is_none() {
            self.graphics = Some(Graphics::new(event_loop));
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        self.camera.process_window_event(&event);
        self.update();

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if let PhysicalKey::Code(key) = event.physical_key {
                    self.key_pressed(event_loop, key);
                }
            }
            _ => (),
        }
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        self.camera.process_device_event(&event);
        self.update();
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        let t = self.timer.t;
        self.update();
        if let Some(g) = &self.graphics {
            self.timer.update();
            g.world.draw_frame(&g.display, &self.camera, t);
            g.window.request_redraw();
        }
    }
}

fn main() {
    let event_loop = EventLoop::new().expect("event loop building");

    let mut app = App {
        soundplayer: sound::start(),
        timer: Timer::new(),
        camera: support::camera::CameraState::new(),
        fullscreen: false,
        graphics: None,
    };
    event_loop.run_app(&mut app).unwrap();
}
