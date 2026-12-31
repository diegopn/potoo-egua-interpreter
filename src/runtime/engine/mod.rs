use std::cell::RefCell;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::Duration;

use crate::builtins;
use crate::lexer::{Kind, Token};
use crate::parser::{Expr, Statement, Stmt};
use crate::value::{Class, Fields, Object, ObjectRef, Routine, Value, bit_number};
use crate::{Diagnostic, Host, Location, ParsedProgram, Phase, Step};

mod calls;
mod execution;
mod expressions;
mod objects;

fn utf16_key<'a>(name: &str, buffer: &'a mut [u16; 64]) -> std::borrow::Cow<'a, [u16]> {
    let mut length = 0;
    for unit in name.encode_utf16() {
        if length == buffer.len() {
            return std::borrow::Cow::Owned(name.encode_utf16().collect());
        }
        buffer[length] = unit;
        length += 1;
    }
    std::borrow::Cow::Borrowed(&buffer[..length])
}

const CONSTRUCTOR_PROPERTY: [u16; 11] = [
    b'c' as u16,
    b'o' as u16,
    b'n' as u16,
    b's' as u16,
    b't' as u16,
    b'r' as u16,
    b'u' as u16,
    b'c' as u16,
    b't' as u16,
    b'o' as u16,
    b'r' as u16,
];

pub(crate) type Environment = Rc<RefCell<Scope>>;

pub(crate) struct Scope {
    parent: Option<Environment>,
    values: HashMap<String, Value>,
}

pub(crate) enum Signal {
    Error(Diagnostic),
    Return(Value, Location),
    Break(Location),
    Continue(Location),
}

pub(crate) type Result<T> = std::result::Result<T, Signal>;

struct Registry<T>(Vec<Weak<RefCell<T>>>);

impl<T> Default for Registry<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> Registry<T> {
    fn insert(&mut self, value: T) -> Rc<RefCell<T>> {
        if self.0.len() == self.0.capacity() {
            self.0.retain(|entry| entry.strong_count() != 0);
        }
        let value = Rc::new(RefCell::new(value));
        self.0.push(Rc::downgrade(&value));
        value
    }
}

#[derive(Default)]
pub(crate) struct State {
    globals: Option<Environment>,
    environments: Registry<Scope>,
    objects: Registry<Object>,
    random: Option<u64>,
}

impl Drop for State {
    fn drop(&mut self) {
        // Environments and mutable values can refer back to themselves.
        for scope in self.environments.0.iter().filter_map(Weak::upgrade) {
            scope.borrow_mut().values.clear();
        }
        for object in self.objects.0.iter().filter_map(Weak::upgrade) {
            *object.borrow_mut() = Object::Dictionary(Fields::new());
        }
    }
}

pub(crate) struct Runtime<'a> {
    state: &'a mut State,
    pub host: &'a mut dyn Host,
    report_steps: bool,
    check_cancellation: bool,
    globals: Environment,
    current: Environment,
    module_path: Option<PathBuf>,
    path: Option<PathBuf>,
    call_stack: Vec<Option<String>>,
    imports: usize,
}

impl State {
    pub fn execute(
        &mut self,
        statements: &[Stmt],
        path: Option<&Path>,
        host: &mut dyn Host,
    ) -> std::result::Result<(), Diagnostic> {
        let current = if let Some(globals) = &self.globals {
            globals.clone()
        } else {
            let globals = self.global_scope();
            self.globals = Some(globals.clone());
            globals
        };
        let module_path = host.entry_import_path(path).map(Path::to_owned);
        let report_steps = host.step_events_enabled();
        let check_cancellation = host.cancellation_enabled();
        let mut runtime = Runtime {
            state: self,
            host,
            report_steps,
            check_cancellation,
            globals: current.clone(),
            current,
            module_path,
            path: path.map(Path::to_owned),
            call_stack: Vec::new(),
            imports: 0,
        };
        runtime.statements(statements).map_err(|signal| {
            let mut diagnostic = match signal {
                Signal::Error(error) => error,
                Signal::Return(_, at) | Signal::Break(at) | Signal::Continue(at) => at.error(
                    Phase::Runtime,
                    "Comando de controle escapou do escopo de execução.",
                ),
            };
            if diagnostic.path.is_none() {
                diagnostic.path = runtime.path.clone();
            }
            diagnostic
        })
    }

    fn global_scope(&mut self) -> Environment {
        let mut values = builtins::globals();
        values.insert(
            "exports".into(),
            Value::Object(self.objects.insert(Object::Dictionary(Fields::new()))),
        );
        self.environments.insert(Scope {
            parent: None,
            values,
        })
    }
}

impl Runtime<'_> {
    pub fn error(&self, at: Location, message: impl Into<String>) -> Signal {
        let mut error = at.error(Phase::Runtime, message);
        error.path = self.path.clone();
        Signal::Error(error)
    }

    pub(super) fn cancelled(&self, at: Location) -> Signal {
        let mut error = at.error(Phase::Cancelled, "A execução foi cancelada.");
        error.path = self.path.clone();
        Signal::Error(error)
    }

    pub fn host_error(&self, at: Location, error: io::Error) -> Signal {
        if error.kind() == io::ErrorKind::Interrupted {
            self.cancelled(at)
        } else {
            self.error(at, error.to_string())
        }
    }

    pub fn poll(&mut self, at: Location) -> Result<()> {
        if self.check_cancellation && self.host.cancelled() {
            return Err(self.cancelled(at));
        }
        Ok(())
    }

    pub fn wait(&mut self, at: Location, duration: Duration) -> Result<()> {
        if !self.check_cancellation {
            return self
                .host
                .wait(duration)
                .map_err(|error| self.host_error(at, error));
        }
        let mut remaining = duration;
        loop {
            self.poll(at)?;
            let interval = remaining.min(Duration::from_millis(50));
            self.host
                .wait(interval)
                .map_err(|error| self.host_error(at, error))?;
            remaining -= interval;
            if remaining.is_zero() {
                return self.poll(at);
            }
        }
    }

    pub fn object(&mut self, object: Object) -> Value {
        Value::Object(self.state.objects.insert(object))
    }

    pub fn list(&mut self, values: Vec<Value>) -> Value {
        self.object(Object::List(values, Fields::new()))
    }

    pub(super) fn nested(&mut self, parent: Environment) -> Environment {
        self.state.environments.insert(Scope {
            parent: Some(parent),
            values: HashMap::new(),
        })
    }

    pub(super) fn define(&mut self, name: String, value: Value) {
        self.current.borrow_mut().values.insert(name, value);
    }
}

fn ancestor(current: &Environment, depth: usize) -> Option<Environment> {
    let mut scope = current.clone();
    for _ in 0..depth {
        let parent = scope.borrow().parent.clone()?;
        scope = parent;
    }
    Some(scope)
}

fn find_scope(current: &Environment, name: &str) -> Option<Environment> {
    let mut scope = current.clone();
    loop {
        let parent = {
            let current = scope.borrow();
            if current
                .values
                .get(name)
                .is_some_and(|value| !matches!(value, Value::Undefined))
            {
                return Some(scope.clone());
            }
            current.parent.clone()?
        };
        scope = parent;
    }
}

fn find(scope: &Environment, name: &str) -> Option<Value> {
    let mut scope = scope.clone();
    loop {
        let parent = {
            let current = scope.borrow();
            if let Some(value) = current
                .values
                .get(name)
                .filter(|value| !matches!(value, Value::Undefined))
            {
                return Some(value.clone());
            }
            current.parent.clone()?
        };
        scope = parent;
    }
}

fn find_method(class: &ObjectRef, name: &str) -> Option<Routine> {
    let mut class = class.clone();
    loop {
        let parent = {
            let object = class.borrow();
            let Object::Class(data, _) = &*object else {
                return None;
            };
            if let Some(method) = data.methods.get(name) {
                return Some(method.clone());
            }
            data.parent.clone()?
        };
        class = parent;
    }
}

fn key_string(value: &Value) -> Rc<[u16]> {
    match value {
        Value::Text(text) => text.clone(),
        _ => value.js_string_units().into(),
    }
}

fn object_prototype_has(key: &[u16]) -> bool {
    [
        "__defineGetter__",
        "__defineSetter__",
        "__lookupGetter__",
        "__lookupSetter__",
        "__proto__",
        "constructor",
        "hasOwnProperty",
        "isPrototypeOf",
        "propertyIsEnumerable",
        "toLocaleString",
        "toString",
        "valueOf",
    ]
    .iter()
    .any(|name| name.encode_utf16().eq(key.iter().copied()))
}

fn number_key(key: &[u16], number: f64) -> bool {
    crate::value::number_string(number)
        .encode_utf16()
        .eq(key.iter().copied())
}

fn wrap_index(index: f64, len: usize) -> f64 {
    if index < 0.0 && len != 0 {
        index.rem_euclid(len as f64)
    } else {
        index
    }
}

pub(crate) fn contains_text(haystack: &[u16], needle: &[u16]) -> bool {
    needle.is_empty() || haystack.windows(needle.len()).any(|piece| piece == needle)
}

pub(crate) fn pow(base: f64, exponent: f64) -> f64 {
    if exponent.is_nan() || (base.abs() == 1.0 && exponent.is_infinite()) {
        f64::NAN
    } else {
        base.powf(exponent)
    }
}
