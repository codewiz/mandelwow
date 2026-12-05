use crate::Display;
use glium::{Api, Program, Version};
use std::borrow::Cow;

const GLES_HEADER: &str = "#version 300 es";
const GL_HEADER: &str = "#version 330 core";

/// The shaders are written in GLSL ES 3.00. Desktop OpenGL contexts (e.g. on
/// macOS, which has no OpenGL ES) don't accept that dialect, but GLSL 3.30 is
/// close enough that swapping the version directive is sufficient.
fn adapt<'a>(display: &Display, src: &'a str) -> Cow<'a, str> {
    match *display.get_opengl_version() {
        Version(Api::GlEs, _, _) => Cow::Borrowed(src),
        Version(Api::Gl, _, _) => match src.strip_prefix(GLES_HEADER) {
            Some(rest) => Cow::Owned(format!("{}{}", GL_HEADER, rest)),
            None => Cow::Borrowed(src),
        },
    }
}

pub fn load_program(display: &Display, vertex_src: &str, fragment_src: &str) -> Program {
    let vertex_src = adapt(display, vertex_src);
    let fragment_src = adapt(display, fragment_src);
    Program::from_source(display, &vertex_src, &fragment_src, None).unwrap()
}
