use std::rc::Rc;

use crate::Location;
use crate::lexer::Token;
use crate::value::Value;

pub(crate) struct Stmt {
    pub location: Location,
    pub kind: Statement,
}

pub(crate) enum Statement {
    Var(Token, Option<Expr>),
    Print(Expr),
    Evaluate(Expr),
    Block(Vec<Stmt>),
    If {
        branches: Vec<(Expr, Stmt)>,
        otherwise: Option<Box<Stmt>>,
    },
    Loop {
        initializer: Option<Box<Stmt>>,
        condition: Option<Expr>,
        step: Option<Expr>,
        body: Box<Stmt>,
        post_condition: bool,
    },
    Switch {
        subject: Expr,
        cases: Vec<(Vec<Expr>, Vec<Stmt>)>,
        otherwise: Option<Vec<Stmt>>,
    },
    Try {
        body: Vec<Stmt>,
        catch: Option<Vec<Stmt>>,
        otherwise: Option<Vec<Stmt>>,
        finally: Option<Vec<Stmt>>,
    },
    Function(Token, Rc<Function>),
    Class(Token, Option<Expr>, Vec<(Token, Rc<Function>)>),
    Return(Option<Expr>),
    Break,
    Continue,
}

pub(crate) struct Function {
    pub parameters: Vec<Parameter>,
    pub body: Vec<Stmt>,
}

pub(crate) struct Parameter {
    pub name: Token,
    pub default: Option<Expr>,
    pub wildcard: bool,
}

pub(crate) enum Expr {
    Literal(Value),
    Name(Token, Option<usize>),
    Super(Token, Token, Option<usize>),
    Assign(Token, Option<usize>, Box<Expr>),
    Group(Box<Expr>),
    Unary(Token, Box<Expr>),
    Binary(Box<Expr>, Token, Box<Expr>),
    List(Vec<Expr>),
    Dictionary(Vec<(Expr, Expr)>),
    Function(Rc<Function>),
    Call(Box<Expr>, Location, Vec<Expr>),
    Get(Box<Expr>, Token),
    Set(Box<Expr>, Token, Box<Expr>),
    Index(Box<Expr>, Location, Box<Expr>),
    SetIndex(Box<Expr>, Location, Box<Expr>, Box<Expr>),
    Import(Box<Expr>, Location),
}
