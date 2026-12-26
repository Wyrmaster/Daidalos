//! Splits an expression into tokens with their character offsets.

use super::MAX_EXPR_CHARS;
use super::error::{ExprError, ExprErrorKind, ExprResult};

/// A token kind.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Token {
  Number(f64),
  Word(String),
  /// One of `+ - * / ^ ( ) ,`.
  Op(char),
  End,
}

impl Token {
  /// How the token is named in messages.
  pub(crate) fn describe(&self) -> String {
    match self {
      Self::Number(_) => "a number".into(),
      Self::Word(word) => format!("'{word}'"),
      Self::Op(op) => format!("'{op}'"),
      Self::End => "the end of the expression".into(),
    }
  }
}

/// A token with its span.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Spanned {
  pub token: Token,
  pub start: usize,
  pub end: usize,
}

/// Tokenizes `text`; the last token is always `End`.
pub(crate) fn tokenize(text: &str) -> ExprResult<Vec<Spanned>> {
  if text.chars().take(MAX_EXPR_CHARS + 1).count() > MAX_EXPR_CHARS {
    return Err(ExprError::new(
      ExprErrorKind::TooLong(MAX_EXPR_CHARS),
      MAX_EXPR_CHARS,
      MAX_EXPR_CHARS,
    ));
  }
  let chars: Vec<char> = text.chars().collect();
  let mut tokens = Vec::new();
  let mut at = 0;
  while at < chars.len() {
    if chars[at].is_whitespace() {
      at += 1;
      continue;
    }
    let (token, end) = next_token(&chars, at)?;
    tokens.push(Spanned { token, start: at, end });
    at = end;
  }
  tokens.push(Spanned {
    token: Token::End,
    start: chars.len(),
    end: chars.len(),
  });
  Ok(tokens)
}

fn next_token(chars: &[char], at: usize) -> ExprResult<(Token, usize)> {
  let c = chars[at];
  if c.is_ascii_digit() || (c == '.' && chars.get(at + 1).is_some_and(char::is_ascii_digit)) {
    return number(chars, at);
  }
  if c.is_ascii_alphabetic() || c == '_' {
    let end = scan(chars, at, |c| c.is_ascii_alphanumeric() || c == '_');
    return Ok((Token::Word(chars[at..end].iter().collect()), end));
  }
  let token = match c {
    '+' | '-' | '*' | '/' | '^' | '(' | ')' | ',' => Token::Op(c),
    other => return Err(ExprError::new(ExprErrorKind::UnexpectedChar(other), at, at + 1)),
  };
  Ok((token, at + 1))
}

fn scan(chars: &[char], from: usize, accept: impl Fn(char) -> bool) -> usize {
  let mut end = from;
  while end < chars.len() && accept(chars[end]) {
    end += 1;
  }
  end
}

fn number(chars: &[char], at: usize) -> ExprResult<(Token, usize)> {
  let mut end = scan(chars, at, |c| c.is_ascii_digit());
  if chars.get(end) == Some(&'.') {
    end = scan(chars, end + 1, |c| c.is_ascii_digit());
  }
  end = exponent(chars, end);
  let text: String = chars[at..end].iter().collect();
  match text.parse::<f64>() {
    Ok(value) if value.is_finite() => Ok((Token::Number(value), end)),
    _ => Err(ExprError::new(ExprErrorKind::InvalidNumber(text), at, end)),
  }
}

/// The end of an exponent part (`e5`, `e-3`) starting at `end`, or `end` when there is none.
fn exponent(chars: &[char], end: usize) -> usize {
  if !matches!(chars.get(end), Some('e' | 'E')) {
    return end;
  }
  let digits = match chars.get(end + 1) {
    Some('+' | '-') => end + 2,
    _ => end + 1,
  };
  if chars.get(digits).is_some_and(char::is_ascii_digit) {
    scan(chars, digits, |c| c.is_ascii_digit())
  } else {
    end
  }
}
