//! Recursive-descent parser. Precedence from low to high: `+ -`, `* /`, unary minus, `^` (right-associative).
//! Depth is limited so hostile input cannot overflow the stack.

use super::ast::{BinaryOp, Node, NodeKind};
use super::dimension::{Quantity, Unit};
use super::error::{ExprError, ExprErrorKind, ExprResult};
use super::function::{Function, MAX_ARGUMENTS};
use super::lexer::{Spanned, Token, tokenize};
use super::{MAX_NESTING, MAX_TREE_DEPTH};

/// Parses an expression.
pub fn parse(text: &str) -> ExprResult<Node> {
  let tokens = tokenize(text)?;
  if tokens.len() == 1 {
    return Err(ExprError::new(ExprErrorKind::Empty, 0, 0));
  }
  let mut parser = Parser {
    tokens,
    at: 0,
    level: 0,
  };
  let node = parser.sum()?;
  parser.expect_end()?;
  Ok(node)
}

struct Parser {
  tokens: Vec<Spanned>,
  at: usize,
  level: usize,
}

impl Parser {
  fn peek(&self) -> &Spanned {
    &self.tokens[self.at]
  }

  fn advance(&mut self) -> Spanned {
    let token = self.tokens[self.at].clone();
    if self.at + 1 < self.tokens.len() {
      self.at += 1;
    }
    token
  }

  fn unexpected(&self, expected: &'static str) -> ExprError {
    let found = self.peek();
    ExprError::new(
      ExprErrorKind::Unexpected {
        expected,
        found: found.token.describe(),
      },
      found.start,
      found.end,
    )
  }

  fn expect_end(&self) -> ExprResult<()> {
    if self.peek().token == Token::End {
      Ok(())
    } else {
      Err(self.unexpected("an operator"))
    }
  }

  fn enter(&mut self) -> ExprResult<()> {
    self.level += 1;
    if self.level > MAX_NESTING {
      let at = self.peek();
      return Err(ExprError::new(ExprErrorKind::TooDeep(MAX_NESTING), at.start, at.end));
    }
    Ok(())
  }

  fn leave(&mut self) {
    self.level -= 1;
  }

  fn sum(&mut self) -> ExprResult<Node> {
    let mut left = self.product()?;
    loop {
      let op = match self.peek().token {
        Token::Op('+') => BinaryOp::Add,
        Token::Op('-') => BinaryOp::Sub,
        _ => return Ok(left),
      };
      self.advance();
      let right = self.product()?;
      left = binary(op, left, right)?;
    }
  }

  fn product(&mut self) -> ExprResult<Node> {
    let mut left = self.unary()?;
    loop {
      let op = match self.peek().token {
        Token::Op('*') => BinaryOp::Mul,
        Token::Op('/') => BinaryOp::Div,
        _ => return Ok(left),
      };
      self.advance();
      let right = self.unary()?;
      left = binary(op, left, right)?;
    }
  }

  fn unary(&mut self) -> ExprResult<Node> {
    self.enter()?;
    let result = self.unary_inner();
    self.leave();
    result
  }

  fn unary_inner(&mut self) -> ExprResult<Node> {
    match self.peek().token {
      Token::Op('-') => {
        let sign = self.advance();
        let inner = self.unary()?;
        let (end, depth) = (inner.end, inner.depth);
        wrap(NodeKind::Negate(Box::new(inner)), sign.start, end, depth)
      }
      Token::Op('+') => {
        self.advance();
        self.unary()
      }
      _ => self.power(),
    }
  }

  fn power(&mut self) -> ExprResult<Node> {
    let base = self.primary()?;
    if self.peek().token == Token::Op('^') {
      self.advance();
      let exponent = self.unary()?;
      return binary(BinaryOp::Pow, base, exponent);
    }
    Ok(base)
  }

  fn primary(&mut self) -> ExprResult<Node> {
    let spanned = self.peek().clone();
    match spanned.token {
      Token::Number(value) => {
        self.advance();
        self.number_with_unit(value, spanned.start, spanned.end)
      }
      Token::Word(name) => {
        self.advance();
        self.name_or_call(name, spanned.start, spanned.end)
      }
      Token::Op('(') => {
        self.advance();
        let inner = self.grouped()?;
        self.close_paren()?;
        Ok(inner)
      }
      _ => Err(self.unexpected("a number, a name or '('")),
    }
  }

  /// A parenthesised or argument expression; the nesting is counted by `unary`, which every operand passes.
  fn grouped(&mut self) -> ExprResult<Node> {
    self.sum()
  }

  fn close_paren(&mut self) -> ExprResult<()> {
    if self.peek().token == Token::Op(')') {
      self.advance();
      Ok(())
    } else {
      Err(self.unexpected("')'"))
    }
  }

  fn number_with_unit(&mut self, value: f64, start: usize, end: usize) -> ExprResult<Node> {
    let next = self.peek().clone();
    let Token::Word(word) = next.token else {
      return wrap(NodeKind::Number(Quantity::number(value)), start, end, 1);
    };
    let unit = Unit::from_name(&word)
      .ok_or_else(|| ExprError::new(ExprErrorKind::UnknownUnit(word.clone()), next.start, next.end))?;
    self.advance();
    let base = value * unit.factor();
    if !base.is_finite() {
      return Err(ExprError::new(ExprErrorKind::NotFinite, start, next.end));
    }
    let quantity = Quantity {
      value: base,
      dimension: unit.dimension(),
    };
    wrap(NodeKind::Number(quantity), start, next.end, 1)
  }

  fn name_or_call(&mut self, name: String, start: usize, end: usize) -> ExprResult<Node> {
    if self.peek().token != Token::Op('(') {
      return wrap(NodeKind::Name(name), start, end, 1);
    }
    let function = Function::from_name(&name)
      .ok_or_else(|| ExprError::new(ExprErrorKind::UnknownFunction(name.clone()), start, end))?;
    self.advance();
    let arguments = self.arguments()?;
    let close = self.tokens[self.at.saturating_sub(1)].end;
    function
      .check_count(arguments.len())
      .map_err(|kind| ExprError::new(kind, start, close))?;
    let depth = arguments.iter().map(|argument| argument.depth).max().unwrap_or(0);
    wrap(NodeKind::Call(function, arguments), start, close, depth)
  }

  fn arguments(&mut self) -> ExprResult<Vec<Node>> {
    let mut arguments = Vec::new();
    loop {
      arguments.push(self.grouped()?);
      match self.peek().token {
        Token::Op(',') if arguments.len() < MAX_ARGUMENTS => {
          self.advance();
        }
        Token::Op(',') => return Err(self.unexpected("')' (at most 16 arguments)")),
        _ => break,
      }
    }
    self.close_paren()?;
    Ok(arguments)
  }
}

/// Builds a node whose height is one more than `child_depth`; fails when the tree gets too high.
fn wrap(kind: NodeKind, start: usize, end: usize, child_depth: usize) -> ExprResult<Node> {
  let depth = child_depth + 1;
  if depth > MAX_TREE_DEPTH {
    return Err(ExprError::new(ExprErrorKind::TooDeep(MAX_TREE_DEPTH), start, end));
  }
  Ok(Node {
    kind,
    start,
    end,
    depth,
  })
}

fn binary(op: BinaryOp, left: Node, right: Node) -> ExprResult<Node> {
  let (start, end) = (left.start, right.end);
  let depth = left.depth.max(right.depth);
  wrap(NodeKind::Binary(op, Box::new(left), Box::new(right)), start, end, depth)
}
