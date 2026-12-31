use super::*;

impl Runtime<'_> {
    pub(super) fn bind(&mut self, mut routine: Routine, receiver: Value) -> Value {
        let scope = self.nested(routine.closure);
        scope.borrow_mut().values.insert("isto".into(), receiver);
        routine.closure = scope;
        self.object(Object::Function(routine, Fields::new()))
    }

    pub(super) fn get(&mut self, value: Value, name: &Token) -> Result<Value> {
        let Value::Object(object) = value else {
            return Err(self.error(
                name.location,
                "Você só pode acessar métodos do objeto e dicionários.",
            ));
        };
        let mut buffer = [0; 64];
        let key = utf16_key(&name.text, &mut buffer);
        let class = match &*object.borrow() {
            Object::Instance(class, fields, _) => {
                if let Some(value) = fields.get(key.as_ref()) {
                    return Ok(value.clone().nullish());
                }
                class.clone()
            }
            Object::Dictionary(fields) | Object::Module(fields) => {
                return Ok(fields
                    .get(key.as_ref())
                    .cloned()
                    .unwrap_or(Value::Null)
                    .nullish());
            }
            _ => {
                return Err(self.error(
                    name.location,
                    "Você só pode acessar métodos do objeto e dicionários.",
                ));
            }
        };
        let method = find_method(&class, &name.text).ok_or_else(|| {
            self.error(
                name.location,
                format!("Método {} não foi definido.", name.text),
            )
        })?;
        Ok(self.bind(method, Value::Object(object)))
    }

    pub(super) fn index(&self, value: Value, index: Value, at: Location) -> Result<Value> {
        let value = match value {
            Value::Text(text) => {
                let index = self.integer_index(&index, text.len(), at)?;
                let unit = (index >= 0.0).then(|| text.get(index as usize)).flatten();
                return Ok(Value::Text(unit.copied().into_iter().collect()));
            }
            Value::Object(object) => match &*object.borrow() {
                Object::List(items, properties) => {
                    let numeric = self.integer_index(&index, items.len(), at)?;
                    let value = if numeric < 0.0 {
                        properties.get(&key_string(&index))
                    } else {
                        items.get(numeric as usize)
                    };
                    return Ok(value.cloned().unwrap_or(Value::Undefined));
                }
                Object::Dictionary(fields)
                | Object::Module(fields)
                | Object::Function(_, fields)
                | Object::Class(_, fields)
                | Object::Instance(_, _, fields) => fields.get(&key_string(&index)).cloned(),
            },
            _ => return Err(self.error(at, "O valor não admite indexação.")),
        };
        Ok(value.filter(Value::js_truthy).unwrap_or(Value::Null))
    }

    pub(super) fn integer_index(&self, index: &Value, len: usize, at: Location) -> Result<f64> {
        let Value::Number(n) = index else {
            return Err(self.error(
                at,
                "Somente inteiros podem ser usados para indexar um vetor.",
            ));
        };
        if !n.is_finite() || n.fract() != 0.0 {
            return Err(self.error(
                at,
                "Somente inteiros podem ser usados para indexar um vetor.",
            ));
        }
        let i = wrap_index(*n, len);
        if i >= len as f64 {
            return Err(self.error(at, "Índice fora do intervalo."));
        }
        Ok(i)
    }

    pub(super) fn set_index(
        &mut self,
        value: Value,
        index: Value,
        new: Value,
        at: Location,
    ) -> Result<()> {
        let Value::Object(object) = value else {
            return Err(self.error(at, "O valor não admite sobrescrita por índice."));
        };
        if let Value::Number(index) = &index
            && (0.0..f64::from(u32::MAX)).contains(index)
            && index.fract() == 0.0
            && let Object::List(items, _) = &mut *object.borrow_mut()
        {
            let index = *index as usize;
            self.resize_list(items, items.len().max(index + 1), Value::Null, at)?;
            items[index] = new;
            return Ok(());
        }
        let key = key_string(&index);
        if "length".encode_utf16().eq(key.iter().copied())
            && matches!(&*object.borrow(), Object::List(..))
        {
            let length = new.js_number();
            if !(0.0..=f64::from(u32::MAX)).contains(&length) || length.fract() != 0.0 {
                return Err(self.error(at, "Tamanho de vetor inválido."));
            }
            let Object::List(items, _) = &mut *object.borrow_mut() else {
                unreachable!();
            };
            return self.resize_list(items, length as usize, Value::Undefined, at);
        }
        let numeric = index.js_number();
        match &mut *object.borrow_mut() {
            Object::List(items, properties) => {
                let n = wrap_index(numeric, items.len());
                let array_index = (0.0..f64::from(u32::MAX)).contains(&n)
                    && n.fract() == 0.0
                    && (numeric < 0.0 || number_key(&key, n));
                let filled = n.ceil();
                if filled > f64::from(u32::MAX) {
                    return Err(self.error(at, "Índice excede o tamanho máximo do vetor."));
                }
                let length = (filled as usize + usize::from(array_index)).max(items.len());
                self.resize_list(items, length, Value::Null, at)?;
                if array_index {
                    items[n as usize] = new;
                } else {
                    let key = if numeric < 0.0 && !items.is_empty() {
                        key_string(&Value::Number(n))
                    } else {
                        key
                    };
                    properties.insert(key, new);
                }
            }
            Object::Dictionary(fields)
            | Object::Module(fields)
            | Object::Function(_, fields)
            | Object::Class(_, fields)
            | Object::Instance(_, _, fields) => {
                fields.insert(key, new);
            }
        }
        Ok(())
    }

    pub(super) fn resize_list(
        &mut self,
        items: &mut Vec<Value>,
        length: usize,
        fill: Value,
        at: Location,
    ) -> Result<()> {
        if length <= items.len() {
            items.truncate(length);
            return Ok(());
        }
        let original = items.len();
        self.poll(at)?;
        items
            .try_reserve(length - original)
            .map_err(|_| self.error(at, "Não foi possível expandir o vetor."))?;
        while items.len() < length {
            if let Err(signal) = self.poll(at) {
                items.truncate(original);
                return Err(signal);
            }
            items.resize(items.len().saturating_add(4096).min(length), fill.clone());
        }
        Ok(())
    }
}
