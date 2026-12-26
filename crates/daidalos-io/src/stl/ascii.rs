//! Reading ASCII STL: `solid [name]`, then per triangle `facet normal x y z`, `outer loop`, three `vertex x y z`,
//! `endloop`, `endfacet`, and `endsolid [name]`. Keywords are case-insensitive, any white space separates tokens, the
//! name is the rest of its line. Several solids in one file are merged. The stored normals are ignored (they may be
//! missing or `nan` in files of other programs), the winding decides.

use daidalos_model::mesh::MeshData;

use super::error::StlError;
use super::limits::StlLimits;
use super::weld::{Welder, coordinate_problem};

/// One token with the place it starts.
struct Token<'a> {
  text: &'a [u8],
  line: usize,
  column: usize,
}

impl Token<'_> {
  fn is(&self, word: &str) -> bool {
    self.text.eq_ignore_ascii_case(word.as_bytes())
  }
}

/// Splits the text into tokens and remembers where it is.
struct Lexer<'a> {
  bytes: &'a [u8],
  at: usize,
  line: usize,
  line_start: usize,
  max_token: usize,
}

impl<'a> Lexer<'a> {
  fn new(bytes: &'a [u8], max_token: usize) -> Self {
    let at = if bytes.starts_with(b"\xEF\xBB\xBF") { 3 } else { 0 };
    Self {
      bytes,
      at,
      line: 1,
      line_start: 0,
      max_token,
    }
  }

  fn malformed(&self, at: usize, line: usize, line_start: usize, message: impl Into<String>) -> StlError {
    StlError::Malformed {
      line,
      column: at - line_start + 1,
      message: message.into(),
    }
  }

  /// A problem at the current position.
  fn problem(&self, message: impl Into<String>) -> StlError {
    self.malformed(self.at, self.line, self.line_start, message)
  }

  /// A problem with the token.
  fn problem_at(&self, token: &Token<'_>, message: impl Into<String>) -> StlError {
    StlError::Malformed {
      line: token.line,
      column: token.column,
      message: message.into(),
    }
  }

  fn skip_white_space(&mut self) {
    while let Some(&byte) = self.bytes.get(self.at) {
      if !byte.is_ascii_whitespace() {
        break;
      }
      self.at += 1;
      if byte == b'\n' {
        self.line += 1;
        self.line_start = self.at;
      }
    }
  }

  fn next(&mut self) -> Result<Option<Token<'a>>, StlError> {
    self.skip_white_space();
    let start = self.at;
    let length = self.bytes[start..]
      .iter()
      .take_while(|byte| !byte.is_ascii_whitespace())
      .count();
    if length == 0 {
      return Ok(None);
    }
    let token = Token {
      text: &self.bytes[start..start + length],
      line: self.line,
      column: start - self.line_start + 1,
    };
    if length > self.max_token {
      return Err(self.problem_at(
        &token,
        format!("a word of {length} bytes (at most {} are accepted)", self.max_token),
      ));
    }
    self.at += length;
    Ok(Some(token))
  }

  /// Skips the rest of the line (the name of a solid), which must not be longer than a token limit allows for.
  fn skip_line(&mut self) -> Result<(), StlError> {
    let length = self.bytes[self.at..].iter().take_while(|&&byte| byte != b'\n').count();
    if length > self.max_token * 16 {
      return Err(self.problem(format!("a line of {length} bytes where a name is expected")));
    }
    self.at += length;
    Ok(())
  }

  fn word(&mut self, expected: &str) -> Result<(), StlError> {
    match self.next()? {
      Some(token) if token.is(expected) => Ok(()),
      Some(token) => Err(self.problem_at(&token, format!("expected '{expected}'"))),
      None => Err(self.problem(format!("the file ends where '{expected}' is expected (it is cut off)"))),
    }
  }

  /// The three numbers after `vertex`.
  fn corner(&mut self) -> Result<[f32; 3], StlError> {
    let mut corner = [0.0_f32; 3];
    for value in &mut corner {
      *value = self.number()?;
    }
    Ok(corner)
  }

  fn number(&mut self) -> Result<f32, StlError> {
    let token = self
      .next()?
      .ok_or_else(|| self.problem("the file ends where a number is expected (it is cut off)"))?;
    let parsed = std::str::from_utf8(token.text)
      .ok()
      .and_then(|text| text.parse::<f32>().ok())
      .ok_or_else(|| self.problem_at(&token, "this is not a number"))?;
    match coordinate_problem([parsed; 3]) {
      Some(problem) => Err(self.problem_at(&token, problem)),
      None => Ok(parsed),
    }
  }

  /// Skips the stored normal: three words, whatever they are.
  fn skip_normal(&mut self) -> Result<(), StlError> {
    for _ in 0..3 {
      self
        .next()?
        .ok_or_else(|| self.problem("the file ends inside a normal (it is cut off)"))?;
    }
    Ok(())
  }
}

fn facet(lexer: &mut Lexer<'_>, welder: &mut Welder) -> Result<(), StlError> {
  lexer.word("normal")?;
  lexer.skip_normal()?;
  lexer.word("outer")?;
  lexer.word("loop")?;
  for _ in 0..3 {
    lexer.word("vertex")?;
    welder.add(lexer.corner()?)?;
  }
  lexer.word("endloop")?;
  lexer.word("endfacet")
}

/// The facets of one solid, up to and including `endsolid`.
fn solid(lexer: &mut Lexer<'_>, welder: &mut Welder, limits: &StlLimits) -> Result<(), StlError> {
  lexer.skip_line()?;
  loop {
    let token = lexer
      .next()?
      .ok_or_else(|| lexer.problem("the file ends before 'endsolid' (it is cut off)"))?;
    if token.is("endsolid") {
      return lexer.skip_line();
    }
    if !token.is("facet") {
      return Err(lexer.problem_at(&token, "expected 'facet' or 'endsolid'"));
    }
    if welder.corners() / 3 >= limits.max_triangles {
      return Err(StlError::TooManyTriangles {
        count: (welder.corners() / 3 + 1) as u64,
        limit: limits.max_triangles,
      });
    }
    facet(lexer, welder)?;
  }
}

/// Reads an ASCII STL file.
pub(super) fn read_ascii(bytes: &[u8], limits: &StlLimits) -> Result<MeshData, StlError> {
  let mut lexer = Lexer::new(bytes, limits.max_token_bytes);
  let mut welder = Welder::new(0)?;
  lexer.word("solid")?;
  solid(&mut lexer, &mut welder, limits)?;
  while let Some(token) = lexer.next()? {
    if !token.is("solid") {
      return Err(lexer.problem_at(&token, "expected 'solid' or the end of the file"));
    }
    solid(&mut lexer, &mut welder, limits)?;
  }
  welder.finish()
}
