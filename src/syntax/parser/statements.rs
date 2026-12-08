use super::*;

impl Parser<'_> {
    pub(super) fn braced_block(&mut self) -> Result<Vec<Stmt>, Diagnostic> {
        self.expect(Kind::LeftBrace, "Esperado '{' no início do bloco.")?;
        self.block()
    }

    pub(super) fn block(&mut self) -> Result<Vec<Stmt>, Diagnostic> {
        let mut statements = Vec::new();
        while !matches!(self.current().kind, Kind::RightBrace | Kind::End) {
            statements.push(self.declaration()?);
        }
        self.expect(Kind::RightBrace, "Esperado '}' no fim do bloco.")?;
        Ok(statements)
    }

    pub(super) fn statement(&mut self) -> Result<Stmt, Diagnostic> {
        let mut token = self.current().clone();
        // Accept the spelling shown in the documentation without reserving a new name.
        if token.kind == Kind::Name
            && token.text == "faça"
            && self.tokens[self.index + 1].kind == Kind::LeftBrace
        {
            token.kind = Kind::Do;
        }
        let kind = match token.kind {
            Kind::LeftBrace => {
                self.advance();
                Statement::Block(self.block()?)
            }
            Kind::Print => {
                self.advance();
                let value = self.parenthesized()?;
                self.expect(Kind::Semicolon, "Esperado ';' após 'escreva'.")?;
                Statement::Print(value)
            }
            Kind::If => {
                self.advance();
                let mut branches = vec![(self.parenthesized()?, self.statement()?)];
                while self.eat(Kind::ElseIf).is_some() {
                    branches.push((self.parenthesized()?, self.statement()?));
                }
                let otherwise = if self.eat(Kind::Else).is_some() {
                    Some(Box::new(self.statement()?))
                } else {
                    None
                };
                Statement::If {
                    branches,
                    otherwise,
                }
            }
            Kind::For | Kind::While | Kind::Do | Kind::Switch => {
                self.advance();
                self.loop_depth += 1;
                let result = match token.kind {
                    Kind::For => self.for_loop(),
                    Kind::While => self.while_loop(),
                    Kind::Do => self.do_loop(),
                    Kind::Switch => self.switch(),
                    _ => unreachable!(),
                };
                self.loop_depth -= 1;
                result?
            }
            Kind::Try => {
                self.advance();
                let body = self.braced_block()?;
                let catch = self.optional_block(Kind::Catch)?;
                let otherwise = self.optional_block(Kind::Else)?;
                let finally = self.optional_block(Kind::Finally)?;
                Statement::Try {
                    body,
                    catch,
                    otherwise,
                    finally,
                }
            }
            Kind::Return => {
                self.advance();
                let value = if self.at(Kind::Semicolon) {
                    None
                } else {
                    Some(self.expression()?)
                };
                self.expect(Kind::Semicolon, "Esperado ';' após o retorno.")?;
                Statement::Return(value)
            }
            Kind::Break | Kind::Continue => {
                self.advance();
                if self.loop_depth == 0 {
                    return Err(token.location.error(
                        Phase::Syntax,
                        format!(
                            "'{}' só pode ser usado dentro de um laço ou 'escolha'.",
                            token.text
                        ),
                    ));
                }
                self.expect(Kind::Semicolon, "Esperado ';' após o comando.")?;
                if token.kind == Kind::Break {
                    Statement::Break
                } else {
                    Statement::Continue
                }
            }
            _ => self.expression_statement()?,
        };
        Ok(Stmt {
            location: token.location,
            kind,
        })
    }

    fn expression_statement(&mut self) -> Result<Statement, Diagnostic> {
        let value = self.expression()?;
        self.expect(Kind::Semicolon, "Esperado ';' após a expressão.")?;
        Ok(Statement::Evaluate(value))
    }

    fn for_loop(&mut self) -> Result<Statement, Diagnostic> {
        self.expect(Kind::LeftParen, "Esperado '(' após 'para'.")?;
        let location = self.current().location;
        let initializer = if self.eat(Kind::Semicolon).is_some() {
            None
        } else {
            let kind = if self.eat(Kind::Var).is_some() {
                self.variable()?
            } else {
                self.expression_statement()?
            };
            Some(Box::new(Stmt { location, kind }))
        };
        let condition = self.optional_expression(Kind::Semicolon)?;
        let step = self.optional_expression(Kind::RightParen)?;
        Ok(Statement::Loop {
            initializer,
            condition,
            step,
            body: Box::new(self.statement()?),
            post_condition: false,
        })
    }

    fn while_loop(&mut self) -> Result<Statement, Diagnostic> {
        Ok(Statement::Loop {
            initializer: None,
            condition: Some(self.parenthesized()?),
            step: None,
            body: Box::new(self.statement()?),
            post_condition: false,
        })
    }

    fn do_loop(&mut self) -> Result<Statement, Diagnostic> {
        let body = Box::new(self.statement()?);
        self.expect(Kind::While, "Esperado 'enquanto' após o corpo de 'fazer'.")?;
        let condition = self.parenthesized()?;
        self.eat(Kind::Semicolon);
        Ok(Statement::Loop {
            initializer: None,
            condition: Some(condition),
            step: None,
            body,
            post_condition: true,
        })
    }

    fn optional_expression(&mut self, end: Kind) -> Result<Option<Expr>, Diagnostic> {
        let result = if self.at(end) {
            None
        } else {
            Some(self.expression()?)
        };
        self.expect(end, "Cláusula de 'para' sem delimitador de fechamento.")?;
        Ok(result)
    }

    fn optional_block(&mut self, kind: Kind) -> Result<Option<Vec<Stmt>>, Diagnostic> {
        if self.eat(kind).is_some() {
            Ok(Some(self.braced_block()?))
        } else {
            Ok(None)
        }
    }

    fn switch(&mut self) -> Result<Statement, Diagnostic> {
        let subject = self.parenthesized()?;
        self.expect(Kind::LeftBrace, "Esperado '{' antes dos casos.")?;
        let mut cases = Vec::new();
        let mut otherwise = None;
        while !self.at(Kind::RightBrace) {
            if self.eat(Kind::Case).is_some() {
                let mut labels = Vec::new();
                loop {
                    labels.push(self.expression()?);
                    self.expect(Kind::Colon, "Esperado ':' após o 'caso'.")?;
                    if self.eat(Kind::Case).is_none() {
                        break;
                    }
                }
                cases.push((labels, self.case_body()?));
            } else if self.eat(Kind::Default).is_some() && otherwise.is_none() {
                self.expect(Kind::Colon, "Esperado ':' após 'padrão'.")?;
                otherwise = Some(self.case_body()?);
            } else {
                return Err(self.syntax_error("Esperado 'caso', um único 'padrão' ou '}'."));
            }
        }
        self.advance();
        Ok(Statement::Switch {
            subject,
            cases,
            otherwise,
        })
    }

    fn case_body(&mut self) -> Result<Vec<Stmt>, Diagnostic> {
        let mut body = vec![self.statement()?];
        while !matches!(
            self.current().kind,
            Kind::Case | Kind::Default | Kind::RightBrace | Kind::End
        ) {
            body.push(self.statement()?);
        }
        Ok(body)
    }
}
