use super::*;

impl Parser<'_> {
    pub(super) fn parenthesized(&mut self) -> Result<Expr, Diagnostic> {
        self.expect(Kind::LeftParen, "Esperado '('.")?;
        let expression = self.expression()?;
        self.expect(Kind::RightParen, "Esperado ')' após a expressão.")?;
        Ok(expression)
    }

    pub(super) fn expression(&mut self) -> Result<Expr, Diagnostic> {
        if self.expression_depth == 0 {
            self.expression_nodes = 0;
        }
        if self.expression_depth >= 64 {
            return Err(self.syntax_error("Expressão muito profunda."));
        }
        self.expression_depth += 1;
        let result = self.expression_inner();
        self.expression_depth -= 1;
        result
    }

    fn expression_node(&mut self) -> Result<(), Diagnostic> {
        if self.expression_nodes >= 128 {
            return Err(self.syntax_error("Expressão muito longa."));
        }
        self.expression_nodes += 1;
        Ok(())
    }

    fn expression_inner(&mut self) -> Result<Expr, Diagnostic> {
        let expression = self.binary(0)?;
        let Some(operator) = self.eat(Kind::Assign) else {
            return Ok(expression);
        };
        self.expression_node()?;
        let value = Box::new(self.expression()?);
        match expression {
            Expr::Name(name, _) if name.kind == Kind::Name => Ok(Expr::Assign(name, None, value)),
            Expr::Get(object, name) => Ok(Expr::Set(object, name, value)),
            Expr::Index(object, location, index) => {
                Ok(Expr::SetIndex(object, location, index, value))
            }
            _ => Err(operator
                .location
                .error(Phase::Syntax, "Alvo de atribuição inválido.")),
        }
    }

    fn binary(&mut self, minimum: u8) -> Result<Expr, Diagnostic> {
        let mut left = self.unary()?;
        while let Some(precedence) = precedence(self.current().kind) {
            if precedence < minimum {
                break;
            }
            self.expression_node()?;
            let operator = self.advance();
            if matches!(self.current().kind, Kind::Plus | Kind::Minus) {
                return Err(self.current().location.error(
                    Phase::Syntax,
                    "use parênteses no operando com sinal, por exemplo 3 + (-2)",
                ));
            }
            let right = self.binary(precedence + 1)?;
            left = Expr::Binary(Box::new(left), operator, Box::new(right));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr, Diagnostic> {
        if matches!(self.current().kind, Kind::Minus | Kind::Bang | Kind::BitNot) {
            self.expression_node()?;
            let operator = self.advance();
            return Ok(Expr::Unary(operator, Box::new(self.unary()?)));
        }
        let mut expression = self.primary()?;
        loop {
            expression = match self.current().kind {
                Kind::LeftParen => {
                    self.expression_node()?;
                    self.advance();
                    let mut arguments = Vec::new();
                    if !self.at(Kind::RightParen) {
                        loop {
                            if arguments.len() == 255 {
                                return Err(
                                    self.syntax_error("Não pode haver mais de 255 argumentos.")
                                );
                            }
                            arguments.push(self.expression()?);
                            if self.eat(Kind::Comma).is_none() {
                                break;
                            }
                        }
                    }
                    let close =
                        self.expect(Kind::RightParen, "Esperado ')' após os argumentos.")?;
                    Expr::Call(Box::new(expression), close.location, arguments)
                }
                Kind::Dot => {
                    self.expression_node()?;
                    self.advance();
                    // The time library documents a method named `pausa`.
                    let name = if self.at(Kind::Break) {
                        self.advance()
                    } else {
                        self.expect(Kind::Name, "Esperado nome após '.'.")?
                    };
                    Expr::Get(Box::new(expression), name)
                }
                Kind::LeftSquare => {
                    self.expression_node()?;
                    self.advance();
                    let index = self.expression()?;
                    let close = self.expect(Kind::RightSquare, "Esperado ']' após o índice.")?;
                    Expr::Index(Box::new(expression), close.location, Box::new(index))
                }
                _ => break,
            }
        }
        Ok(expression)
    }

    pub(super) fn primary(&mut self) -> Result<Expr, Diagnostic> {
        let token = self.advance();
        Ok(match token.kind {
            Kind::Name | Kind::This => Expr::Name(token, None),
            Kind::Super => {
                self.expect(Kind::Dot, "Esperado '.' após 'super'.")?;
                let method = self.expect(Kind::Name, "Esperado nome do método da superclasse.")?;
                Expr::Super(token, method, None)
            }
            Kind::Number => {
                Expr::Literal(Value::Number(token.text.parse().map_err(|_| {
                    token.location.error(Phase::Syntax, "Número inválido.")
                })?))
            }
            Kind::Text => Expr::Literal(Value::text(&token.text[1..token.text.len() - 1])),
            Kind::True => Expr::Literal(Value::Bool(true)),
            Kind::False => Expr::Literal(Value::Bool(false)),
            Kind::Null => Expr::Literal(Value::Null),
            Kind::LeftParen => {
                let inner = self.expression()?;
                self.expect(Kind::RightParen, "Esperado ')' após a expressão.")?;
                Expr::Group(Box::new(inner))
            }
            Kind::Function => Expr::Function(self.function()?),
            Kind::Import => Expr::Import(Box::new(self.parenthesized()?), token.location),
            Kind::LeftSquare => {
                let mut items = Vec::new();
                while !self.at(Kind::RightSquare) {
                    items.push(self.expression()?);
                    if !self.at(Kind::RightSquare) {
                        self.expect(Kind::Comma, "Esperado ',' entre os itens.")?;
                    }
                }
                self.advance();
                Expr::List(items)
            }
            Kind::LeftBrace => {
                let mut entries = Vec::new();
                while !self.at(Kind::RightBrace) {
                    let key = self.expression()?;
                    self.expect(Kind::Colon, "Esperado ':' entre a chave e o valor.")?;
                    entries.push((key, self.expression()?));
                    if !self.at(Kind::RightBrace) {
                        self.expect(Kind::Comma, "Esperado ',' entre as entradas.")?;
                    }
                }
                self.advance();
                Expr::Dictionary(entries)
            }
            _ => return Err(token.location.error(Phase::Syntax, "Esperado expressão.")),
        })
    }
}

fn precedence(kind: Kind) -> Option<u8> {
    use Kind::*;
    Some(match kind {
        Or => 0,
        And => 1,
        In => 2,
        Equal | NotEqual => 3,
        Less | LessEqual | Greater | GreaterEqual => 4,
        BitOr | BitXor => 5,
        BitAnd => 6,
        ShiftLeft | ShiftRight => 7,
        Plus | Minus => 8,
        Star | Slash | Percent => 9,
        Power => 10,
        _ => return None,
    })
}
