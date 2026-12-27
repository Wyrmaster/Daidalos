//! GLSL sources. The header (version line) is chosen at run time: desktop GL 3.3 core or OpenGL ES 3.0.

/// The first lines of every shader.
pub fn header(es: bool) -> &'static str {
  if es {
    "#version 300 es\nprecision highp float;\nprecision highp int;\n"
  } else {
    "#version 330 core\n"
  }
}

/// Lit faces: normal and view position in view space.
pub const MESH_VERTEX: &str = r"
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
uniform mat4 u_view_proj;
uniform mat4 u_model;
uniform mat4 u_view;
out vec3 v_normal;
out vec3 v_view_pos;
void main() {
  vec4 world = u_model * vec4(a_pos, 1.0);
  v_view_pos = (u_view * world).xyz;
  v_normal = mat3(u_view) * (mat3(u_model) * a_normal);
  gl_Position = u_view_proj * world;
}
";

/// Blinn-Phong with a headlight and a weaker fill light from the upper left, both fixed to the camera. `u_flat` > 0.5
/// writes the plain colour (hidden-line faces).
pub const MESH_FRAGMENT: &str = r"
in vec3 v_normal;
in vec3 v_view_pos;
uniform vec3 u_color;
uniform float u_flat;
out vec4 o_color;
void main() {
  if (u_flat > 0.5) {
    o_color = vec4(u_color, 1.0);
    return;
  }
  vec3 n = normalize(v_normal);
  if (!gl_FrontFacing) {
    n = -n;
  }
  vec3 v = normalize(-v_view_pos);
  vec3 head = v;
  vec3 fill = normalize(vec3(-0.55, 0.45, 0.35));
  float d_head = max(dot(n, head), 0.0);
  float d_fill = max(dot(n, fill), 0.0);
  float spec_head = pow(max(dot(n, head), 0.0), 60.0);
  float spec_fill = pow(max(dot(n, normalize(fill + v)), 0.0), 40.0);
  float ambient = mix(0.26, 0.36, n.y * 0.5 + 0.5);
  vec3 lit = u_color * (ambient + 0.48 * d_head + 0.24 * d_fill);
  lit += vec3(0.10 * spec_head + 0.14 * spec_fill);
  o_color = vec4(lit, 1.0);
}
";

/// Thick lines without a geometry shader: every segment is one instance, drawn as a screen space quad (triangle strip
/// of four vertices). The segment is clipped at the camera plane, the quad extends half a width past both ends.
pub const LINE_VERTEX: &str = r"
layout(location = 0) in vec3 a_a;
layout(location = 1) in vec3 a_b;
#ifdef PICK
layout(location = 2) in uint a_id;
uniform uint u_base;
flat out uint v_id;
#endif
uniform mat4 u_view_proj;
uniform mat4 u_model;
uniform vec2 u_viewport;
uniform float u_half_width;
uniform float u_bias;
void main() {
#ifdef PICK
  v_id = u_base | a_id;
#endif
  int corner = gl_VertexID & 3;
  float at_end = float(corner >> 1);
  float side = float((corner & 1) * 2 - 1);
  mat4 m = u_view_proj * u_model;
  vec4 ca = m * vec4(a_a, 1.0);
  vec4 cb = m * vec4(a_b, 1.0);
  const float eps = 1e-4;
  if (ca.w < eps && cb.w < eps) {
    gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
    return;
  }
  if (ca.w < eps) {
    ca = mix(ca, cb, (eps - ca.w) / (cb.w - ca.w));
  } else if (cb.w < eps) {
    cb = mix(cb, ca, (eps - cb.w) / (ca.w - cb.w));
  }
  vec2 sa = ca.xy / ca.w * 0.5 * u_viewport;
  vec2 sb = cb.xy / cb.w * 0.5 * u_viewport;
  vec2 dir = sb - sa;
  float len = length(dir);
  dir = len > 1e-4 ? dir / len : vec2(1.0, 0.0);
  vec2 nrm = vec2(-dir.y, dir.x);
  vec4 c = at_end < 0.5 ? ca : cb;
  vec2 offset = (nrm * side + dir * (at_end * 2.0 - 1.0)) * u_half_width;
  gl_Position = vec4(c.xy + offset * 2.0 / u_viewport * c.w, c.z - u_bias * c.w, c.w);
}
";

/// The picking pass (id image): faces. Every vertex carries the index of its face, the body is the uniform.
pub const PICK_FACE_VERTEX: &str = r"
layout(location = 0) in vec3 a_pos;
layout(location = 1) in uint a_id;
uniform mat4 u_view_proj;
uniform mat4 u_model;
uniform uint u_base;
flat out uint v_id;
void main() {
  v_id = u_base | a_id;
  gl_Position = u_view_proj * (u_model * vec4(a_pos, 1.0));
}
";

/// Vertices as square point sprites: the id is the index of the point in the body's list. With `PICK` it writes ids,
/// without it a colour (selection and hover markers).
pub const POINT_VERTEX: &str = r"
layout(location = 0) in vec3 a_pos;
uniform mat4 u_view_proj;
uniform mat4 u_model;
uniform float u_size;
uniform float u_bias;
#ifdef PICK
uniform uint u_base;
flat out uint v_id;
#endif
void main() {
#ifdef PICK
  v_id = u_base | min(uint(gl_VertexID), 1048574u);
#endif
  vec4 c = u_view_proj * (u_model * vec4(a_pos, 1.0));
  gl_Position = vec4(c.xy, c.z - u_bias * c.w, c.w);
  gl_PointSize = u_size;
}
";

/// The id as colour: least significant byte in red, most significant in alpha, no blending, no multisampling.
pub const PICK_FRAGMENT: &str = r"
flat in uint v_id;
out vec4 o_color;
void main() {
  o_color = vec4(
    float(v_id & 255u),
    float((v_id >> 8) & 255u),
    float((v_id >> 16) & 255u),
    float(v_id >> 24)
  ) / 255.0;
}
";

/// A round marker for a selected or hovered vertex, with a white ring so it shows on any background.
pub const POINT_FRAGMENT: &str = r"
uniform vec4 u_color;
out vec4 o_color;
void main() {
  vec2 c = gl_PointCoord * 2.0 - 1.0;
  float r = dot(c, c);
  if (r > 1.0) {
    discard;
  }
  o_color = r > 0.55 ? vec4(1.0, 1.0, 1.0, u_color.a) : u_color;
}
";

/// The line is opaque: the multisampled target smooths its borders, and overlapping pieces of one polyline do not
/// darken each other.
pub const LINE_FRAGMENT: &str = r"
uniform vec4 u_color;
out vec4 o_color;
void main() {
  o_color = u_color;
}
";

/// A square in the plane spanned by `u_u` and `u_v` around `u_center`, built from the vertex index.
pub const QUAD_VERTEX: &str = r"
uniform mat4 u_view_proj;
uniform vec3 u_center;
uniform vec3 u_u;
uniform vec3 u_v;
uniform float u_half;
out vec3 v_pos;
void main() {
  int i = gl_VertexID & 3;
  vec2 c = vec2(float(i & 1) * 2.0 - 1.0, float(i >> 1) * 2.0 - 1.0);
  vec3 world = u_center + (u_u * c.x + u_v * c.y) * u_half;
  v_pos = world;
  gl_Position = u_view_proj * vec4(world, 1.0);
}
";

pub const FLAT_FRAGMENT: &str = r"
in vec3 v_pos;
uniform vec4 u_color;
out vec4 o_color;
void main() {
  o_color = u_color;
}
";

/// Ground grid with two decades of lines evaluated per pixel: lines stay one pixel wide at any zoom, the finer decade
/// fades out as it gets dense, and the whole grid fades with distance and at grazing angles.
pub const GRID_FRAGMENT: &str = r"
in vec3 v_pos;
uniform float u_fine;
uniform float u_coarse;
uniform float u_fine_alpha;
uniform float u_half;
uniform vec3 u_eye;
uniform vec4 u_minor;
uniform vec4 u_major;
uniform vec3 u_axis_x;
uniform vec3 u_axis_y;
out vec4 o_color;
float lines(vec2 p, float spacing) {
  vec2 c = p / spacing;
  vec2 w = max(fwidth(c), vec2(1e-6));
  vec2 d = abs(fract(c - 0.5) - 0.5) / w;
  float line = 1.0 - min(min(d.x, d.y), 1.0);
  return line * (1.0 - smoothstep(0.25, 0.5, max(w.x, w.y)));
}
void main() {
  float fine = lines(v_pos.xy, u_fine) * u_fine_alpha;
  float coarse = lines(v_pos.xy, u_coarse);
  float strength = max(fine, coarse);
  vec3 color = mix(u_minor.rgb, u_major.rgb, coarse);
  vec2 w = max(fwidth(v_pos.xy), vec2(1e-6));
  float on_x = 1.0 - min(abs(v_pos.y) / w.y, 1.0);
  float on_y = 1.0 - min(abs(v_pos.x) / w.x, 1.0);
  float axis = max(on_x, on_y);
  color = mix(color, on_x >= on_y ? u_axis_x : u_axis_y, axis);
  strength = max(strength, axis * 0.9);
  float fade = 1.0 - smoothstep(0.45 * u_half, u_half, length(v_pos.xy));
  float graze = smoothstep(0.02, 0.2, abs(normalize(u_eye - v_pos).z));
  o_color = vec4(color, strength * fade * graze * mix(u_minor.a, u_major.a, coarse));
}
";

/// View cube: position on the cube (-1..1), texture coordinate in the face and the label cell.
pub const CUBE_VERTEX: &str = r"
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec2 a_uv;
layout(location = 2) in float a_cell;
uniform mat4 u_matrix;
out vec3 v_pos;
out vec2 v_uv;
out float v_cell;
void main() {
  v_pos = a_pos;
  v_uv = a_uv;
  v_cell = a_cell;
  gl_Position = u_matrix * vec4(a_pos, 1.0);
}
";

/// The 26 regions are told apart per fragment by the same rule as the pointer hit test (`REGION_LIMIT`).
pub const CUBE_FRAGMENT: &str = r"
in vec3 v_pos;
in vec2 v_uv;
in float v_cell;
uniform vec3 u_hover;
uniform vec4 u_face;
uniform vec4 u_edge;
uniform vec4 u_text;
uniform vec4 u_accent;
uniform sampler2D u_labels;
out vec4 o_color;
const float LIMIT = 0.6;
float side(float v) {
  return v > LIMIT ? 1.0 : (v < -LIMIT ? -1.0 : 0.0);
}
void main() {
  vec3 region = vec3(side(v_pos.x), side(v_pos.y), side(v_pos.z));
  float order = abs(region.x) + abs(region.y) + abs(region.z);
  vec3 color = u_face.rgb;
  if (order > 1.5) {
    color = mix(u_face.rgb, u_edge.rgb, order > 2.5 ? 0.6 : 0.35);
  }
  if (distance(region, u_hover) < 0.1) {
    color = mix(color, u_accent.rgb, 0.85);
  }
  vec3 a = abs(v_pos);
  vec3 w = max(fwidth(v_pos), vec3(1e-5));
  float border = 0.0;
  float rim = 0.0;
  for (int i = 0; i < 3; i++) {
    if (a[i] < 0.999) {
      border = max(border, 1.0 - min(abs(a[i] - LIMIT) / w[i], 1.0));
      rim = max(rim, 1.0 - min((1.0 - a[i]) / w[i] / 1.5, 1.0));
    }
  }
  color = mix(color, u_edge.rgb * 0.55, max(border * 0.5, rim * 0.9));
  if (order < 1.5) {
    int cell = int(v_cell + 0.5);
    vec2 uv = (vec2(float(cell % 3), float(cell / 3)) + v_uv) / vec2(3.0, 2.0);
    color = mix(color, u_text.rgb, texture(u_labels, uv).r);
  }
  o_color = vec4(color, 1.0);
}
";
