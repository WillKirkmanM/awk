use std::io::{BufRead, BufReader};
use regex::Regex;
use std::cell::RefCell;
use std::rc::Rc;

// 1. The Context
// Holds the state of the current line ($0, $1, NR, NF, etc.)
#[derive(Debug, Clone)]
pub struct AwkContext {
    pub line_number: usize,      // NR
    pub line: String,            // $0
    pub fields: Vec<String>,     // $1, $2, ...
}

impl AwkContext {
    fn new(line_number: usize, line: String) -> Self {
        // Default awk behavior: split by whitespace
        let fields: Vec<String> = line.split_whitespace().map(|s| s.to_string()).collect();
        AwkContext {
            line_number,
            line,
            fields,
        }
    }

    // Helper to get field safely (1-based index)
    pub fn field(&self, index: usize) -> &str {
        if index == 0 {
            &self.line
        } else if index <= self.fields.len() {
            &self.fields[index - 1]
        } else {
            "" // Awk returns empty string for out-of-bounds
        }
    }

    pub fn nf(&self) -> usize {
        self.fields.len()
    }
}

// 2. The Rule System
// A rule consists of a Pattern (Condition) and an Action.
// We use closures (Box<dyn ...>) to allow flexible logic.

type Condition = Box<dyn Fn(&AwkContext) -> bool>;
type Action = Box<dyn Fn(&AwkContext)>;

pub struct Rule {
    condition: Condition,
    action: Action,
}

pub struct MiniAwk {
    rules: Vec<Rule>,
    begin_blocks: Vec<Box<dyn Fn()>>,
    end_blocks: Vec<Box<dyn Fn()>>,
}

impl MiniAwk {
    pub fn new() -> Self {
        MiniAwk {
            rules: Vec::new(),
            begin_blocks: Vec::new(),
            end_blocks: Vec::new(),
        }
    }

    // Add a BEGIN block
    pub fn begin<F: 'static + Fn()>(mut self, block: F) -> Self {
        self.begin_blocks.push(Box::new(block));
        self
    }

    // Add an END block
    pub fn end<F: 'static + Fn()>(mut self, block: F) -> Self {
        self.end_blocks.push(Box::new(block));
        self
    }

    // Add a standard Pattern { Action } rule
    pub fn add_rule<C, A>(mut self, condition: C, action: A) -> Self
    where
        C: 'static + Fn(&AwkContext) -> bool,
        A: 'static + Fn(&AwkContext),
    {
        self.rules.push(Rule {
            condition: Box::new(condition),
            action: Box::new(action),
        });
        self
    }

    // Execute the awk logic on a reader (stdin or file)
    pub fn run<R: BufRead>(&self, reader: R) {
        // 1. Run BEGIN blocks
        for block in &self.begin_blocks {
            block();
        }

        // 2. Process Lines
        for (i, line_result) in reader.lines().enumerate() {
            if let Ok(line) = line_result {
                let ctx = AwkContext::new(i + 1, line);
                
                for rule in &self.rules {
                    // If pattern matches, run action
                    if (rule.condition)(&ctx) {
                        (rule.action)(&ctx);
                    }
                }
            }
        }

        // 3. Run END blocks
        for block in &self.end_blocks {
            block();
        }
    }
}

// --- Usage Example ---

fn main() {
    // Simulate log input (timestamp level component message...)
    let input_data = "\
Timestamp Level Component Message
2026-01-01T12:00:00 INFO auth User login succeeded
2026-01-01T12:01:00 ERROR db Connection failed to 10.0.0.5
2026-01-01T12:02:00 WARN api High latency
2026-01-01T12:03:00 ERROR auth Token expired
2026-01-01T12:04:00 INFO scheduler Job started";

    let reader = BufReader::new(input_data.as_bytes());

    // Regexes to match different log levels/components
    let error_regex = Regex::new(r"\bERROR\b").unwrap();
    let warn_regex = Regex::new(r"\bWARN\b").unwrap();
    let auth_regex = Regex::new(r"\bauth\b").unwrap();

    // Shared counter for errors
    let error_count = Rc::new(RefCell::new(0));
    let error_count_for_action = error_count.clone();

    let awk = MiniAwk::new()
        .begin(|| println!("--- LOG REPORT START ---"))

        // Skip header (no work needed; use `_ctx` to avoid unused var warning)
        .add_rule(|ctx| ctx.line_number > 1, |_ctx| {})

        // Match ERROR lines: print the whole line and increment counter
        .add_rule(
            move |ctx| error_regex.is_match(&ctx.line),
            move |ctx| {
                println!("ERROR: {}", ctx.line);
                *error_count_for_action.borrow_mut() += 1;
            },
        )

        // Match WARN lines: print a short warning
        .add_rule(move |ctx| warn_regex.is_match(&ctx.line), |ctx| {
            println!("WARN: {}", ctx.line);
        })

        // Match auth component events
        .add_rule(move |ctx| auth_regex.is_match(&ctx.line), |ctx| {
            println!("AUTH: {}", ctx.line);
        })

        .end(move || println!("--- LOG REPORT END: {} error(s) ---", *error_count.borrow()));

    awk.run(reader);
}