use super::*;

impl Runtime<'_> {
    pub(super) fn optional_value(&mut self, expression: Option<&Expr>) -> Result<Value> {
        expression.map_or(Ok(Value::Null), |expression| self.evaluate(expression))
    }

    pub(super) fn lookup(&self, name: &Token, depth: Option<usize>) -> Result<Value> {
        if let Some(depth) = depth {
            return Ok(ancestor(&self.current, depth)
                .and_then(|scope| scope.borrow().values.get(&name.text).cloned())
                .unwrap_or(Value::Undefined));
        }
        find(&self.globals, &name.text).ok_or_else(|| {
            self.error(
                name.location,
                format!("Variável não definida '{}'.", name.text),
            )
        })
    }

    pub(super) fn evaluate(&mut self, expr: &Expr) -> Result<Value> {
        match expr {
            Expr::Literal(value) => Ok(value.clone()),
            Expr::Name(name, depth) => self.lookup(name, *depth),
            Expr::Super(keyword, method, depth) => {
                let Value::Object(class) = self.lookup(keyword, *depth)? else {
                    return Err(self.error(keyword.location, "Superclasse não definida."));
                };
                let receiver = (*depth)
                    .and_then(|n| n.checked_sub(1))
                    .and_then(|n| ancestor(&self.current, n))
                    .and_then(|scope| scope.borrow().values.get("isto").cloned())
                    .unwrap_or(Value::Undefined);
                let function = find_method(&class, &method.text)
                    .ok_or_else(|| self.error(method.location, "Método chamado indefinido."))?;
                Ok(self.bind(function, receiver))
            }
            Expr::Assign(name, depth, expression) => {
                let value = self.evaluate(expression)?;
                let scope = if let Some(depth) = depth {
                    ancestor(&self.current, *depth)
                } else if self
                    .globals
                    .borrow()
                    .values
                    .get(&name.text)
                    .is_some_and(|value| !matches!(value, Value::Undefined))
                {
                    Some(self.globals.clone())
                } else {
                    find_scope(&self.current, &name.text)
                };
                let scope = scope.ok_or_else(|| {
                    self.error(
                        name.location,
                        format!("Variável não definida '{}'.", name.text),
                    )
                })?;
                let mut scope = scope.borrow_mut();
                if let Some(slot) = scope.values.get_mut(&name.text) {
                    *slot = value.clone();
                } else {
                    scope.values.insert(name.text.clone(), value.clone());
                }
                Ok(value)
            }
            Expr::Group(expression) => self.evaluate(expression),
            Expr::Unary(operator, expression) => {
                let right = self.evaluate(expression)?;
                match operator.kind {
                    Kind::Bang => Ok(Value::Bool(!right.truthy())),
                    Kind::Minus => match right {
                        Value::Number(number) => Ok(Value::Number(-number)),
                        _ => Err(self.error(operator.location, "Operador precisa ser um número.")),
                    },
                    Kind::BitNot => Ok(Value::Number(f64::from(!bit_number(right.js_number())))),
                    _ => unreachable!(),
                }
            }
            Expr::Binary(left, operator, right) => {
                let left = self.evaluate(left)?;
                match operator.kind {
                    Kind::And if !left.truthy() => Ok(left),
                    Kind::Or if left.truthy() => Ok(left),
                    Kind::And | Kind::Or => self.evaluate(right),
                    _ => {
                        let right = self.evaluate(right)?;
                        self.binary(left, operator, right)
                    }
                }
            }
            Expr::List(expressions) => {
                let values = self.arguments(expressions)?;
                Ok(self.list(values))
            }
            Expr::Dictionary(entries) => {
                let mut values = Fields::new();
                for (key, expression) in entries {
                    let key = key_string(&self.evaluate(key)?);
                    values.insert(key, self.evaluate(expression)?);
                }
                Ok(self.object(Object::Dictionary(values)))
            }
            Expr::Function(declaration) => Ok(self.object(Object::Function(
                Routine {
                    name: None,
                    declaration: declaration.clone(),
                    closure: self.current.clone(),
                    globals: self.globals.clone(),
                    path: self.path.clone(),
                    initializer: false,
                },
                Fields::new(),
            ))),
            Expr::Call(callee, at, arguments) => {
                let callee = self.evaluate(callee)?;
                let args = self.arguments(arguments)?;
                self.call(callee, args, *at)
            }
            Expr::Get(object, name) => {
                let object = self.evaluate(object)?;
                self.get(object, name)
            }
            Expr::Set(object, name, expr) => {
                let Value::Object(object) = self.evaluate(object)? else {
                    return Err(self.error(
                        name.location,
                        "Somente instâncias e dicionários podem possuir campos.",
                    ));
                };
                if !matches!(
                    &*object.borrow(),
                    Object::Instance(..) | Object::Dictionary(..)
                ) {
                    return Err(self.error(
                        name.location,
                        "Somente instâncias e dicionários podem possuir campos.",
                    ));
                }
                let value = self.evaluate(expr)?;
                let mut buffer = [0; 64];
                let key = utf16_key(&name.text, &mut buffer);
                match &mut *object.borrow_mut() {
                    Object::Dictionary(fields) => {
                        fields.insert_slice(&key, value);
                        Ok(Value::Undefined)
                    }
                    Object::Instance(_, fields, _) => {
                        fields.insert_slice(&key, value.clone());
                        Ok(value)
                    }
                    _ => unreachable!(),
                }
            }
            Expr::Index(object, at, index) => {
                let object = self.evaluate(object)?;
                let index = self.evaluate(index)?;
                self.index(object, index, *at)
            }
            Expr::SetIndex(object, at, index, expr) => {
                let object = self.evaluate(object)?;
                let index = self.evaluate(index)?;
                let value = self.evaluate(expr)?;
                self.set_index(object, index, value, *at)?;
                Ok(Value::Undefined)
            }
            Expr::Import(path, at) => {
                let path = self.evaluate(path)?;
                self.import(path, *at)
            }
        }
    }

    pub(super) fn arguments(&mut self, expressions: &[Expr]) -> Result<Vec<Value>> {
        expressions
            .iter()
            .map(|expression| self.evaluate(expression))
            .collect()
    }

    pub(super) fn binary(&self, left: Value, operator: &Token, right: Value) -> Result<Value> {
        use Kind::*;
        if operator.kind == Plus {
            if let (Value::Text(a), Value::Text(b)) = (&left, &right) {
                return Ok(Value::Text(a.iter().chain(b.iter()).copied().collect()));
            }
        }

        match operator.kind {
            Equal => return Ok(Value::Bool(left.strict_eq(&right))),
            NotEqual => return Ok(Value::Bool(!left.strict_eq(&right))),
            In => {
                let present = match &right {
                    Value::Text(haystack) => contains_text(haystack, &key_string(&left)),
                    Value::Object(object) => match &*object.borrow() {
                        Object::List(items, _) => {
                            items.iter().any(|item| item.same_value_zero(&left))
                        }
                        Object::Dictionary(values) => {
                            let key = key_string(&left);
                            if values.contains_key(&CONSTRUCTOR_PROPERTY[..]) {
                                return Err(self.error(
                                    operator.location,
                                    "Tipo de chamada inválida com 'em'.",
                                ));
                            }
                            values.contains_key(&key) || object_prototype_has(&key)
                        }
                        _ => {
                            return Err(
                                self.error(operator.location, "Tipo de chamada inválida com 'em'.")
                            );
                        }
                    },
                    _ => {
                        return Err(
                            self.error(operator.location, "Tipo de chamada inválida com 'em'.")
                        );
                    }
                };
                return Ok(Value::Bool(present));
            }
            _ => {}
        }

        let (Value::Number(left), Value::Number(right)) = (left, right) else {
            let message = if operator.kind == Plus {
                "Operadores precisam ser dois números ou duas strings."
            } else {
                "Operadores precisam ser números."
            };
            return Err(self.error(operator.location, message));
        };

        Ok(match operator.kind {
            Plus => Value::Number(left + right),
            Minus => Value::Number(left - right),
            Star => Value::Number(left * right),
            Slash => Value::Number(left / right),
            Percent => Value::Number(left % right),
            Power => Value::Number(pow(left, right)),
            Less => Value::Bool(left < right),
            LessEqual => Value::Bool(left <= right),
            Greater => Value::Bool(left > right),
            GreaterEqual => Value::Bool(left >= right),
            BitAnd => Value::Number(f64::from(bit_number(left) & bit_number(right))),
            BitOr => Value::Number(f64::from(bit_number(left) | bit_number(right))),
            BitXor => Value::Number(f64::from(bit_number(left) ^ bit_number(right))),
            ShiftLeft => Value::Number(f64::from(
                bit_number(left).wrapping_shl(bit_number(right) as u32),
            )),
            ShiftRight => Value::Number(f64::from(
                bit_number(left).wrapping_shr(bit_number(right) as u32),
            )),
            _ => unreachable!(),
        })
    }
}
