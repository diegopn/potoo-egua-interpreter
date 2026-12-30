use std::rc::Rc;

use crate::lexer::{Kind, Token};
use crate::value::Value;
use crate::{Diagnostic, Phase};

pub(crate) use crate::syntax::ast::{Expr, Function, Parameter, Statement, Stmt};

mod declarations;
mod expressions;
mod statements;

struct Parser<'tokens> {
    tokens: &'tokens [Token],
    index: usize,
    loop_depth: usize,
    expression_depth: usize,
    expression_nodes: usize,
}

pub(crate) fn parse(tokens: &[Token]) -> Result<Vec<Stmt>, Diagnostic> {
    let mut parser = Parser {
        tokens,
        index: 0,
        loop_depth: 0,
        expression_depth: 0,
        expression_nodes: 0,
    };
    let mut program = Vec::new();
    while !parser.at(Kind::End) {
        program.push(parser.declaration()?);
    }
    Ok(program)
}

impl Parser<'_> {
    fn current(&self) -> &Token {
        &self.tokens[self.index]
    }

    fn at(&self, kind: Kind) -> bool {
        self.current().kind == kind
    }

    fn advance(&mut self) -> Token {
        let token = self.current().clone();
        if token.kind != Kind::End {
            self.index += 1;
        }
        token
    }

    fn eat(&mut self, kind: Kind) -> Option<Token> {
        self.at(kind).then(|| self.advance())
    }

    fn expect(&mut self, kind: Kind, message: &str) -> Result<Token, Diagnostic> {
        self.eat(kind).ok_or_else(|| self.syntax_error(message))
    }

    fn syntax_error(&self, message: &str) -> Diagnostic {
        self.current().location.error(Phase::Syntax, message)
    }
}
