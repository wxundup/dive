//! Other programs give Dive work: Claude Code, Codex, Cursor and whatever else speaks the Model Context Protocol. `dive --mcp` speaks it with them
//! and passes each call on to the Dive that runs. Their tasks go into the background, on a desktop the user does not see. Their words allow nothing:
//! every step that counts is asked, and only the user can answer. They see their own tasks and nothing else of what Dive does.
use dive_background::Job;
use dive_desk::mcp::Tool;
use dive_types::{Value, json, py};

use crate::core::Core;

/// Tasks of theirs that may be under way or waiting at once.
pub const MOST: usize = 8;
/// Seconds one call may wait for a task. Some programs give up on a call after a minute.
pub const LONGEST: f64 = 50.0;
const OFF: &str = "The user has not allowed this. They can turn on “Tasks from other agents” in Dive's settings";

pub fn tools() -> Vec<Tool> {
    let text = |about: &str| json!({"type": "string", "description": about});
    vec![
        ("start_task", "Gives Dive a task to do on this PC: in websites where the user is signed in, in documents, and in programs. It works in the background, out of the user's sight, and never takes their mouse or keyboard. Say what is to be done and what counts as done, not which buttons to press. Before it sends, buys, deletes or runs something, Dive asks the user. Returns the id of the task at once.",
            json!({"task": text("The whole task, with everything Dive has to know. It does not see this conversation.")}), 1),
        ("look_at_task", "How far a task is: its status, last steps, result and files. With wait it answers when the task is over or needs the user, after that many seconds at the latest.",
            json!({"id": text("The id that start_task gave"), "wait": {"type": "number", "description": "Seconds, 50 at most"}}), 1),
        ("add_to_task", "Tells Dive more about a task that still runs, such as a correction.", json!({"id": text("The id of the task"), "text": text("What it should know")}), 2),
        ("stop_task", "Ends a task. What it has done already stays done.", json!({"id": text("The id of the task")}), 1),
    ]
}

fn told(job: &Job) -> String {
    let steps: Vec<String> = job.steps[job.steps.len().saturating_sub(8)..].iter().map(|s| format!("- {}", s.text)).collect();
    let status = match job.status { "asking" => "waiting for the user to say yes or no to a step", "working" => "under way", s => s };
    let mut out = vec![format!("Task {}: {status}", job.id)];
    if !steps.is_empty() { out.push(format!("Last steps:\n{}", steps.join("\n"))) }
    if job.over() && !job.result.is_empty() { out.push(format!("Result:\n{}", job.result)) }
    if !job.files.is_empty() { out.push(format!("Files:\n{}", job.files.join("\n"))) }
    out.join("\n\n")
}

impl Core {
    /// One call of a tool, by the program of that name.
    pub fn for_agent(&self, who: &str, tool: &str, args: &Value) -> Result<String, String> {
        if !self.get(|s| s.on("agents")) { return Err(OFF.into()) }
        let who: String = who.chars().filter(|c| c.is_alphanumeric() || " .-_".contains(*c)).take(40).collect();
        let who = if who.trim().is_empty() { "Another program".into() } else { who.trim().to_string() };
        let text = |k: &str| args[k].as_str().unwrap_or("").trim();
        let work = &self.quiet.work;
        if tool == "start_task" {
            if !self.can_work() { return Err("Background work needs Claude Code, which is not set up in Dive".into()) }
            static ONE: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
            let _one = ONE.lock(); // two at the same moment would both find room for the last one
            if work.live().iter().filter(|j| !j.by.is_empty()).count() >= MOST { return Err(format!("{MOST} tasks are under way already. Wait until one is done")) }
            let task = py::head(text("task"), 8000);
            let job = work.start_for(task, &self.job_tier(task), &who).map_err(|e| e.to_string())?;
            return Ok(format!("Dive has begun with task {}: {}", job.id, job.title));
        }
        let id = text("id");
        let find = || work.all().into_iter().find(|j| j.id == id && j.by == who).ok_or_else(|| format!("You gave no task {id}"));
        find()?;
        match tool {
            "look_at_task" => {
                let end = self.now() + args["wait"].as_f64().unwrap_or(0.0).clamp(0.0, LONGEST);
                self.until(end, || work.closed() || find().map_or(true, |j| j.status != "working"));
                if !self.get(|s| s.on("agents")) { return Err(OFF.into()) } // they may have turned it off meanwhile
                Ok(told(&find()?))
            }
            "add_to_task" => if work.add_for(id, py::head(text("text"), 8000)) { Ok("Dive knows it now".into()) } else { Err("That task is over".into()) },
            "stop_task" => if work.stop(id) { Ok("Stopped".into()) } else { Err("That task is over".into()) },
            _ => Err("There is no such tool".into()),
        }
    }
}
