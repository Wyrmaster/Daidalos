//! The off-screen target of a frame: a multisampled colour and depth renderbuffer that is resolved into the framebuffer
//! GTK provides (GtkGLArea has no multisampling of its own).

use glow::HasContext;

/// Sample counts tried, best first; 0 is a plain (not multisampled) renderbuffer.
const SAMPLE_COUNTS: [i32; 3] = [4, 2, 0];

pub struct Target {
  pub framebuffer: glow::Framebuffer,
  color: glow::Renderbuffer,
  depth: glow::Renderbuffer,
  pub width: i32,
  pub height: i32,
  pub samples: i32,
}

fn storage(gl: &glow::Context, renderbuffer: glow::Renderbuffer, samples: i32, format: u32, size: (i32, i32)) {
  // SAFETY: plain GL calls on the current context.
  unsafe {
    gl.bind_renderbuffer(glow::RENDERBUFFER, Some(renderbuffer));
    if samples > 0 {
      gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, samples, format, size.0, size.1);
    } else {
      gl.renderbuffer_storage(glow::RENDERBUFFER, format, size.0, size.1);
    }
  }
}

fn create(gl: &glow::Context, size: (i32, i32), samples: i32) -> Result<Target, String> {
  // SAFETY: plain GL calls on the current context; failed objects are deleted again.
  unsafe {
    while gl.get_error() != glow::NO_ERROR {}
    let framebuffer = gl.create_framebuffer()?;
    let color = gl.create_renderbuffer()?;
    let depth = gl.create_renderbuffer()?;
    storage(gl, color, samples, glow::RGBA8, size);
    storage(gl, depth, samples, glow::DEPTH_COMPONENT24, size);
    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
    gl.framebuffer_renderbuffer(
      glow::FRAMEBUFFER,
      glow::COLOR_ATTACHMENT0,
      glow::RENDERBUFFER,
      Some(color),
    );
    gl.framebuffer_renderbuffer(
      glow::FRAMEBUFFER,
      glow::DEPTH_ATTACHMENT,
      glow::RENDERBUFFER,
      Some(depth),
    );
    let target = Target {
      framebuffer,
      color,
      depth,
      width: size.0,
      height: size.1,
      samples,
    };
    if gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE && gl.get_error() == glow::NO_ERROR
    {
      Ok(target)
    } else {
      target.delete(gl);
      Err(format!("a framebuffer with {samples} samples is not complete"))
    }
  }
}

impl Target {
  /// The best target of this size the driver supports.
  pub fn new(gl: &glow::Context, width: i32, height: i32) -> Result<Self, String> {
    let size = (width.max(1), height.max(1));
    let mut last = String::from("no sample count worked");
    for samples in SAMPLE_COUNTS {
      match create(gl, size, samples) {
        Ok(target) => return Ok(target),
        Err(error) => last = error,
      }
    }
    Err(last)
  }

  /// A single sample target (RGBA8 and 24 bit depth) for the picking pass, which must not blend ids.
  pub fn plain(gl: &glow::Context, width: i32, height: i32) -> Result<Self, String> {
    create(gl, (width.max(1), height.max(1)), 0)
  }

  pub fn delete(&self, gl: &glow::Context) {
    // SAFETY: the objects belong to this context.
    unsafe {
      gl.delete_framebuffer(self.framebuffer);
      gl.delete_renderbuffer(self.color);
      gl.delete_renderbuffer(self.depth);
    }
  }
}
