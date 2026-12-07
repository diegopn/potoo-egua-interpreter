use super::*;

impl Runtime<'_> {
    pub(super) fn statements(&mut self, statements: &[Stmt]) -> Result<()> {
        for statement in statements {
            self.statement(statement)?;
        }
        Ok(())
    }

    pub(super) fn in_scope(&mut self, statements: &[Stmt], environment: Environment) -> Result<()> {
        let previous = std::mem::replace(&mut self.current, environment);
        let result = self.statements(statements);
        self.current = previous;
        result
    }

    pub(super) fn block(&mut self, statements: &[Stmt]) -> Result<()> {
        let environment = self.nested(self.current.clone());
        self.in_scope(statements, environment)
    }

    pub(super) fn step(&mut self, at: Location) -> Result<()> {
        self.poll(at)?;
        if !self.report_steps {
            return Ok(());
        }
        let inspect = |name: &str| find(&self.current, name).map(|value| value.output());
        let step = Step {
            path: self.path.as_deref(),
            line: at.line,
            column: at.column,
            routine: self.call_stack.last().and_then(|name| name.as_deref()),
            call_depth: self.call_stack.len(),
            inspect: &inspect,
        };
        if self.host.on_step(&step).is_break() {
            return Err(self.cancelled(at));
        }
        Ok(())
    }

    pub(super) fn statement(&mut self, statement: &Stmt) -> Result<()> {
        let at = statement.location;
        if self.report_steps || self.check_cancellation {
            self.step(at)?;
        }
        match &statement.kind {
            Statement::Var(name, initializer) => {
                let value = self.optional_value(initializer.as_ref())?;
                self.define(name.text.clone(), value);
            }
            Statement::Print(expression) => {
                let value = self.evaluate(expression)?;
                let text = match value {
                    Value::Date(date) => {
                        let offset = self.host.local_offset(*date);
                        builtins::display_date(date.with_timezone(&offset))
                    }
                    _ => value.output(),
                };
                self.host
                    .write_line(&text)
                    .map_err(|error| self.host_error(at, error))?;
            }
            Statement::Evaluate(expression) => {
                self.evaluate(expression)?;
            }
            Statement::Block(statements) => self.block(statements)?,
            Statement::If {
                branches,
                otherwise,
            } => {
                for (condition, branch) in branches {
                    if self.evaluate(condition)?.truthy() {
                        return self.statement(branch);
                    }
                }
                if let Some(otherwise) = otherwise {
                    self.statement(otherwise)?;
                }
            }
            Statement::Loop {
                initializer,
                condition,
                step,
                body,
                post_condition,
            } => {
                if let Some(initializer) = initializer {
                    self.statement(initializer)?;
                }
                let mut first = true;
                loop {
                    if self.check_cancellation {
                        self.poll(at)?;
                    }
                    if !(*post_condition && first)
                        && let Some(condition) = condition
                        && !self.evaluate(condition)?.truthy()
                    {
                        break;
                    }
                    first = false;
                    match self.statement(body) {
                        Ok(()) | Err(Signal::Continue(_)) => {}
                        Err(Signal::Break(_)) => break,
                        error => error?,
                    }
                    if let Some(step) = step {
                        self.evaluate(step)?;
                    }
                }
            }
            Statement::Switch {
                subject,
                cases,
                otherwise,
            } => {
                let value = self.evaluate(subject)?;
                let mut matched = false;
                for (labels, body) in cases {
                    for label in labels {
                        if value.strict_eq(&self.evaluate(label)?) {
                            matched = true;
                            match self.statements(body) {
                                Ok(()) | Err(Signal::Continue(_)) => {}
                                Err(Signal::Break(_)) => return Ok(()),
                                error => error?,
                            }
                        }
                    }
                }
                if !matched && let Some(otherwise) = otherwise {
                    match self.statements(otherwise) {
                        Err(Signal::Break(_)) => {}
                        result => result?,
                    }
                }
            }
            Statement::Try {
                body,
                catch,
                otherwise,
                finally,
            } => {
                let result = match self.block(body) {
                    Ok(()) => otherwise
                        .as_ref()
                        .map_or(Ok(()), |branch| self.block(branch)),
                    Err(Signal::Error(error)) if error.phase == Phase::Cancelled => {
                        return Err(Signal::Error(error));
                    }
                    Err(_) => catch.as_ref().map_or(Ok(()), |branch| self.block(branch)),
                };
                if !matches!(&result, Err(Signal::Error(error)) if error.phase == Phase::Cancelled)
                    && let Some(finally) = finally
                {
                    self.block(finally)?;
                }
                result?;
            }
            Statement::Function(name, declaration) => {
                let function = self.object(Object::Function(
                    Routine {
                        name: Some(name.text.clone()),
                        declaration: declaration.clone(),
                        closure: self.current.clone(),
                        globals: self.globals.clone(),
                        path: self.path.clone(),
                        initializer: false,
                    },
                    Fields::new(),
                ));
                self.define(name.text.clone(), function);
            }
            Statement::Class(name, parent, methods) => {
                let parent = match parent {
                    Some(expression) => match self.evaluate(expression)? {
                        Value::Object(object) if matches!(&*object.borrow(), Object::Class(..)) => {
                            Some(object)
                        }
                        _ => {
                            return Err(
                                self.error(name.location, "Superclasse precisa ser uma classe.")
                            );
                        }
                    },
                    None => None,
                };
                self.define(name.text.clone(), Value::Null);
                let closure = if let Some(parent) = &parent {
                    let scope = self.nested(self.current.clone());
                    scope
                        .borrow_mut()
                        .values
                        .insert("super".into(), Value::Object(parent.clone()));
                    scope
                } else {
                    self.current.clone()
                };
                let methods = methods
                    .iter()
                    .map(|(name, declaration)| {
                        (
                            name.text.clone(),
                            Routine {
                                name: Some(name.text.clone()),
                                declaration: declaration.clone(),
                                closure: closure.clone(),
                                globals: self.globals.clone(),
                                path: self.path.clone(),
                                initializer: name.text == "construtor",
                            },
                        )
                    })
                    .collect();
                let class = self.object(Object::Class(
                    Class {
                        name: name.text.clone(),
                        parent,
                        methods,
                    },
                    Fields::new(),
                ));
                self.define(name.text.clone(), class);
            }
            Statement::Return(expression) => {
                return Err(Signal::Return(
                    self.optional_value(expression.as_ref())?,
                    at,
                ));
            }
            Statement::Break => return Err(Signal::Break(at)),
            Statement::Continue => return Err(Signal::Continue(at)),
        }
        Ok(())
    }
}
