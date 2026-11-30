#![allow(clippy::needless_late_init)]
#![allow(clippy::new_without_default)]

use core::panic;
use std::cell::RefCell;
use std::io::{Read, Write};
use std::mem::DropGuard;
use std::rc::Rc;
use std::{any::Any, collections::HashMap};
// decisions:
// our lua starts at 0
use std::fs::{self, read_to_string};

use crate::parser::{LobsterParser, Stmt};

#[cfg(test)]
mod e2e;
#[cfg(test)]
mod errortest;
mod fraction;
mod linked_hash_map;
mod parser;
mod tokenizer;

use linked_hash_map::LinkedHashMap;

use fraction::Fraction;

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub enum Builtin {
    Print,
    Execute,
    FileOpen,
    FileRead,
    FileWrite,
    Fork,
    Bind,
    Accept,
    TcpStreamRead,
    TcpStreamWrite,
    TcpStreamClose,
    StringGmatch,
    StringLen,
    TablePack,
    TableUnpack,
    Next,
}

#[derive(Debug, Clone)]
pub enum Value {
    Nil,
    Number(i64),
    Fraction(Fraction),
    String(String),
    Bool(bool),
    Closure {
        captures: HashMap<String, Rc<RefCell<Value>>>,
        params: Vec<String>,
        body: Vec<Stmt>,
    },
    Builtin(Builtin),
    Table(Rc<RefCell<LinkedHashMap<Value, Value>>>),
    FsFile(Rc<RefCell<fs::File>>),
    TcpStream(Rc<RefCell<std::net::TcpStream>>),
    TcpListener(Rc<RefCell<std::net::TcpListener>>),
}

pub struct TableMut<'a>(std::cell::RefMut<'a, LinkedHashMap<Value, Value>>);
// pub struct TableRef<'a>(std::cell::Ref<'a, HashMap<Value, Value>>);

impl TableMut<'_> {
    fn get_elem(&self, name: &str) -> Option<Value> {
        self.0.get(&Value::new_string(name)).cloned()
    }

    fn set_elem(&mut self, name: &str, value: Value) {
        self.0.insert(Value::new_string(name), value);
    }

    fn get(&self, key: &Value) -> Option<Value> {
        self.0.get(key).cloned()
    }

    fn set(&mut self, key: Value, value: Value) {
        if value == Value::Nil {
            self.0.remove(&key);
        } else {
            self.0.insert(key, value);
        }
    }

    fn next(&self, key: Option<Value>) -> Option<(Value, Value)> {
        self.0
            .next(key.as_ref())
            .map(|(k, v)| (k.clone(), v.clone()))
    }

    fn len(&self) -> usize {
        self.0.len()
    }
}

impl Value {
    pub fn new_string(s: impl Into<String>) -> Self {
        Value::String(s.into())
    }

    pub fn new_table() -> Self {
        Value::Table(Default::default())
    }
}

impl Value {
    pub fn is_table(&self) -> bool {
        matches!(self, Value::Table(_))
    }

    pub fn try_as_table<'a>(&'a self) -> Option<TableMut<'a>> {
        match self {
            Value::Table(t) => Some(TableMut(t.borrow_mut())),
            _ => None,
        }
    }
}

impl Value {
    fn try_as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Nil, Self::Nil) => true,
            (Self::Nil, _) => false,
            (_, Self::Nil) => false,
            (Self::Number(l0), Self::Number(r0)) => l0 == r0,
            (Self::Number(_), _) => false,
            (Self::Fraction(l0), Self::Fraction(r0)) => l0 == r0,
            (Self::Fraction(_), _) => false,
            (Self::String(l0), Self::String(r0)) => l0 == r0,
            (Self::String(_), _) => false,
            (Self::Bool(l0), Self::Bool(r0)) => l0 == r0,
            (Self::Bool(_), _) => false,
            (Self::Builtin(l0), Self::Builtin(r0)) => l0 == r0,
            (Self::Builtin(_), _) => false,
            (Self::Closure { .. }, _) => false,
            (Self::Table(_), _) => todo!("No time, sorry"),
            (Self::FsFile(_), _) => todo!("dont go comparing your files kids"),
            (Self::TcpListener(_), _) => todo!("listen to your Mom, don't do TCP"),
            (Self::TcpStream(_), _) => todo!("TcpStream not yet ready"),
        }
    }
}
impl Eq for Value {}

impl std::hash::Hash for Value {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        match self {
            Value::Nil => {}
            Value::Number(n) => n.hash(state),
            Value::Fraction(_fraction) => todo!(),
            Value::String(s) => s.hash(state),
            Value::Bool(_) => todo!(),
            Value::Builtin(b) => b.hash(state),
            Value::Closure {
                captures: _,
                params: _,
                body: _,
            } => todo!(),
            Value::Table(_hash_map) => todo!(),
            Value::FsFile(_file) => todo!(),
            Value::TcpListener(_listener) => todo!(),
            Value::TcpStream(_listener) => todo!(),
        }
    }
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Nil => write!(f, "nil"),
            Value::Number(n) => write!(f, "{n}"),
            Value::Fraction(n) => write!(f, "{n}"),
            Value::String(s) => write!(f, "{s}"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Builtin(b) => write!(f, "function {b:?}"),
            Value::Closure {
                captures: _,
                params,
                body: _,
            } => write!(f, "function {params:#?}"),
            Value::Table(hash_map) => write!(f, "{hash_map:?}"),
            Value::FsFile(file) => write!(f, "fiel {file:?}"),
            Value::TcpListener(listener) => write!(f, "listener, your mom: {listener:?}"),
            Value::TcpStream(stream) => write!(f, "strom {stream:?}"),
        }
    }
}

#[expect(clippy::match_single_binding)]
impl Value {
    fn as_fraction(&self) -> Result<Fraction, &'static str> {
        match self {
            Self::Number(n) => Ok(Fraction::new(*n, 1)),
            Self::Fraction(f) => Ok(*f),
            _ => Err("NOT FRACTIONABLE"),
        }
    }

    fn add(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (Value::Number(l), Value::Number(r)) => Ok(Self::Number(l + r)),
            (lv, rv) => Ok(Value::Fraction(lv.as_fraction()? + rv.as_fraction()?)),
        }
    }

    fn sub(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (Value::Number(l), Value::Number(r)) => Ok(Self::Number(l - r)),
            (lv, rv) => Ok(Value::Fraction(lv.as_fraction()? - rv.as_fraction()?)),
        }
    }
    fn div(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (lv, rv) => Ok(Value::Fraction(lv.as_fraction()? / rv.as_fraction()?)),
        }
    }
    fn mul(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (Value::Number(l), Value::Number(r)) => Ok(Self::Number(l * r)),
            (lv, rv) => Ok(Value::Fraction(lv.as_fraction()? * rv.as_fraction()?)),
        }
    }
    fn exp(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (Value::Number(l), Value::Number(r)) => {
                Ok(Self::Number(l.pow(r.try_into().expect("TODO"))))
            }
            _ => Err("PANIK"),
        }
    }
    fn r#mod(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (Value::Number(l), Value::Number(r)) => Ok(Self::Number(l % r)),
            _ => Err("PANIK"),
        }
    }
    fn and(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (Value::Bool(l), Value::Bool(r)) => Ok(Self::Bool(l && r)),
            _ => Err("PANIK"),
        }
    }
    fn or(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (Value::Bool(l), Value::Bool(r)) => Ok(Self::Bool(l || r)),
            _ => Err("PANIK"),
        }
    }
    fn lshift(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (Value::Number(l), Value::Number(r)) => Ok(Self::Number(l << r)),
            _ => Err("PANIK"),
        }
    }
    fn rshift(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (Value::Number(l), Value::Number(r)) => Ok(Self::Number(l >> r)),
            _ => Err("PANIK"),
        }
    }

    fn concat(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (Value::String(l), Value::String(r)) => Ok(Self::String(l + &r)),
            (Value::String(l), Value::Number(r)) => Ok(Self::String(format!("{l}{r}"))),
            (Value::Number(l), Value::String(r)) => Ok(Self::String(format!("{l}{r}"))),
            _ => Err("PANIK?????"),
        }
    }

    fn gt(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (Value::Number(l), Value::Number(r)) => Ok(Self::Bool(l > r)),
            _ => Err("PANIK"),
        }
    }

    fn lt(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (Value::Number(l), Value::Number(r)) => Ok(Self::Bool(l < r)),
            _ => Err("PANIK"),
        }
    }

    fn geq(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (Value::Number(l), Value::Number(r)) => Ok(Self::Bool(l >= r)),
            _ => Err("PANIK"),
        }
    }

    fn leq(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (Value::Number(l), Value::Number(r)) => Ok(Self::Bool(l <= r)),
            _ => Err("PANIK"),
        }
    }

    fn bitor(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (Value::Number(l), Value::Number(r)) => Ok(Self::Number(l | r)),
            _ => Err("PANIK"),
        }
    }

    fn bitand(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (Value::Number(l), Value::Number(r)) => Ok(Self::Number(l & r)),
            _ => Err("PANIK"),
        }
    }

    fn bitxor(self, rhs: Self) -> Result<Value, &'static str> {
        match (self, rhs) {
            (Value::Number(l), Value::Number(r)) => Ok(Self::Number(l ^ r)),
            _ => Err("PANIK"),
        }
    }

    fn get(&self, name: &Value) -> Result<Value, &'static str> {
        match self {
            Value::Table(ref_cell) => {
                let table = ref_cell.borrow();
                Ok(table.get(name).expect("todo").clone())
            }
            _ => Err("this is not a -bucket- table"),
        }
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Value::String(value.to_string())
    }
}

pub trait StdOut: Any + std::io::Write {}
impl<T> StdOut for T where T: Any + std::io::Write {}

pub struct Context {
    stdout: Box<dyn StdOut>,
    globals: HashMap<String, Rc<RefCell<Value>>>,
    locals: Vec<HashMap<String, Rc<RefCell<Value>>>>,
}

impl Context {
    pub fn new() -> Self {
        Self::new_with_output(Box::new(std::io::stdout()))
    }

    pub fn new_with_output(stdout: Box<dyn StdOut>) -> Self {
        let globals = default_globals();
        let mut context = Context {
            stdout,
            globals,
            locals: vec![HashMap::new()],
        };
        let prelude_source = include_str!("prelude.lua");
        let prelude_ast = match LobsterParser::parse(prelude_source.to_string()) {
            Ok(ast) => ast,
            Err(e) => {
                panic!("{}", e.render("<prelude.lua>", prelude_source));
            }
        };
        run_block(&prelude_ast, &mut context).expect("TODO");
        context
    }

    pub fn get(&self, name: &str) -> Option<Value> {
        for scope in self.locals.iter().rev() {
            if let Some(val) = scope.get(name) {
                return Some(val.borrow().clone());
            }
        }
        self.globals.get(name).map(|v| v.borrow().clone())
    }

    pub fn insert(&mut self, name: String, value: Value) {
        use std::collections::hash_map::Entry;
        for scope in self.locals.iter().rev() {
            if let Some(val) = scope.get(&name) {
                *val.borrow_mut() = value;
                return;
            }
        }

        match self.globals.entry(name) {
            Entry::Occupied(mut occupied_entry) => {
                *occupied_entry.get_mut().borrow_mut() = value;
            }
            Entry::Vacant(vacant_entry) => {
                vacant_entry.insert(Rc::new(RefCell::new(value)));
            }
        }
    }

    pub fn insert_local(&mut self, name: String, value: Value) {
        self.locals
            .last_mut()
            .unwrap()
            .insert(name, Rc::new(RefCell::new(value)));
    }

    pub fn enter_scope(&mut self) {
        self.locals.push(HashMap::new());
    }

    pub fn enter_scope_with_captures(&mut self, captures: HashMap<String, Rc<RefCell<Value>>>) {
        self.locals.push(captures);
    }

    pub fn leave_scope(&mut self) {
        self.locals.pop();
    }

    pub fn dump_locals(&self) -> HashMap<String, Rc<RefCell<Value>>> {
        let mut all_the_locals = HashMap::new();
        for scope in self.locals.iter().rev() {
            all_the_locals.extend(scope.clone());
        }
        all_the_locals
    }
}

fn os_module() -> Value {
    let mut m = LinkedHashMap::default();
    m.insert("execute".into(), Value::Builtin(Builtin::Execute));
    m.insert("fork".into(), Value::Builtin(Builtin::Fork));
    Value::Table(Rc::new(RefCell::new(m)))
}

fn io_module() -> Value {
    let mut m = LinkedHashMap::default();
    m.insert("open".into(), Value::Builtin(Builtin::FileOpen));
    m.insert("bind".into(), Value::Builtin(Builtin::Bind));
    Value::Table(Rc::new(RefCell::new(m)))
}

fn string_module() -> Value {
    let mut m = LinkedHashMap::default();
    m.insert("gmatch".into(), Value::Builtin(Builtin::StringGmatch));
    m.insert("len".into(), Value::Builtin(Builtin::StringLen));
    Value::Table(Rc::new(RefCell::new(m)))
}

fn table_module() -> Value {
    let mut m = LinkedHashMap::default();
    m.insert("pack".into(), Value::Builtin(Builtin::TablePack));
    m.insert("unpack".into(), Value::Builtin(Builtin::TableUnpack));
    Value::Table(Rc::new(RefCell::new(m)))
}

fn default_globals() -> HashMap<String, Rc<RefCell<Value>>> {
    let mut globals: HashMap<String, Rc<RefCell<Value>>> = Default::default();
    globals.insert(
        "print".to_string(),
        Rc::new(RefCell::new(Value::Builtin(Builtin::Print))),
    );
    globals.insert("os".to_string(), Rc::new(RefCell::new(os_module())));
    globals.insert("io".to_string(), Rc::new(RefCell::new(io_module())));
    globals.insert("string".to_string(), Rc::new(RefCell::new(string_module())));
    globals.insert("table".to_string(), Rc::new(RefCell::new(table_module())));
    globals.insert(
        "next".to_string(),
        Rc::new(RefCell::new(Value::Builtin(Builtin::Next))),
    );
    globals
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let usage = DropGuard::new((), |()| {
        println!("usage:");
        println!("  lobster-lua run <filename>");
        println!("  lobster-lua check <filename>");
    });
    if args.len() < 2 {
        return;
    }

    let source_file;
    let run;
    match args[1].as_str() {
        "run" => {
            if args.len() != 3 {
                println!("need a file name");
                return;
            }
            source_file = &args[2];
            run = true;
        }
        "check" => {
            if args.len() != 3 {
                println!("need a file name");
                return;
            }
            source_file = &args[2];
            run = false;
        }
        "repl" => {
            DropGuard::dismiss(usage);
            repl();
            return;
        }
        cmd => {
            println!("unrecognized command {cmd:?}");
            return;
        }
    }
    DropGuard::dismiss(usage);

    let source = read_to_string(source_file).expect("todo");
    let ast = match LobsterParser::parse(source.clone()) {
        Ok(ast) => ast,
        Err(e) => {
            panic!("{}", e.render("sample.lua", &source));
        }
    };
    if !run {
        return;
    }

    let mut context = Context::new();
    run_block(&ast, &mut context).expect("TODO");
}

fn repl() {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();

    let mut context = Context::new();

    loop {
        write!(&mut stdout, "> ").expect("TODO");
        stdout.flush().expect("TODO");

        let mut source = String::new();
        stdin.read_line(&mut source).expect("TODO");

        let maybe_an_expr = LobsterParser::parse_expr_from_string(source.clone());

        if let Ok(expr) = maybe_an_expr {
            let res = eval(&expr, &mut context);
            println!("{res:?}");
            continue;
        }

        'multiline: loop {
            match LobsterParser::parse_maybe_incomplete(source.clone()) {
                Ok(parser::MaybeComplete::Complete(block)) => {
                    run_block(&block, &mut context).expect("TODO");
                    break 'multiline;
                }
                Ok(parser::MaybeComplete::Incomplete) => {
                    write!(&mut stdout, ">> ").expect("TODO");
                    stdout.flush().expect("TODO");

                    stdin.read_line(&mut source).expect("TODO");
                }
                Err(e) => {
                    eprintln!("{}", e.render("<stdin>", &source));
                    break 'multiline;
                },
            }
        }
    }
}

#[derive(Debug)]
enum Ret {
    Continue,
    Break,
    Return(Vec<Value>),
}

fn run_block(stmts: &[parser::Stmt], context: &mut Context) -> Result<(), Ret> {
    for stmt in stmts {
        // dbg!(stmt);
        match stmt {
            parser::Stmt::Assignment {
                lhs,
                rhs: value,
                local,
            } => {
                let results = eval_multi(value, context);
                for (lhs_entry, res) in lhs.iter().zip(results) {
                    match lhs_entry {
                        parser::LeftExpr::Var(variable) => {
                            if *local {
                                context.insert_local(variable.clone(), res);
                            } else {
                                context.insert(variable.clone(), res);
                            }
                        }
                        parser::LeftExpr::TableIndex { table, index } => {
                            let Value::Table(table) = eval(table, context) else {
                                panic!("Indexing into not a table");
                            };
                            let index = eval(index, context);
                            table.borrow_mut().insert(index, res);
                        }
                    }
                }
            }
            parser::Stmt::If { cond, then, r#else } => {
                // TODO: also accept '1'
                if eval(cond, context) == Value::Bool(true) {
                    run_block(then, context)?;
                } else {
                    run_block(r#else, context)?;
                }
            }
            parser::Stmt::While { cond, body } => {
                while eval(cond, context) == Value::Bool(true) {
                    match run_block(body, context) {
                        Ok(()) => {}
                        Err(Ret::Break) => break,
                        Err(Ret::Continue) => {}
                        x @ Err(Ret::Return(_)) => return x,
                    }
                }
            }
            parser::Stmt::For { names, expr, body } => {
                /*
                https://www.lua.org/pil/7.2.html
                do
                    local _f, _s, _var = explist
                    while true do
                        local var_1, ... , var_n = _f(_s, _var)
                        _var = var_1
                        if _var == nil then break end
                        block
                    end
                end
                */
                let xs = eval_multi(expr, context);
                let f = xs.first().expect("TODO");
                let s = xs.get(1).cloned().unwrap_or(Value::Nil);
                let mut var = xs.get(2).cloned().unwrap_or(Value::Nil);
                loop {
                    let vars = evaluate_function(context, vec![s.clone(), var], f.clone());
                    var = vars.first().cloned().unwrap_or(Value::Nil);
                    if var == Value::Nil {
                        break;
                    }

                    context.enter_scope();
                    for (name, var) in std::iter::zip(names, vars) {
                        context.insert_local(name.clone(), var);
                    }
                    run_block(body.as_ref(), context)?;
                    context.leave_scope();
                }
            }
            parser::Stmt::Break => return Err(Ret::Break),
            parser::Stmt::Continue => return Err(Ret::Continue),
            parser::Stmt::Return(exprs) => {
                let values: Vec<_> = exprs.iter().map(|expr| eval(expr, context)).collect();
                return Err(Ret::Return(values));
            }
            parser::Stmt::DoEnd { body } => run_block(body, context)?,
            parser::Stmt::Expr { expr } => {
                eval(expr, context); // should be a function call
            }
        }
    }
    Ok(())
}

fn eval(expr: &parser::Expr, context: &mut Context) -> Value {
    eval_multi(expr, context)
        .first()
        .cloned()
        .unwrap_or(Value::Nil)
}

fn eval_multi(expr: &parser::Expr, context: &mut Context) -> Vec<Value> {
    match expr {
        parser::Expr::Nil => vec![Value::Nil],
        parser::Expr::Numeral(i) => vec![Value::Number(*i)],
        parser::Expr::Fraction(f) => vec![Value::Fraction(*f)],
        parser::Expr::Boolean(b) => vec![Value::Bool(*b)],
        parser::Expr::String(s) => vec![Value::String(s.clone())],
        parser::Expr::BinOp { op, lhs, rhs } => {
            let lhs = eval(lhs, context);
            if let (parser::BinOp::And, Value::Bool(false)) = (op, &lhs) {
                return vec![Value::Bool(false)];
            }
            if let (parser::BinOp::Or, Value::Bool(true)) = (op, &lhs) {
                return vec![Value::Bool(true)];
            }
            let rhs = eval(rhs, context);
            let res = match op {
                parser::BinOp::Plus => lhs.add(rhs),
                parser::BinOp::Minus => lhs.sub(rhs),
                parser::BinOp::Mul => lhs.mul(rhs),
                parser::BinOp::Div => lhs.div(rhs),
                parser::BinOp::IDiv => lhs.div(rhs),
                parser::BinOp::Exp => lhs.exp(rhs),
                parser::BinOp::Mod => lhs.r#mod(rhs),
                parser::BinOp::And => lhs.and(rhs),
                parser::BinOp::Or => lhs.or(rhs),
                parser::BinOp::LShift => lhs.lshift(rhs),
                parser::BinOp::RShift => lhs.rshift(rhs),
                parser::BinOp::Gt => lhs.gt(rhs),
                parser::BinOp::Lt => lhs.lt(rhs),
                parser::BinOp::GEq => lhs.geq(rhs),
                parser::BinOp::LEq => lhs.leq(rhs),
                parser::BinOp::BitOr => lhs.bitor(rhs),
                parser::BinOp::BitAnd => lhs.bitand(rhs),
                parser::BinOp::BitXor => lhs.bitxor(rhs),
                parser::BinOp::Equals => Ok(Value::Bool(lhs.eq(&rhs))),
                parser::BinOp::NotEquals => Ok(Value::Bool(!lhs.eq(&rhs))),
                parser::BinOp::Concat => lhs.concat(rhs),
            }
            .expect("TODO");
            vec![res]
        }
        parser::Expr::Var(ident) => vec![
            context
                .get(ident)
                .unwrap_or_else(|| panic!("TODO, variable {ident:?} not found"))
                .clone(),
        ],
        parser::Expr::FunctionCall { callee, args } => {
            let function = eval(callee, context);

            // TODO skadhskdh: Refactor
            let evaluated_args: Vec<_> = if let Some((last, first)) = args.split_last() {
                let mut evaluated_args_inner: Vec<_> =
                    first.iter().map(|arg| eval(arg, context)).collect();
                evaluated_args_inner.append(&mut eval_multi(last, context));
                evaluated_args_inner
            } else {
                vec![]
            };

            evaluate_function(context, evaluated_args, function)
        }
        parser::Expr::MethodCall {
            callee,
            method_name,
            args,
        } => {
            let object = eval(callee, context);

            // TODO skadhskdh: Refactor
            let mut evaluated_args: Vec<_> = if let Some((last, first)) = args.split_last() {
                let mut evaluated_args_inner: Vec<_> =
                    first.iter().map(|arg| eval(arg, context)).collect();
                evaluated_args_inner.append(&mut eval_multi(last, context));
                evaluated_args_inner
            } else {
                vec![]
            };

            let function = object
                .get(&Value::String(method_name.clone()))
                .expect("todo");

            evaluated_args.insert(0, object);
            evaluate_function(context, evaluated_args, function)
        }
        parser::Expr::FunctionDef { arguments, body } => vec![Value::Closure {
            captures: context.dump_locals(),
            params: arguments.clone(),
            body: body.clone(),
        }],
        parser::Expr::Table { values } => {
            let mut map = LinkedHashMap::new();
            for (key, value) in values {
                map.insert(eval(key, context), eval(value, context));
            }
            vec![Value::Table(Rc::new(RefCell::new(map)))]
        }
        parser::Expr::TableIndex { table, index } => {
            let t = eval(table, context);
            match t {
                Value::Table(map) => vec![
                    map.borrow()
                        .get(&eval(index, context))
                        .cloned()
                        .unwrap_or(Value::Nil),
                ],
                _ => panic!("not a table"),
            }
        }
        parser::Expr::Length(expr) => {
            let res = eval(expr, context);
            if let Some(string) = res.try_as_str() {
                vec![Value::Number(
                    string
                        .len()
                        .try_into()
                        .expect("could not cast length to i64"),
                )]
            } else {
                let Some(table) = res.try_as_table() else {
                    panic!("this is neither a string nor a table. It is not any long");
                };
                vec![Value::Number(
                    table
                        .len()
                        .try_into()
                        .expect("could not cast length to i64"),
                )]
            }
        }
    }
}

fn evaluate_function(
    context: &mut Context,
    evaluated_args: Vec<Value>,
    function: Value,
) -> Vec<Value> {
    match function {
        Value::Closure {
            captures,
            params,
            body,
        } => {
            context.enter_scope_with_captures(captures.clone());
            assert_eq!(
                params.len(),
                evaluated_args.len(),
                "calling with wrong number of parameters"
            );
            for (param, arg) in params.iter().zip(evaluated_args) {
                context.insert_local(param.clone(), arg);
            }
            let return_val = run_block(&body.clone() /* TODO: get rid of clone */, context);
            context.leave_scope();
            match return_val {
                Ok(()) => vec![],
                Err(Ret::Return(x)) => x,
                Err(_) => panic!("break or continue outside of loop {return_val:?}"),
            }
        }
        Value::Builtin(Builtin::Print) => {
            let mut line = evaluated_args
                .iter()
                .map(|a| a.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            line.push('\n');

            write!(context.stdout, "{line}").expect("write failed!");
            vec![]
        }
        Value::Builtin(Builtin::Execute) => {
            assert_eq!(evaluated_args.len(), 1);
            let Value::String(command) = &evaluated_args[0] else {
                panic!("cannot run this shit");
            };
            cfg_select! {
                target_family = "unix" => {
                    std::process::Command::new("/bin/sh")
                        .arg("-c")
                        .arg(command)
                        .status()
                        .unwrap();
                }
                target_os = "windows" => {
                    std::process::Command::new("cmd.exe")
                        .arg(command)
                        .status()
                        .unwrap();
                }
            }
            vec![Value::Nil]
        }
        Value::Builtin(Builtin::FileOpen) => {
            assert_eq!(evaluated_args.len(), 2);
            let Value::String(filename) = &evaluated_args[0] else {
                panic!("this does not smell like a file");
            };
            let Value::String(mode) = &evaluated_args[1] else {
                panic!("mode should be string");
            };

            let file = match mode.as_str() {
                "r" => fs::File::open(filename),
                "w" => fs::File::create(filename),
                "a" => fs::OpenOptions::new().append(true).open(filename),
                _ => panic!("Not an option, bro"),
            };

            let file = Value::FsFile(Rc::new(RefCell::new(file.expect("I want to be a file"))));

            let h = Value::new_table();
            {
                let mut t = h.try_as_table().unwrap();
                t.set_elem("file", file);
                t.set_elem("read", Value::Builtin(Builtin::FileRead));
                t.set_elem("write", Value::Builtin(Builtin::FileWrite));
            }
            vec![h]
        }
        Value::Builtin(Builtin::FileWrite) => {
            assert_eq!(evaluated_args.len(), 2);
            let Value::Table(_file_handle) = &evaluated_args[0] else {
                panic!("TODO: expected a file table thingy");
            };
            let _write = evaluated_args[1]
                .try_as_str()
                .expect("Provide a String to write!");
            todo!("Writing not yet supported")
        }
        Value::Builtin(Builtin::FileRead) => {
            assert_eq!(evaluated_args.len(), 2);
            let h = &evaluated_args[0];
            let t = h
                .try_as_table()
                .expect("TODO: expected a file table thingy");

            let Value::Number(len) = &evaluated_args[1] else {
                panic!("TODO: not a number");
            };
            let len: usize = (*len).try_into().expect("they didn't let me use as(s)");

            let fs_file = t.get_elem("file").expect("TODO");
            let Value::FsFile(file_handle) = fs_file else {
                panic!("impossible! :o");
            };

            let mut file_handle = file_handle.borrow_mut();

            let mut buf = vec![0u8; len];
            let bytes_read = file_handle.read(&mut buf[0..len]).expect("no read no good");

            let data_as_string = String::from_utf8_lossy(&buf[0..bytes_read]).to_string();
            vec![Value::String(data_as_string)]
        }
        Value::Builtin(Builtin::Fork) => {
            unsafe extern "C" {
                unsafe fn fork() -> isize;
            }
            let r = unsafe { fork() };
            vec![Value::Number(r.try_into().expect("TODO"))]
        }
        Value::Builtin(Builtin::Bind) => {
            assert_eq!(evaluated_args.len(), 1);
            let address = &evaluated_args[0]
                .try_as_str()
                .expect("this does not smell like a address");

            let listener = std::net::TcpListener::bind(address).expect("TODO");

            let file = Value::TcpListener(Rc::new(RefCell::new(listener)));

            let h = Value::new_table();
            {
                let mut t = h.try_as_table().unwrap();
                t.set_elem("listener", file);
                t.set_elem("accept", Value::Builtin(Builtin::Accept));
            }
            vec![h]
        }
        Value::Builtin(Builtin::Accept) => {
            assert_eq!(evaluated_args.len(), 1);
            let h = &evaluated_args[0];
            let t = h
                .try_as_table()
                .expect("TODO: expected a file table thingy");
            let listener = t.get_elem("listener").expect("TODO");
            let Value::TcpListener(listener) = listener else {
                panic!("impossible! :o");
            };
            let listener = listener.borrow_mut();
            let (stream, _address) = listener.accept().expect("todont");

            let h = Value::new_table();
            {
                let mut t = h.try_as_table().unwrap();
                t.set_elem("stream", Value::TcpStream(Rc::new(RefCell::new(stream))));
                t.set_elem("read", Value::Builtin(Builtin::TcpStreamRead));
                t.set_elem("write", Value::Builtin(Builtin::TcpStreamWrite));
                t.set_elem("close", Value::Builtin(Builtin::TcpStreamClose));
            }
            vec![h]
        }
        Value::Builtin(Builtin::TcpStreamWrite) => {
            assert_eq!(evaluated_args.len(), 2);
            let h = &evaluated_args[0];
            let t = h
                .try_as_table()
                .expect("TODO: expected a file table thingy");

            let Value::String(buf) = &evaluated_args[1] else {
                panic!("TODO: not a number");
            };
            let buf = buf.as_bytes();

            let stream = t.get_elem("stream").expect("TODO");
            let Value::TcpStream(stream) = stream else {
                panic!("impossible! :o");
            };

            let mut stream = stream.borrow_mut();
            let written = stream.write(buf).expect("bingle my bongle");
            vec![Value::Number(written as i64)]
        }
        Value::Builtin(Builtin::TcpStreamRead) => {
            assert_eq!(evaluated_args.len(), 2);
            let h = &evaluated_args[0];
            let t = h
                .try_as_table()
                .expect("TODO: expected a file table thingy");

            let Value::Number(len) = &evaluated_args[1] else {
                panic!("TODO: not a number");
            };
            let len: usize = (*len).try_into().expect("they didn't let me use as(s)");

            let stream = t.get_elem("stream").expect("TODO");
            let Value::TcpStream(stream) = stream else {
                panic!("impossible! :o");
            };

            let mut stream = stream.borrow_mut();

            let mut buf = vec![0u8; len];
            let bytes_read = stream.read(&mut buf[0..len]).expect("no read no good");

            let data_as_string = String::from_utf8_lossy(&buf[0..bytes_read]).to_string();
            vec![Value::String(data_as_string)]
        }
        Value::Builtin(Builtin::TcpStreamClose) => {
            assert_eq!(evaluated_args.len(), 1);
            let h = &evaluated_args[0];
            let mut t = h
                .try_as_table()
                .expect("TODO: expected a file table thingy");

            // DROP IT!
            t.set_elem("stream", Value::Nil);
            vec![]
        }
        Value::Builtin(Builtin::StringGmatch) => {
            assert_eq!(evaluated_args.len(), 2);
            let haystack = evaluated_args[0].try_as_str().expect("bingle");
            let pattern = evaluated_args[1].try_as_str().expect("bingle");

            // We only implement splitting by space for the purposes of
            // implementing string.split in terms of string.gsub (attempting to
            // be Like A Real Lua).
            let Some(rest) = pattern.strip_prefix("([^") else {
                panic!("you wish");
            };
            let Some(rest) = rest.strip_suffix("])") else {
                panic!("you wish");
            };
            assert_eq!(rest.len(), 1);

            let m = Value::new_table();
            {
                let mut table = m.try_as_table().unwrap();
                for (i, v) in haystack.split(rest).enumerate() {
                    table.set(Value::Number(i as i64), Value::String(v.into()));
                }
            }
            vec![m]
        }
        Value::Builtin(Builtin::StringLen) => {
            assert_eq!(evaluated_args.len(), 1);
            let haystack = evaluated_args[0].try_as_str().expect("bingle");
            vec![Value::Number(haystack.len() as i64)]
        }
        Value::Builtin(Builtin::TablePack) => {
            let table = Value::new_table();
            {
                let mut table_mut = table.try_as_table().unwrap();
                for (i, v) in evaluated_args.iter().enumerate() {
                    table_mut.set(Value::Number(i64::try_from(i).unwrap()), v.clone());
                }
                table_mut.set(
                    Value::String("n".to_string()),
                    Value::Number(i64::try_from(evaluated_args.len()).unwrap()),
                );
            }
            vec![table]
        }
        Value::Builtin(Builtin::TableUnpack) => {
            assert_eq!(evaluated_args.len(), 1);
            let h = &evaluated_args[0];
            let t = h
                .try_as_table()
                .expect("TODO: expected a file table thingy");
            let mut vals = vec![];
            let mut i = 0;
            while let Some(v) = t.get(&Value::Number(i)) {
                vals.push(v);
                i += 1;
            }
            vals
        }
        Value::Builtin(Builtin::Next) => {
            assert_eq!(evaluated_args.len(), 2);
            let h = &evaluated_args[0];
            let t = h
                .try_as_table()
                .expect("TODO: expected a table table thingy");
            let idx = &evaluated_args[1];
            let idx = match idx {
                Value::Nil => None,
                i => Some(i.clone()),
            };
            if let Some((k, v)) = t.next(idx) {
                vec![k, v]
            } else {
                vec![Value::Nil]
            }
        }
        x => panic!("{x:?} is not callable"),
    }
}
