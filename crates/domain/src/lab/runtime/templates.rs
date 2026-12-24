use super::*;
use crate::lab::{Component, Layout, Node, Section, Theme, blank_workspace};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Template {
    Tasks,
    Inventory,
    Knowledge,
    Projects,
    Horizon,
    Workbench,
}

pub fn standard_flows(fields: &Fields) -> Vec<Flow> {
    let save = fields
        .keys()
        .map(|k| Step::Set(k.clone(), Expr::Input(k.clone())))
        .collect::<Vec<_>>();
    vec![
        Flow {
            name: "Create".into(),
            event: Event::Create,
            admin: false,
            steps: save.clone(),
        },
        Flow {
            name: "Save".into(),
            event: Event::Update,
            admin: false,
            steps: save,
        },
        Flow {
            name: "Delete".into(),
            event: Event::Delete,
            admin: true,
            steps: vec![],
        },
    ]
}

impl Template {
    pub const ALL: [Self; 6] = [
        Self::Tasks,
        Self::Inventory,
        Self::Knowledge,
        Self::Projects,
        Self::Horizon,
        Self::Workbench,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Tasks => "Task manager",
            Self::Inventory => "Inventory",
            Self::Knowledge => "Knowledge base",
            Self::Projects => "Project board",
            Self::Horizon => "Horizon 2 · Operations",
            Self::Workbench => "Workbench · Design review",
        }
    }
    pub fn layout(self) -> Interface {
        let mut layout = blank_workspace();
        layout.chrome.screen_tabs = true;
        layout.theme = if self == Self::Knowledge {
            Theme::Paper
        } else {
            Theme::Operations
        };
        let screen = &mut layout.screens[0];
        screen.title = self.name().into();
        let label = match self {
            Self::Tasks => "Capture tasks and track completion.",
            Self::Inventory => "Issue one unit at a time. Stock cannot be negative.",
            Self::Knowledge => {
                "Save working articles, then release a reviewed copy for the operator team."
            }
            Self::Projects => "Link work to parent records by ID. Zero means no parent.",
            Self::Horizon => "Mission control · readiness, equipment and field notes.",
            Self::Workbench => {
                "Arrange the tools, then apply the arrangement to Design in Settings."
            }
        };
        screen.sections.push(Section {
            id: 1,
            layout: Layout::Stack,
            nodes: vec![Node {
                id: 1,
                component: Component::Text {
                    label: label.into(),
                },
            }],
        });
        layout
    }
    pub fn module(self, screen: u16) -> Module {
        use Expr::*;
        use Step::*;
        let mut fields = Fields::from([("Name".into(), Value::Text(String::new()))]);
        let key = match self {
            Self::Inventory => {
                fields.insert("Stock".into(), Value::Number(0));
                "inventory"
            }
            Self::Knowledge => {
                fields.insert(
                    "Article".into(),
                    Value::Document(crate::blog::Document::default().encode().unwrap()),
                );
                "knowledge"
            }
            _ => {
                fields.insert("Done".into(), Value::Flag(false));
                fields.insert("Owner".into(), Value::Text(String::new()));
                if self == Self::Projects {
                    fields.insert("Parent".into(), Value::Parent(0));
                }
                match self {
                    Self::Tasks => "tasks",
                    Self::Projects => "projects",
                    Self::Workbench => "reviews",
                    _ => "missions",
                }
            }
        };
        let mut flows = standard_flows(&fields);
        for flow in &mut flows[..2] {
            flow.steps.push(If {
                test: Equal(
                    Box::new(Current("Name".into())),
                    Box::new(Literal(Value::Text(String::new()))),
                ),
                yes: vec![Reject("Name required".into())],
                no: vec![],
            });
        }
        if self == Self::Inventory {
            let stock = || Box::new(Current("Stock".into()));
            let number = |v| Box::new(Literal(Value::Number(v)));
            for flow in &mut flows[..2] {
                flow.admin = true;
                flow.steps.push(If {
                    test: Less(stock(), number(0)),
                    yes: vec![Reject("Negative stock".into())],
                    no: vec![],
                });
            }
            flows.push(Flow {
                name: "Issue unit".into(),
                event: Event::Update,
                admin: false,
                steps: vec![If {
                    test: Less(number(0), stock()),
                    yes: vec![Set("Stock".into(), Add(stock(), number(-1)))],
                    no: vec![Reject("Out of stock".into())],
                }],
            });
        } else if self == Self::Knowledge {
            flows.push(Flow {
                name: "Release to team".into(),
                event: Event::Release,
                admin: true,
                steps: vec![],
            });
        } else if fields.contains_key("Done") {
            flows.push(Flow {
                name: "Toggle completion".into(),
                event: Event::Update,
                admin: false,
                steps: vec![Set("Done".into(), Not(Box::new(Current("Done".into()))))],
            });
        }
        Module {
            version: 1,
            key: key.into(),
            screen,
            title: self.name().into(),
            defaults: fields,
            flows,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unrelated_changes_require_complete_history_and_no_parent_links() {
        let mut module = Template::Inventory.module(1);
        let mut state = State::default();
        for expected in 0..34 {
            let mut call = create(&module);
            call.expected = expected;
            state = state.apply(&module, &call, true).unwrap();
        }
        assert!(state.unchanged_since(&module, 1, 2));
        assert!(!state.unchanged_since(&module, 1, 1));
        assert!(!state.unchanged_since(&module, 34, 33));
        assert!(!state.unchanged_since(&module, 1, 35));
        module.defaults.insert("Parent".into(), Value::Parent(0));
        assert!(!state.unchanged_since(&module, 1, 33));
        module.defaults.remove("Parent");
        state.revision += 1;
        assert!(!state.unchanged_since(&module, 1, 34));
    }
    fn create(m: &Module) -> Call {
        let mut input = m.defaults.clone();
        input.insert("Name".into(), Value::Text("First".into()));
        Call {
            module: m.key.clone(),
            flow: "Create".into(),
            record: 0,
            expected: 0,
            input,
        }
    }
    #[test]
    fn editing_a_document_does_not_replace_the_approved_revision() {
        let m = Template::Knowledge.module(1);
        let mut call = create(&m);
        let draft = State::default().apply(&m, &call, false).unwrap();
        call.record = 1;
        call.expected = 1;
        call.flow = "Release to team".into();
        assert!(draft.apply(&m, &call, false).is_err());
        let released = draft.apply(&m, &call, true).unwrap();
        call.flow = "Save".into();
        call.expected = 2;
        call.input
            .insert("Name".into(), Value::Text("Changed".into()));
        let edited = released.apply(&m, &call, false).unwrap();
        assert_eq!(edited.releases[&1], (2, draft.rows[&1].clone()));
        assert_ne!(edited.rows[&1], edited.releases[&1].1);
    }
    #[test]
    fn every_template_is_executable_and_round_trips() {
        for t in Template::ALL {
            let layout = t.layout();
            let m = t.module(layout.home);
            validate(std::slice::from_ref(&m), &layout).unwrap();
            assert_eq!(
                Module::decode(&serde_json::to_string(&m).unwrap()).unwrap(),
                m
            );
            let call = create(&m);
            let state = State::default().apply(&m, &call, true).unwrap();
            assert_eq!(state.rows[&1]["Name"], Value::Text("First".into()));
            assert!(state.apply(&m, &call, true).is_err());
            let delete = Call {
                flow: "Delete".into(),
                record: 1,
                expected: 1,
                ..call
            };
            assert!(state.apply(&m, &delete, false).is_err());
            assert!(state.apply(&m, &delete, true).unwrap().rows.is_empty());
        }
    }
    #[test]
    fn invalid_branch_and_overdraw_fail_without_mutation() {
        let mut m = Template::Inventory.module(1);
        let mut call = create(&m);
        call.input.insert("Stock".into(), Value::Number(1));
        let initial = State::default().apply(&m, &call, true).unwrap();
        let mut issue = Call {
            flow: "Issue unit".into(),
            record: 1,
            expected: 1,
            ..call
        };
        let empty = initial.apply(&m, &issue, false).unwrap();
        issue.expected = 2;
        assert!(empty.apply(&m, &issue, false).is_err());
        assert_eq!(empty.rows[&1]["Stock"], Value::Number(0));
        assert_eq!(empty.trace[1].branches, [true]);
        m.flows[0]
            .steps
            .push(Step::Set("Stock".into(), Expr::Current("Name".into())));
        assert!(m.validate().is_err());
    }
    #[test]
    fn workflow_budgets_reject_deep_and_wide_programs() {
        let mut m = Template::Tasks.module(1);
        let mut expr = Expr::Current("Done".into());
        for _ in 0..12 {
            expr = Expr::Not(Box::new(expr));
        }
        // Expression depth is measured from the containing statement.
        assert_eq!(expr.kind(&m.defaults), Ok(Kind::Flag));
        m.flows[0].steps = vec![Step::Set("Done".into(), expr)];
        assert_eq!(
            m.verify(),
            Err("Workflow exceeds the depth or instruction limit")
        );
        m.flows[0].steps = vec![Step::Reject("Stop".into()); 257];
        assert_eq!(
            m.verify(),
            Err("Workflow exceeds the depth or instruction limit")
        );
    }

    #[test]
    fn failed_step_after_assignment_leaves_state_and_trace_unchanged() {
        let mut m = Template::Inventory.module(1);
        let mut call = create(&m);
        call.input.insert("Stock".into(), Value::Number(i64::MAX));
        let state = State::default().apply(&m, &call, true).unwrap();
        let before = state.encode().unwrap();
        let save = m.flows.iter_mut().find(|f| f.name == "Save").unwrap();
        save.steps.push(Step::Set(
            "Stock".into(),
            Expr::Add(
                Box::new(Expr::Current("Stock".into())),
                Box::new(Expr::Literal(Value::Number(1))),
            ),
        ));
        call.record = 1;
        call.expected = 1;
        call.flow = "Save".into();
        call.input
            .insert("Name".into(), Value::Text("Changed".into()));
        assert_eq!(state.apply(&m, &call, true), Err("Number overflow".into()));
        assert_eq!(state.encode().unwrap(), before);
    }

    #[test]
    fn byte_limit_can_precede_record_limit() {
        let mut m = Template::Tasks.module(1);
        m.defaults
            .insert("Detail".into(), Value::Text("x".repeat(512)));
        m.flows = standard_flows(&m.defaults);
        let mut call = create(&m);
        call.input
            .insert("Name".into(), Value::Text("y".repeat(512)));
        let mut state = State::default();
        for expected in 0..256 {
            call.expected = expected;
            match state.apply(&m, &call, false) {
                Ok(next) => state = next,
                Err(reason) => {
                    assert_eq!(reason, "Module state exceeds 256 KiB");
                    assert_eq!(state.revision, expected);
                    assert_eq!(state.rows.len() as u64, expected);
                    assert!(state.encode().unwrap().len() <= MAX_STATE);
                    return;
                }
            }
        }
        panic!("large rows should exhaust the byte budget first");
    }

    #[test]
    fn reject_cycles_and_deleting_parents() {
        let m = Template::Projects.module(1);
        let mut call = create(&m);
        let s = State::default().apply(&m, &call, true).unwrap();
        call.expected = 1;
        call.input.insert("Parent".into(), Value::Parent(1));
        let s = s.apply(&m, &call, true).unwrap();
        call.record = 1;
        call.expected = 2;
        call.flow = "Save".into();
        call.input.insert("Parent".into(), Value::Parent(2));
        assert!(s.apply(&m, &call, true).is_err());
        call.flow = "Delete".into();
        assert!(s.apply(&m, &call, true).is_err());
    }
}
