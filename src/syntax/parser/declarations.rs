use super::*;

impl Parser<'_> {
    pub(super) fn declaration(&mut self) -> Result<Stmt, Diagnostic> {
        let location = self.current().location;
        let kind = match self.current().kind {
            Kind::Var => {
                self.advance();
                self.variable()?
            }
            Kind::Function => {
                self.advance();
                let name = self.expect(Kind::Name, "Esperado nome da função.")?;
                Statement::Function(name, self.function()?)
            }
            Kind::Class => {
                self.advance();
                self.class()?
            }
            _ => return self.statement(),
        };
        Ok(Stmt { location, kind })
    }

    pub(super) fn variable(&mut self) -> Result<Statement, Diagnostic> {
        let name = self.expect(Kind::Name, "Esperado nome de variável.")?;
        let initializer = if self.eat(Kind::Assign).is_some() {
            Some(self.expression()?)
        } else {
            None
        };
        self.expect(Kind::Semicolon, "Esperado ';' após a declaração.")?;
        Ok(Statement::Var(name, initializer))
    }

    fn class(&mut self) -> Result<Statement, Diagnostic> {
        let name = self.expect(Kind::Name, "Esperado nome da classe.")?;
        let parent = if self.eat(Kind::Inherits).is_some() {
            let parent = self.expect(Kind::Name, "Esperado nome da superclasse.")?;
            Some(Expr::Name(parent, None))
        } else {
            None
        };
        self.expect(Kind::LeftBrace, "Esperado '{' antes dos métodos.")?;
        let mut methods = Vec::new();
        while !self.at(Kind::RightBrace) {
            let name = self.expect(Kind::Name, "Esperado nome do método.")?;
            methods.push((name, self.function()?));
        }
        self.advance();
        Ok(Statement::Class(name, parent, methods))
    }

    pub(super) fn function(&mut self) -> Result<Rc<Function>, Diagnostic> {
        self.expect(Kind::LeftParen, "Esperado '(' antes dos parâmetros.")?;
        let mut parameters = Vec::new();
        if !self.at(Kind::RightParen) {
            loop {
                if parameters.len() == 255 {
                    return Err(self.syntax_error("Não pode haver mais de 255 parâmetros."));
                }
                let wildcard = self.eat(Kind::Star).is_some();
                let name = self.expect(Kind::Name, "Esperado nome do parâmetro.")?;
                let default = if self.eat(Kind::Assign).is_some() {
                    Some(self.primary()?)
                } else {
                    None
                };
                parameters.push(Parameter {
                    name,
                    default,
                    wildcard,
                });
                if wildcard || self.eat(Kind::Comma).is_none() {
                    break;
                }
            }
        }
        self.expect(Kind::RightParen, "Esperado ')' após os parâmetros.")?;
        Ok(Rc::new(Function {
            parameters,
            body: self.braced_block()?,
        }))
    }
}
