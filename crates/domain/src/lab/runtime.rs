//! The same bounded interpreter runs in the designer and the authoritative
//! reducer. Programs are trees, not jumps or callbacks into a host.
use super::Interface;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
mod templates;
pub use templates::{Template, standard_flows};

type Result<T> = std::result::Result<T, &'static str>;
pub type Fields = BTreeMap<String, Value>;
pub const MAX_STATE: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Text,
    Number,
    Flag,
    Document,
    Parent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Value {
    Text(String),
    Number(i64),
    Flag(bool),
    Document(String),
    Parent(u64),
}

impl Value {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Text(_) => Kind::Text,
            Self::Number(_) => Kind::Number,
            Self::Flag(_) => Kind::Flag,
            Self::Document(_) => Kind::Document,
            Self::Parent(_) => Kind::Parent,
        }
    }
    pub fn check(&self) -> Result<()> {
        match self {
            Self::Text(s) if s.len() > 512 || s.chars().any(char::is_control) => {
                Err("Text must fit 512 bytes without control characters")
            }
            Self::Document(s) => crate::blog::Document::decode(s).map(|_| ()),
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Expr {
    Input(String),
    Current(String),
    Literal(Value),
    Add(Box<Expr>, Box<Expr>),
    Equal(Box<Expr>, Box<Expr>),
    Less(Box<Expr>, Box<Expr>),
    Not(Box<Expr>),
    And(Box<Expr>, Box<Expr>),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Step {
    Set(String, Expr),
    If {
        test: Expr,
        yes: Vec<Step>,
        no: Vec<Step>,
    },
    Reject(String),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    Create,
    Update,
    Delete,
    Release,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flow {
    pub name: String,
    pub event: Event,
    pub admin: bool,
    pub steps: Vec<Step>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Module {
    pub version: u16,
    pub key: String,
    pub screen: u16,
    pub title: String,
    pub defaults: Fields,
    pub flows: Vec<Flow>,
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 64 && !name.chars().any(char::is_control)
}
fn budget(depth: usize, left: &mut usize) -> Result<()> {
    if depth > 12 || *left == 0 {
        return Err("Workflow exceeds the depth or instruction limit");
    }
    *left -= 1;
    Ok(())
}

impl Expr {
    pub fn kind(&self, fields: &Fields) -> Result<Kind> {
        self.infer(fields, 0, &mut 256)
    }
    fn infer(&self, fields: &Fields, depth: usize, left: &mut usize) -> Result<Kind> {
        budget(depth, left)?;
        use Expr::*;
        let mut child = |x: &Expr| x.infer(fields, depth + 1, left);
        match self {
            Input(k) | Current(k) => fields
                .get(k)
                .map(Value::kind)
                .ok_or("Unknown workflow field"),
            Literal(v) => {
                v.check()?;
                Ok(v.kind())
            }
            Add(a, b) | Less(a, b) if child(a)? == Kind::Number && child(b)? == Kind::Number => {
                Ok(if matches!(self, Add(..)) {
                    Kind::Number
                } else {
                    Kind::Flag
                })
            }
            Equal(a, b) if child(a)? == child(b)? => Ok(Kind::Flag),
            Not(a) if child(a)? == Kind::Flag => Ok(Kind::Flag),
            And(a, b) if child(a)? == Kind::Flag && child(b)? == Kind::Flag => Ok(Kind::Flag),
            _ => Err("Expression type mismatch"),
        }
    }
    fn eval(&self, row: &Fields, input: &Fields) -> Result<Value> {
        use Expr::*;
        let eval = |x: &Expr| x.eval(row, input);
        let number = |x: &Expr| match eval(x)? {
            Value::Number(n) => Ok(n),
            _ => Err("Expected a number"),
        };
        let flag = |x: &Expr| match eval(x)? {
            Value::Flag(v) => Ok(v),
            _ => Err("Expected a flag"),
        };
        Ok(match self {
            Input(k) => input.get(k).ok_or("Missing input")?.clone(),
            Current(k) => row.get(k).ok_or("Missing field")?.clone(),
            Literal(v) => v.clone(),
            Add(a, b) => Value::Number(
                number(a)?
                    .checked_add(number(b)?)
                    .ok_or("Number overflow")?,
            ),
            Equal(a, b) => Value::Flag(eval(a)? == eval(b)?),
            Less(a, b) => Value::Flag(number(a)? < number(b)?),
            Not(a) => Value::Flag(!flag(a)?),
            And(a, b) => Value::Flag(flag(a)? && flag(b)?),
        })
    }
}

fn check_steps(steps: &[Step], fields: &Fields, depth: usize, left: &mut usize) -> Result<()> {
    for step in steps {
        budget(depth, left)?;
        match step {
            Step::Set(k, x) => {
                if Some(x.infer(fields, depth + 1, left)?) != fields.get(k).map(Value::kind) {
                    return Err("Assignment type mismatch");
                }
            }
            Step::If { test, yes, no } => {
                if test.infer(fields, depth + 1, left)? != Kind::Flag {
                    return Err("Branch requires a flag");
                }
                check_steps(yes, fields, depth + 1, left)?;
                check_steps(no, fields, depth + 1, left)?;
            }
            Step::Reject(code) if !valid_name(code) => return Err("Invalid rejection code"),
            Step::Reject(_) => {}
        }
    }
    Ok(())
}

pub fn validate(modules: &[Module], layout: &Interface) -> Result<()> {
    if modules.len() > 8 {
        return Err("At most eight modules per project");
    }
    let mut keys = BTreeSet::new();
    for m in modules {
        if !keys.insert(&m.key) || layout.screen(m.screen).is_none() {
            return Err("Duplicate module or missing destination screen");
        }
        m.validate()?;
    }
    Ok(())
}
impl Module {
    pub fn validate(&self) -> Result<()> {
        if self.version != 1
            || self.key.is_empty()
            || self.key.len() > 40
            || !self
                .key
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || !valid_name(&self.title)
        {
            return Err("Invalid module identity or version");
        }
        if self.defaults.is_empty()
            || self.defaults.len() > 12
            || self.flows.is_empty()
            || self.flows.len() > 12
        {
            return Err("A module needs 1–12 fields and workflows");
        }
        if !self.flows.iter().any(|f| f.event == Event::Create) {
            return Err("A module needs a creation workflow");
        }
        for (key, value) in &self.defaults {
            if matches!(value,Value::Parent(id) if *id!=0) {
                return Err("Relationship defaults must be unlinked");
            }
            if !valid_name(key) {
                return Err("Invalid field name");
            }
            value.check()?;
        }
        let mut names = BTreeSet::new();
        let mut left = 256;
        for flow in &self.flows {
            if flow.event == Event::Release && !flow.admin {
                return Err("Releasing a record requires administrator approval");
            }
            if !valid_name(&flow.name) || !names.insert(&flow.name) {
                return Err("Invalid or duplicate workflow name");
            }
            check_steps(&flow.steps, &self.defaults, 0, &mut left)?;
        }
        Ok(())
    }
    pub fn schema(&self) -> BTreeMap<String, Kind> {
        self.defaults
            .iter()
            .map(|(k, v)| (k.clone(), v.kind()))
            .collect()
    }
    pub fn schema_id(&self) -> String {
        serde_json::to_string(&(self.version, self.schema()))
            .expect("Schema contains only names and types")
    }
    pub fn verify(&self) -> Result<()> {
        self.validate()?;
        if self
            .flows
            .iter()
            .any(|f| matches!(f.event, Event::Create | Event::Update) && f.steps.is_empty())
        {
            return Err("Complete empty create or update workflows before publishing");
        }
        Ok(())
    }
    pub fn decode(s: &str) -> Result<Self> {
        if s.len() > super::MAX_REVISION_BYTES {
            return Err("Module too large");
        }
        let module: Self = serde_json::from_str(s).map_err(|_| "Invalid module JSON")?;
        module.validate()?;
        Ok(module)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub module: String,
    pub flow: String,
    pub record: u64,
    pub expected: u64,
    pub input: Fields,
}
impl Call {
    pub fn encode(&self) -> Result<String> {
        let body = serde_json::to_string(self).map_err(|_| "Cannot encode workflow input")?;
        if body.len() > MAX_STATE {
            return Err("Input too large");
        }
        Ok(body)
    }
    pub fn decode(s: &str) -> Result<Self> {
        if s.len() > MAX_STATE {
            return Err("Input too large");
        }
        serde_json::from_str(s).map_err(|_| "Invalid workflow request")
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub revision: u64,
    pub rows: BTreeMap<u64, Fields>,
    /// Approved operator-facing copies. Editing a working row never changes one.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub releases: BTreeMap<u64, (u64, Fields)>,
    pub trace: Vec<Trace>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trace {
    pub revision: u64,
    pub flow: String,
    pub record: u64,
    pub branches: Vec<bool>,
}

/// Keep the changing module revision out of stable records. The view engine
/// compares complete rows, so tagging each record with it defeats delta delivery.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Part {
    Revision(u64),
    Row(u64, Fields),
    Release(u64, u64, Fields),
    Transition(Trace),
}

impl Part {
    pub fn encode(&self) -> String {
        serde_json::to_string(self).expect("typed module parts have string keys")
    }

    pub fn decode(body: &str) -> Result<Self> {
        if body.len() > MAX_STATE + 128 {
            return Err("Module part too large");
        }
        serde_json::from_str(body).map_err(|_| "Invalid module part")
    }

    pub fn apply(self, state: &mut State, insert: bool) {
        match self {
            Self::Revision(revision) => state.revision = if insert { revision } else { 0 },
            Self::Row(id, fields) => {
                if insert {
                    state.rows.insert(id, fields);
                } else {
                    state.rows.remove(&id);
                }
            }
            Self::Release(id, revision, fields) => {
                if insert {
                    state.releases.insert(id, (revision, fields));
                } else {
                    state.releases.remove(&id);
                }
            }
            Self::Transition(trace) => {
                state.trace.retain(|t| t.revision != trace.revision);
                if insert {
                    state.trace.push(trace);
                    state.trace.sort_by_key(|t| t.revision);
                }
            }
        }
    }
}

impl State {
    pub fn into_parts(self) -> impl Iterator<Item = Part> {
        std::iter::once(Part::Revision(self.revision))
            .chain(
                self.rows
                    .into_iter()
                    .map(|(id, fields)| Part::Row(id, fields)),
            )
            .chain(
                self.releases
                    .into_iter()
                    .map(|(id, (r, f))| Part::Release(id, r, f)),
            )
            .chain(self.trace.into_iter().map(Part::Transition))
    }
}
fn execute(
    steps: &[Step],
    row: &mut Fields,
    input: &Fields,
    branches: &mut Vec<bool>,
    observe: &mut impl FnMut(&Step, &Value),
) -> std::result::Result<(), String> {
    for s in steps {
        match s {
            Step::Set(k, x) => {
                let value = x.eval(row, input)?;
                observe(s, &value);
                row.insert(k.clone(), value);
            }
            Step::If { test, yes, no } => {
                let pass = test.eval(row, input)? == Value::Flag(true);
                branches.push(pass);
                observe(s, &Value::Flag(pass));
                execute(if pass { yes } else { no }, row, input, branches, observe)?;
            }
            Step::Reject(code) => return Err(format!("Workflow refused: {code}")),
        }
    }
    Ok(())
}
impl State {
    /// Extend old rows with declared defaults. Never coerce, drop or rename
    /// stored fields. A rollback that would discard a column must fail too.
    pub fn migrate(&self, module: &Module) -> Result<Self> {
        let mut next = self.clone();
        let mut changed = false;
        for row in next.rows.values_mut() {
            for (key, value) in row.iter() {
                if module.defaults.get(key).map(Value::kind) != Some(value.kind()) {
                    return Err(
                        "Incompatible fields: use a new module key for destructive changes",
                    );
                }
            }
            for (key, value) in &module.defaults {
                if !row.contains_key(key) {
                    row.insert(key.clone(), value.clone());
                    changed = true;
                }
            }
        }
        if changed {
            next.revision = next
                .revision
                .checked_add(1)
                .ok_or("Module revision exhausted")?;
            next.encode()?;
        }
        Ok(next)
    }
    pub fn decode(body: &str) -> Result<Self> {
        if body.len() > MAX_STATE {
            return Err("Module state too large");
        }
        serde_json::from_str(body).map_err(|_| "Invalid module state")
    }
    pub fn encode(&self) -> Result<String> {
        let body = serde_json::to_string(self).map_err(|_| "Cannot encode module state")?;
        if body.len() > MAX_STATE {
            return Err("Module state exceeds 256 KiB");
        }
        Ok(body)
    }
    /// A complete suffix of the authoritative trace proves that a record has
    /// not changed since the form was opened. Never infer safety across a
    /// migration gap, an evicted transition or a relationship dependency.
    pub fn unchanged_since(&self, module: &Module, record: u64, base: u64) -> bool {
        if self.revision == base {
            return true;
        }
        if record == 0
            || base < record
            || base > self.revision
            || !self.rows.contains_key(&record)
            || module
                .defaults
                .values()
                .any(|v| matches!(v, Value::Parent(_)))
        {
            return false;
        }
        let mut revision = self.revision;
        for t in self.trace.iter().rev() {
            if t.revision != revision || t.record == record {
                return false;
            }
            revision -= 1;
            if revision == base {
                return true;
            }
        }
        false
    }

    /// Inputs are never merged implicitly. Only Set instructions write a field.
    pub fn apply(
        &self,
        module: &Module,
        call: &Call,
        admin: bool,
    ) -> std::result::Result<Self, String> {
        self.inspect_call(module, call, admin, |_, _| {})
    }

    /// Observe tentative assignments and branch decisions. The caller must
    /// discard the entire proposed state on error, even after observed steps.
    pub fn inspect_call(
        &self,
        module: &Module,
        call: &Call,
        admin: bool,
        mut observe: impl FnMut(&Step, &Value),
    ) -> std::result::Result<Self, String> {
        module.verify()?;
        if call.module != module.key || !self.unchanged_since(module, call.record, call.expected) {
            return Err("Stale module revision; reload the record".into());
        }
        let flow = module
            .flows
            .iter()
            .find(|f| f.name == call.flow)
            .ok_or("Unknown workflow")?;
        if flow.event != Event::Update && self.revision != call.expected {
            return Err("Stale module revision; reload the record".into());
        }
        if flow.admin && !admin {
            return Err("Administrator required".into());
        }
        for (k, v) in &call.input {
            if module.defaults.get(k).map(Value::kind) != Some(v.kind()) {
                return Err("Invalid input type".into());
            }
            v.check()?;
        }
        let mut next = self.clone();
        next.revision = self
            .revision
            .checked_add(1)
            .ok_or("Module revision exhausted")?;
        let (id, mut row) = match flow.event {
            Event::Create if call.record == 0 && self.rows.len() < 256 => {
                (next.revision, module.defaults.clone())
            }
            Event::Create => return Err("Invalid create target or record limit reached".into()),
            _ => (
                call.record,
                self.rows
                    .get(&call.record)
                    .ok_or("Record not found")?
                    .clone(),
            ),
        };
        let mut branches = vec![];
        if flow.event == Event::Release && row != call.input {
            return Err("Save and review the current record before releasing".into());
        }
        execute(
            &flow.steps,
            &mut row,
            &call.input,
            &mut branches,
            &mut observe,
        )?;
        if flow.event == Event::Delete {
            next.rows.remove(&id);
            next.releases.remove(&id);
        } else {
            if flow.event == Event::Release {
                next.releases.insert(id, (next.revision, row.clone()));
            }
            next.rows.insert(id, row);
        }
        // Parent links form a DAG, even when a module has several reference fields.
        let mut resolved = BTreeSet::new();
        while resolved.len() < next.rows.len() {
            let before = resolved.len();
            for (&id, row) in &next.rows {
                if row
                    .values()
                    .all(|v| !matches!(v,Value::Parent(p) if *p!=0&&!resolved.contains(p)))
                {
                    resolved.insert(id);
                }
            }
            if resolved.len() == before {
                return Err("Missing parent, dependent records or relationship cycle".into());
            }
        }
        if next.trace.len() >= 32 {
            next.trace.remove(0);
        }
        next.trace.push(Trace {
            revision: next.revision,
            record: id,
            flow: flow.name.clone(),
            branches,
        });
        next.encode()?;
        Ok(next)
    }
}
