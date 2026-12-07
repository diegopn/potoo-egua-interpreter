use super::*;

impl Runtime<'_> {
    pub(super) fn call(
        &mut self,
        callee: Value,
        mut args: Vec<Value>,
        at: Location,
    ) -> Result<Value> {
        if let Value::Native(native) = callee {
            if args.len() < native.arity {
                args.resize(native.arity, Value::Null);
            }
            return match builtins::invoke(self, &native, &args, at) {
                Err(Signal::Break(_) | Signal::Continue(_)) => {
                    Err(self.error(at, "Controle de laço fora da função integrada."))
                }
                result => result,
            };
        }
        let Value::Object(object) = callee else {
            return Err(self.error(at, "Só pode chamar função ou classe."));
        };
        let routine = match &*object.borrow() {
            Object::Function(routine, _) => Some(routine.clone()),
            Object::Class(..) => None,
            _ => return Err(self.error(at, "Só pode chamar função ou classe.")),
        };
        if let Some(routine) = routine {
            let params = &routine.declaration.parameters;
            if args.len() < params.len() {
                args.resize(params.len(), Value::Null);
            } else if params.last().is_some_and(|parameter| parameter.wildcard) {
                let tail = args.split_off(params.len() - 1);
                args.push(self.list(tail));
            }
            return self.call_routine(&routine, &args, at);
        }
        let instance = self.object(Object::Instance(
            object.clone(),
            Fields::new(),
            Fields::new(),
        ));
        if let Some(initializer) = find_method(&object, "construtor") {
            let arity = initializer.declaration.parameters.len();
            if args.len() < arity {
                args.resize(arity, Value::Null);
            }
            let bound = self.bind(initializer, instance.clone());
            self.call_callback(&bound, &args, at)?;
        }
        Ok(instance)
    }

    pub fn call_callback(
        &mut self,
        callback: &Value,
        args: &[Value],
        at: Location,
    ) -> Result<Value> {
        if let Value::Object(object) = callback {
            let routine = match &*object.borrow() {
                Object::Function(routine, _) => Some(routine.clone()),
                _ => None,
            };
            if let Some(routine) = routine {
                return self.call_routine(&routine, args, at);
            }
        }
        Err(self.error(at, "O segundo parâmetro deve ser uma função."))
    }

    pub(super) fn call_routine(
        &mut self,
        routine: &Routine,
        args: &[Value],
        at: Location,
    ) -> Result<Value> {
        if self.call_stack.len() >= 128 {
            return Err(self.error(at, "Limite de chamadas de função atingido."));
        }
        let environment = self.nested(routine.closure.clone());
        for (index, parameter) in routine.declaration.parameters.iter().enumerate() {
            let value = match args.get(index) {
                Some(Value::Null) => match &parameter.default {
                    Some(Expr::Literal(value)) => value.clone(),
                    Some(_) => Value::Undefined,
                    None => Value::Null,
                },
                Some(value) => value.clone(),
                None => Value::Undefined,
            };
            environment
                .borrow_mut()
                .values
                .insert(parameter.name.text.clone(), value);
        }
        let original = std::mem::replace(&mut self.path, routine.path.clone());
        let original_globals = std::mem::replace(&mut self.globals, routine.globals.clone());
        self.call_stack
            .push(self.report_steps.then(|| routine.name.clone()).flatten());
        let returned = self.in_scope(&routine.declaration.body, environment);
        self.call_stack.pop();
        self.path = original;
        self.globals = original_globals;
        let value = match returned {
            Err(Signal::Return(value, _)) => value,
            Ok(()) => Value::Null,
            Err(other) => return Err(other),
        };
        if routine.initializer {
            Ok(find(&routine.closure, "isto").unwrap_or(Value::Undefined))
        } else {
            Ok(value)
        }
    }

    pub(super) fn import(&mut self, path: Value, at: Location) -> Result<Value> {
        let Value::Text(path) = path else {
            return Err(self.error(at, "O caminho da importação deve ser um texto."));
        };
        let path = String::from_utf16_lossy(&path);
        if let Some(library) = builtins::module(&path) {
            return Ok(self.object(library));
        }
        if self.imports >= 64 {
            return Err(self.error(at, "Limite de importações aninhadas atingido."));
        }
        let module = self
            .host
            .load_module(self.module_path.as_deref(), &path)
            .map_err(|error| self.host_error(at, error))?;
        let program = crate::parse(&module.source)
            .and_then(ParsedProgram::resolve)
            .map_err(|mut error| {
                error.path = Some(module.path.clone());
                Signal::Error(error)
            })?;
        let root = self.state.global_scope();
        let caller_globals = std::mem::replace(&mut self.globals, root.clone());
        let caller_module = self.module_path.replace(module.path.clone());
        let original = self.path.replace(module.path);
        self.imports += 1;
        let result = self.in_scope(&program.0, root.clone());
        self.imports -= 1;
        root.borrow_mut().parent = Some(caller_globals.clone());
        self.path = original;
        self.module_path = caller_module;
        self.globals = caller_globals;
        result?;
        let exported = find(&root, "exports").unwrap_or(Value::Undefined);
        if let Value::Object(object) = &exported
            && let Object::Dictionary(fields) = &*object.borrow()
        {
            return Ok(self.object(Object::Module(fields.clone())));
        }
        Ok(exported)
    }

    pub fn random(&mut self) -> f64 {
        let state = self
            .state
            .random
            .get_or_insert_with(|| self.host.random_seed());
        *state = state.wrapping_add(0x9e3779b97f4a7c15);
        let bits = (*state ^ (*state >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        let bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((bits ^ (bits >> 31)) >> 11) as f64 / 9_007_199_254_740_992.0
    }
}
