//! The expression language of parameters and feature inputs.
//!
//! Numbers with units (`mm cm m in ft deg rad`), `+ - * / ^` (`^` is right-associative and binds tighter than unary
//! minus), parentheses, the functions `sin cos tan asin acos atan sqrt abs min max`, the constant `pi` and parameter
//! names. Every value carries a [`Dimension`]; sums need equal dimensions, products combine them. Values are kept in
//! millimetres and radians. Input is bounded ([`MAX_EXPR_CHARS`], [`MAX_NESTING`], [`MAX_TREE_DEPTH`]) so hostile
//! text cannot exhaust time or stack.

mod ast;
mod dimension;
mod error;
mod eval;
mod function;
mod lexer;
mod parser;

pub use ast::{BinaryOp, Node, NodeKind};
pub use dimension::{Dimension, MAX_DIMENSION_EXPONENT, Quantity, Unit, is_reserved_name};
pub use error::{ExprError, ExprErrorKind, ExprResult};
pub use eval::{NameValue, evaluate, evaluate_as};
pub use function::{Function, MAX_ARGUMENTS};
pub use parser::parse;

/// The longest expression in characters.
pub const MAX_EXPR_CHARS: usize = 1024;
/// The deepest nesting of parentheses, function arguments and unary operators.
pub const MAX_NESTING: usize = 64;
/// The tallest syntax tree (a long chain such as `1+1+1+...` counts its length).
pub const MAX_TREE_DEPTH: usize = 256;
