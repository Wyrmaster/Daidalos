//! Tangent chains of edges (pure): the edges that continue an edge without a corner, so that a fillet or chamfer of the
//! outline of a rounded plate takes the lines and the arcs together.
//!
//! Two edges continue each other when they meet at a point, leave it in opposite directions (the curve goes on straight
//! through the point, within `ANGLE_TOLERANCE`) and border a common face (an edge that only touches at a vertex of a
//! third face does not belong to the chain).

/// The ends of an edge and the direction it takes from each of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeEnds {
  pub start: [f64; 3],
  pub end: [f64; 3],
  /// Unit vector from the start into the edge; zero for an edge without length.
  pub start_dir: [f64; 3],
  /// Unit vector from the end into the edge.
  pub end_dir: [f64; 3],
}

/// The ends of an edge from its polyline (at least two points; a shorter one is an edge without length).
pub fn ends_of_polyline(points: &[[f32; 3]]) -> EdgeEnds {
  let (Some(first), Some(second), Some(last), Some(before)) = (
    points.first(),
    points.get(1),
    points.last(),
    points.len().checked_sub(2).and_then(|index| points.get(index)),
  ) else {
    return EdgeEnds {
      start: [f64::MAX; 3],
      end: [f64::MAX; 3],
      start_dir: [0.0; 3],
      end_dir: [0.0; 3],
    };
  };
  let (third, after) = (
    points.get(2),
    points.len().checked_sub(3).and_then(|index| points.get(index)),
  );
  EdgeEnds {
    start: first.map(f64::from),
    end: last.map(f64::from),
    start_dir: leaving(*first, *second, third.copied()),
    end_dir: leaving(*last, *before, after.copied()),
  }
}

fn chord(from: [f32; 3], to: [f32; 3]) -> [f64; 3] {
  [0, 1, 2].map(|axis| f64::from(to[axis]) - f64::from(from[axis]))
}

fn normalised(vector: [f64; 3]) -> [f64; 3] {
  let length = dot(vector, vector).sqrt();
  if length < 1e-9 {
    return [0.0; 3];
  }
  vector.map(|value| value / length)
}

/// The direction in which a curve leaves its end `from`: the first chord, turned back by half of the turn to the next chord
/// (the chord of a curved piece leans towards the inside by half the angle it spans, which is more than the tolerance
/// for the coarse pieces a tessellation makes of an arc).
fn leaving(from: [f32; 3], next: [f32; 3], after: Option<[f32; 3]>) -> [f64; 3] {
  let first = normalised(chord(from, next));
  let Some(after) = after else {
    return first;
  };
  let second = normalised(chord(next, after));
  if dot(first, second) < 0.0 {
    return first;
  }
  normalised([0, 1, 2].map(|axis| 1.5 * first[axis] - 0.5 * second[axis]))
}

/// Two ends are the same point when they are this close (mm).
const POINT_TOLERANCE: f64 = 1e-4;
/// The largest angle between the two curves at a point for them to count as tangent (degrees).
const ANGLE_TOLERANCE: f64 = 3.0;

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
  a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
  dot(
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]],
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]],
  )
  .sqrt()
}

/// An end of an edge: where it is and where the edge goes from there.
type End = ([f64; 3], [f64; 3]);

fn ends_of(edge: &EdgeEnds) -> [End; 2] {
  [(edge.start, edge.start_dir), (edge.end, edge.end_dir)]
}

fn continues(a: End, b: End) -> bool {
  let straight = dot(a.1, b.1) <= -ANGLE_TOLERANCE.to_radians().cos();
  straight && distance(a.0, b.0) <= POINT_TOLERANCE
}

fn share_face(a: &[usize], b: &[usize]) -> bool {
  a.iter().any(|face| b.contains(face))
}

fn neighbours(of: usize, edges: &[EdgeEnds], faces: &[Vec<usize>]) -> Vec<usize> {
  let ends = ends_of(&edges[of]);
  (0..edges.len())
    .filter(|&other| other != of && share_face(&faces[of], &faces[other]))
    .filter(|&other| {
      ends_of(&edges[other])
        .iter()
        .any(|theirs| ends.iter().any(|mine| continues(*mine, *theirs)))
    })
    .collect()
}

/// The edges of the tangent chain that `first` belongs to, `first` included, in the order they were found (the chain
/// grows from `first` in both directions). `faces[i]` are the faces of edge `i` (the kernel's edge-face map).
pub fn tangent_chain(first: usize, edges: &[EdgeEnds], faces: &[Vec<usize>]) -> Vec<usize> {
  if first >= edges.len() || faces.len() != edges.len() {
    return Vec::new();
  }
  let mut chain = vec![first];
  let mut next = 0;
  while next < chain.len() {
    for found in neighbours(chain[next], edges, faces) {
      if !chain.contains(&found) {
        chain.push(found);
      }
    }
    next += 1;
  }
  chain
}

#[cfg(test)]
mod tests {
  use super::*;

  /// An edge from `a` to `b` that is a straight line.
  fn line(a: [f64; 3], b: [f64; 3]) -> EdgeEnds {
    let length = distance(a, b);
    let d = [(b[0] - a[0]) / length, (b[1] - a[1]) / length, (b[2] - a[2]) / length];
    EdgeEnds {
      start: a,
      end: b,
      start_dir: d,
      end_dir: d.map(|x| -x),
    }
  }

  #[test]
  fn collinear_edges_that_share_a_face_form_a_chain() {
    let edges = [
      line([0.0; 3], [10.0, 0.0, 0.0]),
      line([10.0, 0.0, 0.0], [25.0, 0.0, 0.0]),
      line([25.0, 0.0, 0.0], [30.0, 0.0, 0.0]),
    ];
    let faces = vec![vec![0, 1], vec![0, 1], vec![0, 1]];
    let mut chain = tangent_chain(1, &edges, &faces);
    assert_eq!(chain[0], 1, "the picked edge comes first");
    chain.sort_unstable();
    assert_eq!(chain, vec![0, 1, 2]);
  }

  #[test]
  fn a_corner_ends_the_chain() {
    let edges = [
      line([0.0; 3], [10.0, 0.0, 0.0]),
      line([10.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
      line([10.0, 10.0, 0.0], [0.0, 10.0, 0.0]),
    ];
    let faces = vec![vec![0, 1]; 3];
    for first in 0..3 {
      assert_eq!(tangent_chain(first, &edges, &faces), vec![first]);
    }
  }

  #[test]
  fn a_quarter_arc_continues_the_lines_it_is_tangent_to() {
    // The outline of a rounded corner: a line along x to (10, 0), a quarter arc of radius 5 to (15, 5), a line up.
    let arc = EdgeEnds {
      start: [10.0, 0.0, 0.0],
      end: [15.0, 5.0, 0.0],
      start_dir: [1.0, 0.0, 0.0],
      end_dir: [0.0, -1.0, 0.0],
    };
    let edges = [
      line([0.0; 3], [10.0, 0.0, 0.0]),
      arc,
      line([15.0, 5.0, 0.0], [15.0, 20.0, 0.0]),
    ];
    let faces = vec![vec![0, 1], vec![0, 2], vec![0, 3]];
    let mut chain = tangent_chain(0, &edges, &faces);
    chain.sort_unstable();
    assert_eq!(chain, vec![0, 1, 2], "line, arc and line are one outline");
  }

  #[test]
  fn edges_that_touch_without_a_common_face_or_off_the_end_do_not_join() {
    let edges = [
      line([0.0; 3], [10.0, 0.0, 0.0]),
      line([10.0, 0.0, 0.0], [20.0, 0.0, 0.0]),
      line([10.0, 0.5, 0.0], [20.0, 0.5, 0.0]),
    ];
    assert_eq!(tangent_chain(0, &edges, &[vec![0, 1], vec![2, 3], vec![0, 1]]), vec![0]);
    assert_eq!(
      tangent_chain(0, &edges, &[vec![0, 1], vec![1, 2], vec![0, 1]]),
      vec![0, 1],
      "the line that starts half a millimetre off does not"
    );
  }

  #[test]
  fn a_slightly_bent_continuation_is_still_tangent_and_a_clear_bend_is_not() {
    let bend = |degrees: f64| {
      let (sin, cos) = degrees.to_radians().sin_cos();
      EdgeEnds {
        start: [10.0, 0.0, 0.0],
        end: [20.0, 0.0, 0.0],
        start_dir: [cos, sin, 0.0],
        end_dir: [-1.0, 0.0, 0.0],
      }
    };
    let faces = vec![vec![0, 1]; 2];
    let straight = line([0.0; 3], [10.0, 0.0, 0.0]);
    assert_eq!(tangent_chain(0, &[straight, bend(1.0)], &faces).len(), 2);
    assert_eq!(tangent_chain(0, &[straight, bend(5.0)], &faces).len(), 1);
  }

  #[test]
  fn an_unknown_edge_or_mismatched_faces_give_nothing_and_a_closed_edge_is_alone() {
    let ring = EdgeEnds {
      start: [5.0, 0.0, 0.0],
      end: [5.0, 0.0, 0.0],
      start_dir: [0.0, 1.0, 0.0],
      end_dir: [0.0, -1.0, 0.0],
    };
    assert!(tangent_chain(3, &[ring], &[vec![0]]).is_empty());
    assert!(tangent_chain(0, &[ring], &[]).is_empty());
    assert_eq!(tangent_chain(0, &[ring], &[vec![0, 1]]), vec![0]);
  }

  #[test]
  fn the_direction_at_the_end_of_a_coarse_arc_is_corrected_for_the_lean_of_its_chords() {
    // A quarter circle of radius 3 about the origin from (3, 0) to (0, 3) in only three chords.
    let points: Vec<[f32; 3]> = (0..=3)
      .map(|step| {
        let angle = std::f64::consts::FRAC_PI_2 * f64::from(step) / 3.0;
        [(3.0 * angle.cos()) as f32, (3.0 * angle.sin()) as f32, 0.0]
      })
      .collect();
    let ends = ends_of_polyline(&points);
    // The tangent at (3, 0) is +y, at (0, 3) it is -x going into the curve from the end... into the curve means +y -> +x.
    assert!(ends.start_dir[1] > 0.998, "{:?}", ends.start_dir);
    assert!(ends.end_dir[0] > 0.998, "{:?}", ends.end_dir);
    let chord_only = [points[0], points[1]];
    assert!(
      ends_of_polyline(&chord_only).start_dir[1] < 0.98,
      "a single chord leans by half the turn"
    );
    assert_eq!(
      ends_of_polyline(&points[..1]).start_dir,
      [0.0; 3],
      "no length, no direction"
    );
  }
}
