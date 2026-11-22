//! Runs the agents a window runs (see `agents.rs`): starts each the first
//! time it's asked something, keeps a session with it for each of its
//! conversations, and writes its answer into the workspace as it works.
//!
//! An answer starts as an empty message of the agent's, working (see
//! `yaklet_protocol::Work`), and grows with [`ClientMsg::Progress`] a few
//! times a second as the agent writes and uses its tools. When the agent
//! asks permission for something, the message says so, and its owner
//! answers with the buttons this app shows under it.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use async_channel::Sender;
use gpui::{Context, EventEmitter, Task};
use serde_json::Value;
use yaklet_protocol::{
    ClientMsg, MAX_AGENT_BODY_CHARS, MAX_AGENT_STEPS, Message, Step, StepStatus, Work, WorkState,
};

use crate::acp::{self, Update};
use crate::agents;

/// How often an answer's progress is sent while it's being written.
const PROGRESS_EVERY: Duration = Duration::from_millis(400);

/// How to run one agent.
#[derive(Clone, PartialEq)]
pub struct Setup {
    pub name: String,
    pub runtime: String,
    pub folder: PathBuf,
}

/// Something to ask an agent.
pub struct Ask {
    pub agent_id: String,
    pub channel_id: String,
    /// Which of its conversations in the channel: a thread, or `None` for a
    /// direct message's own. Its answer goes there.
    pub thread: Option<i64>,
    /// What to tell it first, when the conversation is new to it: who and
    /// where it is.
    pub intro: String,
    pub text: String,
}

/// Something its owner should hear about, if they aren't looking.
pub struct HeadsUp {
    pub channel_id: String,
    pub message_id: i64,
    pub title: String,
    pub body: String,
}

/// A conversation: a channel, and a thread in it or `None`.
type Key = (String, Option<i64>);

/// One agent this window runs.
struct Runner {
    setup: Setup,
    agent: Option<Rc<acp::Agent>>,
    starting: bool,
    /// Asked while it was starting.
    waiting: Vec<Ask>,
    conversations: HashMap<Key, Conversation>,
    /// What it last said as it stopped, if it did.
    last_words: String,
    _events: Option<Task<()>>,
}

#[derive(Default)]
struct Conversation {
    session: Option<String>,
    /// Answering something: what's asked meanwhile waits its turn.
    busy: bool,
    queue: VecDeque<Ask>,
}

/// An answer being written.
struct Reply {
    agent_id: String,
    key: Key,
    session: Option<String>,
    client_id: String,
    /// Once the server has it.
    message_id: Option<i64>,
    text: String,
    /// By the agent's id for the tool call.
    steps: Vec<(String, Step)>,
    state: WorkState,
    note: Option<String>,
    /// A permission it's waiting for: the request's id, and the question.
    asking: Option<(Value, acp::Asking)>,
    /// Asked to stop before its session had started.
    stopping: bool,
    /// Changed since its progress was last sent.
    dirty: bool,
    /// What its owner should hear about once the server has it, as a
    /// heads-up needs the message: a title and what to say.
    untold: Option<(String, String)>,
}

impl Reply {
    fn work(&self) -> Work {
        let skip = self.steps.len().saturating_sub(MAX_AGENT_STEPS);
        Work {
            state: self.state,
            steps: self.steps[skip..]
                .iter()
                .map(|(_, step)| step.clone())
                .collect(),
            asking: self.asking.as_ref().map(|(_, asking)| asking.title.clone()),
            note: self.note.clone(),
        }
    }

    /// Its text as it can be sent: cut short if it's too long for one
    /// message.
    fn body(&self) -> String {
        if self.text.chars().count() <= MAX_AGENT_BODY_CHARS {
            return self.text.trim().to_string();
        }
        let cut: String = self.text.chars().take(MAX_AGENT_BODY_CHARS - 60).collect();
        format!(
            "{}\n\n… (cut short: too long for one message)",
            cut.trim_end()
        )
    }
}

pub struct AgentHost {
    outgoing: Sender<ClientMsg>,
    /// Whether the connection is up and the server knows what this window
    /// runs: until then, progress waits.
    online: bool,
    runners: HashMap<String, Runner>,
    replies: Vec<Reply>,
    sent: u64,
    flushing: bool,
    /// Threads where an agent has said only its owner can ask it things.
    declined: HashSet<(String, String, i64)>,
}

impl EventEmitter<HeadsUp> for AgentHost {}

impl AgentHost {
    pub fn new(outgoing: Sender<ClientMsg>) -> Self {
        Self {
            outgoing,
            online: false,
            runners: HashMap::new(),
            replies: Vec::new(),
            sent: 0,
            flushing: false,
            declined: HashSet::new(),
        }
    }

    /// Runs these agents from now on. Any other stops, and what it was
    /// writing says so.
    pub fn run(&mut self, agents: HashMap<String, Setup>, cx: &mut Context<Self>) {
        let gone: Vec<String> = self
            .runners
            .keys()
            .filter(|id| !agents.contains_key(*id))
            .cloned()
            .collect();
        for id in gone {
            self.runners.remove(&id);
            for reply in self.replies.iter_mut().filter(|reply| reply.agent_id == id) {
                if reply.state == WorkState::Working {
                    reply.state = WorkState::Stopped;
                    reply.asking = None;
                    reply.note = Some("It stopped running on this computer.".to_string());
                    reply.dirty = true;
                }
            }
        }
        for (id, setup) in agents {
            match self.runners.get_mut(&id) {
                // A new folder is for its next start.
                Some(runner) => runner.setup = setup,
                None => {
                    self.runners.insert(
                        id,
                        Runner {
                            setup,
                            agent: None,
                            starting: false,
                            waiting: Vec::new(),
                            conversations: HashMap::new(),
                            last_words: String::new(),
                            _events: None,
                        },
                    );
                }
            }
        }
        self.flush(cx);
    }

    /// Whether progress can be sent: the connection is up, and the server
    /// has been told what this window runs.
    pub fn set_online(&mut self, online: bool, cx: &mut Context<Self>) {
        self.online = online;
        if online {
            // The server may have marked them stopped while it couldn't
            // hear: where they are now goes again.
            for reply in &mut self.replies {
                reply.dirty |= reply.state == WorkState::Working;
            }
            self.flush(cx);
        }
    }

    /// Whether `agent_id` has a conversation going in this thread, so a
    /// reply there is for it without naming it.
    pub fn following(&self, agent_id: &str, channel_id: &str, thread: i64) -> bool {
        self.runners.get(agent_id).is_some_and(|runner| {
            runner
                .conversations
                .contains_key(&(channel_id.to_string(), Some(thread)))
        })
    }

    pub fn ask(&mut self, ask: Ask, cx: &mut Context<Self>) {
        let Some(runner) = self.runners.get_mut(&ask.agent_id) else {
            return;
        };
        if runner.agent.is_none() {
            let agent_id = ask.agent_id.clone();
            runner.waiting.push(ask);
            if !runner.starting {
                self.start(agent_id, cx);
            }
            return;
        }
        self.take_turn(ask, cx);
    }

    /// Says, once in a thread, that only its owner can ask it things.
    pub fn decline(
        &mut self,
        agent_id: &str,
        channel_id: &str,
        thread: i64,
        owner: &str,
        cx: &mut Context<Self>,
    ) {
        if !self.runners.contains_key(agent_id)
            || !self
                .declined
                .insert((agent_id.to_string(), channel_id.to_string(), thread))
        {
            return;
        }
        self.sent += 1;
        let _ = self.outgoing.try_send(ClientMsg::Send {
            channel_id: channel_id.to_string(),
            body: format!("Only {owner} can ask me things for now."),
            image_ids: Vec::new(),
            file_ids: Vec::new(),
            client_id: Some(format!("agent-{}-{}", now_ms(), self.sent)),
            parent_id: Some(thread),
            agent_id: Some(agent_id.to_string()),
            work: Some(Work {
                state: WorkState::Done,
                steps: Vec::new(),
                asking: None,
                note: None,
            }),
        });
        cx.notify();
    }

    /// A message of an agent's this window runs: one of its answers, now
    /// that the server has it. Whether it was.
    pub fn heard(&mut self, message: &Message, cx: &mut Context<Self>) -> bool {
        let Some(client_id) = &message.client_id else {
            return false;
        };
        let Some(reply) = self
            .replies
            .iter_mut()
            .find(|reply| reply.client_id == *client_id)
        else {
            return false;
        };
        reply.message_id = Some(message.id);
        // Something that happened before the server had it.
        if let Some((title, body)) = reply.untold.take() {
            cx.emit(HeadsUp {
                channel_id: reply.key.0.clone(),
                message_id: message.id,
                title,
                body,
            });
        }
        self.flush(cx);
        true
    }

    /// The server refused one of its answers, as it can't write there now:
    /// it stops answering.
    pub fn refused(&mut self, client_id: &str, cx: &mut Context<Self>) -> bool {
        let Some(ix) = self
            .replies
            .iter()
            .position(|reply| reply.client_id == client_id)
        else {
            return false;
        };
        let reply = self.replies.remove(ix);
        if let (Some(runner), Some(session)) = (self.runners.get(&reply.agent_id), &reply.session)
            && let Some(agent) = &runner.agent
        {
            if let Some((id, _)) = reply.asking {
                agent.answer(id, None);
            }
            agent.cancel(session);
        }
        cx.notify();
        true
    }

    /// What one of its answers is waiting for permission to do, with the
    /// choices, if it's waiting.
    pub fn asking(&self, message_id: i64) -> Option<&acp::Asking> {
        self.reply(message_id)?
            .asking
            .as_ref()
            .map(|(_, asking)| asking)
    }

    /// Whether this window is writing that answer still, so can stop it.
    pub fn working_on(&self, message_id: i64) -> bool {
        self.reply(message_id)
            .is_some_and(|reply| reply.state == WorkState::Working)
    }

    /// Answers what an answer is waiting for permission to do.
    pub fn choose(&mut self, message_id: i64, choice: &str, cx: &mut Context<Self>) {
        let Some(reply) = self
            .replies
            .iter_mut()
            .find(|reply| reply.message_id == Some(message_id))
        else {
            return;
        };
        let Some((id, _)) = reply.asking.take() else {
            return;
        };
        if let Some(agent) = self
            .runners
            .get(&reply.agent_id)
            .and_then(|runner| runner.agent.as_ref())
        {
            agent.answer(id, Some(choice));
        }
        reply.dirty = true;
        self.flush(cx);
        cx.notify();
    }

    /// Stops an answer being written.
    pub fn stop(&mut self, message_id: i64, cx: &mut Context<Self>) {
        let Some(reply) = self
            .replies
            .iter_mut()
            .find(|reply| reply.message_id == Some(message_id))
        else {
            return;
        };
        if reply.state != WorkState::Working {
            return;
        }
        let agent = self
            .runners
            .get(&reply.agent_id)
            .and_then(|runner| runner.agent.clone());
        match (&reply.session, agent) {
            (Some(session), Some(agent)) => {
                if let Some((id, _)) = reply.asking.take() {
                    agent.answer(id, None);
                }
                agent.cancel(session);
            }
            // Not started yet: it won't be.
            _ => reply.stopping = true,
        }
        cx.notify();
    }

    fn reply(&self, message_id: i64) -> Option<&Reply> {
        self.replies
            .iter()
            .find(|reply| reply.message_id == Some(message_id))
    }

    // --- Starting an agent ---

    fn start(&mut self, agent_id: String, cx: &mut Context<Self>) {
        let Some(runner) = self.runners.get_mut(&agent_id) else {
            return;
        };
        runner.starting = true;
        let setup = runner.setup.clone();
        cx.spawn(async move |this, cx| {
            let folder = setup.folder.clone();
            let runtime = setup.runtime.clone();
            let started = cx
                .background_executor()
                .spawn(async move {
                    std::fs::create_dir_all(&folder).map_err(|error| {
                        format!("its folder, {}, can’t be made: {error}", folder.display())
                    })?;
                    let (program, args) = agents::command(&runtime)?;
                    acp::Agent::start(&program, &args, &folder, &agents::path_variable())
                })
                .await;
            let started = match started {
                Ok(agent) => {
                    let agent = Rc::new(agent);
                    match agent.initialize().await {
                        Ok(_) => Ok(agent),
                        Err(failure) => Err(failure.message),
                    }
                }
                Err(problem) => Err(problem),
            };
            this.update(cx, |host, cx| host.started(&agent_id, started, cx))
                .ok();
        })
        .detach();
    }

    fn started(
        &mut self,
        agent_id: &str,
        started: Result<Rc<acp::Agent>, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(runner) = self.runners.get_mut(agent_id) else {
            return;
        };
        runner.starting = false;
        let waiting = std::mem::take(&mut runner.waiting);
        match started {
            Ok(agent) => {
                let events = agent.events.clone();
                let id = agent_id.to_string();
                runner._events = Some(cx.spawn(async move |this, cx| {
                    while let Ok(event) = events.recv().await {
                        if this
                            .update(cx, |host, cx| host.on_event(&id, event, cx))
                            .is_err()
                        {
                            break;
                        }
                    }
                }));
                runner.agent = Some(agent);
                runner.last_words.clear();
                for ask in waiting {
                    self.take_turn(ask, cx);
                }
            }
            Err(problem) => {
                let name = agents::runtime(&runner.setup.runtime)
                    .map_or("it", |runtime| yaklet_protocol::runtime_name(runtime.id));
                let note = format!("Couldn’t start {name}: {problem}");
                for ask in waiting {
                    let client_id = self.post(&ask, cx);
                    if let Some(reply) = self.reply_mut(&client_id) {
                        reply.state = WorkState::Failed;
                        reply.note = Some(note.clone());
                    }
                }
                self.flush(cx);
            }
        }
    }

    // --- Answering ---

    /// Answers `ask` now, unless its conversation is answering something
    /// else: then it waits its turn.
    fn take_turn(&mut self, ask: Ask, cx: &mut Context<Self>) {
        let Some(runner) = self.runners.get_mut(&ask.agent_id) else {
            return;
        };
        let conversation = runner
            .conversations
            .entry((ask.channel_id.clone(), ask.thread))
            .or_default();
        if conversation.busy {
            conversation.queue.push_back(ask);
            return;
        }
        conversation.busy = true;
        let session = conversation.session.clone();
        let (Some(agent), folder) = (runner.agent.clone(), runner.setup.folder.clone()) else {
            return;
        };
        let client_id = self.post(&ask, cx);
        cx.spawn(async move |this, cx| {
            let (session, fresh) = match session {
                Some(session) => (session, false),
                None => match agent.new_session(&folder, Vec::new()).await {
                    Ok(session) => (session, true),
                    Err(failure) => {
                        this.update(cx, |host, cx| host.finish(&client_id, Err(failure), cx))
                            .ok();
                        return;
                    }
                },
            };
            let go = this
                .update(cx, |host, _| host.began(&client_id, &session))
                .unwrap_or(false);
            let result = if go {
                let text = if fresh {
                    format!("{}\n\n{}", ask.intro, ask.text)
                } else {
                    ask.text
                };
                agent.prompt(&session, &text).await
            } else {
                Ok("cancelled".to_string())
            };
            this.update(cx, |host, cx| host.finish(&client_id, result, cx))
                .ok();
        })
        .detach();
    }

    /// Posts the start of an answer, empty and working, and remembers it.
    /// Its client id.
    fn post(&mut self, ask: &Ask, cx: &mut Context<Self>) -> String {
        self.sent += 1;
        let client_id = format!("agent-{}-{}", now_ms(), self.sent);
        let reply = Reply {
            agent_id: ask.agent_id.clone(),
            key: (ask.channel_id.clone(), ask.thread),
            session: None,
            client_id: client_id.clone(),
            message_id: None,
            text: String::new(),
            steps: Vec::new(),
            state: WorkState::Working,
            note: None,
            asking: None,
            stopping: false,
            dirty: false,
            untold: None,
        };
        let _ = self.outgoing.try_send(ClientMsg::Send {
            channel_id: ask.channel_id.clone(),
            body: String::new(),
            image_ids: Vec::new(),
            file_ids: Vec::new(),
            client_id: Some(client_id.clone()),
            parent_id: ask.thread,
            agent_id: Some(ask.agent_id.clone()),
            work: Some(reply.work()),
        });
        self.replies.push(reply);
        cx.notify();
        client_id
    }

    /// Its session is ready: remembers it for the conversation. Whether to
    /// go on, unless it was stopped meanwhile or isn't wanted any more.
    fn began(&mut self, client_id: &str, session: &str) -> bool {
        let Some(reply) = self
            .replies
            .iter_mut()
            .find(|reply| reply.client_id == client_id)
        else {
            return false;
        };
        reply.session = Some(session.to_string());
        let (agent_id, key, stopping) = (reply.agent_id.clone(), reply.key.clone(), reply.stopping);
        if let Some(conversation) = self
            .runners
            .get_mut(&agent_id)
            .and_then(|runner| runner.conversations.get_mut(&key))
        {
            conversation.session = Some(session.to_string());
        }
        !stopping
    }

    /// The agent's done with an answer, one way or another: it says so, and
    /// the conversation's next question gets its turn.
    fn finish(
        &mut self,
        client_id: &str,
        result: Result<String, acp::Failure>,
        cx: &mut Context<Self>,
    ) {
        let Some(reply) = self
            .replies
            .iter_mut()
            .find(|reply| reply.client_id == client_id)
        else {
            // Refused by the server, or its agent stopped running here.
            return;
        };
        let runner = self.runners.get(&reply.agent_id);
        let name = runner.map_or("it".to_string(), |runner| {
            yaklet_protocol::runtime_name(&runner.setup.runtime).to_string()
        });
        let last_words = runner
            .map(|runner| runner.last_words.clone())
            .unwrap_or_default();
        let (state, note) = match result {
            Ok(why) => match why.as_str() {
                "cancelled" => (WorkState::Stopped, None),
                "refusal" => (
                    WorkState::Failed,
                    Some("It declined to do that.".to_string()),
                ),
                "max_tokens" | "max_turn_requests" => (
                    WorkState::Done,
                    Some("It stopped there: it reached its limit for one answer.".to_string()),
                ),
                _ => (WorkState::Done, None),
            },
            Err(failure) if failure.code == acp::AUTH_REQUIRED => (
                WorkState::Failed,
                Some(format!(
                    "{name} isn’t signed in on this computer. Sign in to it there, then ask again."
                )),
            ),
            Err(failure) if !last_words.is_empty() => (
                WorkState::Failed,
                Some(format!("{} {last_words}", failure.message)),
            ),
            Err(failure) => (WorkState::Failed, Some(failure.message)),
        };
        if let Some((id, _)) = reply.asking.take()
            && let Some(agent) = runner.and_then(|runner| runner.agent.as_ref())
        {
            agent.answer(id, None);
        }
        reply.state = state;
        reply.note = note;
        // Whatever it was doing has ended with it.
        for (_, step) in &mut reply.steps {
            if step.status == StepStatus::Running {
                step.status = if state == WorkState::Done {
                    StepStatus::Done
                } else {
                    StepStatus::Failed
                };
            }
        }
        reply.dirty = true;
        let body = match state {
            WorkState::Done => first_line(&reply.text).unwrap_or("Done.").to_string(),
            WorkState::Stopped => "Stopped.".to_string(),
            _ => reply.note.clone().unwrap_or_default(),
        };
        let (agent_id, key) = (reply.agent_id.clone(), reply.key.clone());
        let title = self.runner_name(&agent_id);
        self.tell(client_id, title, body, cx);
        self.flush(cx);
        // Its turn's over.
        let next = self
            .runners
            .get_mut(&agent_id)
            .and_then(|runner| runner.conversations.get_mut(&key))
            .and_then(|conversation| {
                conversation.busy = false;
                conversation.queue.pop_front()
            });
        if let Some(next) = next {
            self.take_turn(next, cx);
        }
        cx.notify();
    }

    /// Tells its owner about an answer: now, if the server has it, or as
    /// soon as it does.
    fn tell(&mut self, client_id: &str, title: String, body: String, cx: &mut Context<Self>) {
        let Some(reply) = self.reply_mut(client_id) else {
            return;
        };
        match reply.message_id {
            Some(message_id) => {
                let channel_id = reply.key.0.clone();
                cx.emit(HeadsUp {
                    channel_id,
                    message_id,
                    title,
                    body,
                });
            }
            None => reply.untold = Some((title, body)),
        }
    }

    fn runner_name(&self, agent_id: &str) -> String {
        self.runners
            .get(agent_id)
            .map(|runner| runner.setup.name.clone())
            .unwrap_or_default()
    }

    fn reply_mut(&mut self, client_id: &str) -> Option<&mut Reply> {
        self.replies
            .iter_mut()
            .find(|reply| reply.client_id == client_id)
    }

    // --- Hearing from it ---

    fn on_event(&mut self, agent_id: &str, event: acp::Event, cx: &mut Context<Self>) {
        match event {
            acp::Event::Update { session, update } => {
                let Some(reply) = self.answering(agent_id, &session) else {
                    return;
                };
                match acp::read_update(&update) {
                    Update::Text(text) => reply.text.push_str(&text),
                    Update::Tool { id, title, status } => {
                        match reply.steps.iter_mut().find(|(known, _)| *known == id) {
                            Some((_, step)) => {
                                if let Some(title) = title {
                                    step.title = title;
                                }
                                if let Some(status) = status {
                                    step.status = status;
                                }
                            }
                            None => reply.steps.push((
                                id,
                                Step {
                                    title: title.unwrap_or_else(|| "Working".to_string()),
                                    status: status.unwrap_or(StepStatus::Running),
                                },
                            )),
                        }
                    }
                    Update::Other => return,
                }
                reply.dirty = true;
                self.flush_soon(cx);
            }
            acp::Event::Permission {
                id,
                session,
                asking,
            } => {
                let agent = self
                    .runners
                    .get(agent_id)
                    .and_then(|runner| runner.agent.clone());
                let name = self.runner_name(agent_id);
                let Some(reply) = self.answering(agent_id, &session) else {
                    if let Some(agent) = agent {
                        agent.answer(id, None);
                    }
                    return;
                };
                let (client_id, body) = (reply.client_id.clone(), asking.title.clone());
                reply.asking = Some((id, asking));
                reply.dirty = true;
                self.tell(&client_id, format!("{name} is asking"), body, cx);
                self.flush(cx);
                cx.notify();
            }
            acp::Event::Exited(said) => {
                let Some(runner) = self.runners.get_mut(agent_id) else {
                    return;
                };
                // Its sessions went with it; what it was answering finishes
                // as its questions fail.
                runner.agent = None;
                runner._events = None;
                runner.last_words = said;
                for conversation in runner.conversations.values_mut() {
                    conversation.session = None;
                }
            }
        }
    }

    /// The answer `agent_id` is writing in `session`, if it's writing one.
    fn answering(&mut self, agent_id: &str, session: &str) -> Option<&mut Reply> {
        self.replies.iter_mut().find(|reply| {
            reply.agent_id == agent_id
                && reply.state == WorkState::Working
                && reply.session.as_deref() == Some(session)
        })
    }

    // --- Sending its progress ---

    /// Sends the answers that have changed in a moment, so a burst of
    /// changes goes as one.
    fn flush_soon(&mut self, cx: &mut Context<Self>) {
        if self.flushing {
            return;
        }
        self.flushing = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PROGRESS_EVERY).await;
            this.update(cx, |host, cx| {
                host.flushing = false;
                host.flush(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Sends what's changed of each answer the server has, and forgets
    /// those finished and sent.
    fn flush(&mut self, _cx: &mut Context<Self>) {
        if !self.online {
            return;
        }
        for reply in &mut self.replies {
            let (true, Some(message_id)) = (reply.dirty, reply.message_id) else {
                continue;
            };
            let _ = self.outgoing.try_send(ClientMsg::Progress {
                channel_id: reply.key.0.clone(),
                message_id,
                body: reply.body(),
                work: reply.work(),
            });
            reply.dirty = false;
        }
        self.replies
            .retain(|reply| reply.state == WorkState::Working || reply.dirty);
    }
}

/// The first line of `text` with something on it, to say in a notification.
fn first_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|line| !line.is_empty())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(text: &str) -> Reply {
        Reply {
            agent_id: "a".into(),
            key: ("c".into(), None),
            session: None,
            client_id: "x".into(),
            message_id: None,
            text: text.into(),
            steps: (0..MAX_AGENT_STEPS + 3)
                .map(|n| {
                    (
                        format!("t{n}"),
                        Step {
                            title: format!("step {n}"),
                            status: StepStatus::Done,
                        },
                    )
                })
                .collect(),
            state: WorkState::Working,
            note: None,
            asking: None,
            stopping: false,
            dirty: false,
            untold: None,
        }
    }

    #[test]
    fn an_answer_too_long_is_cut_short() {
        let long = reply(&"a".repeat(MAX_AGENT_BODY_CHARS + 10));
        let body = long.body();
        assert!(body.chars().count() <= MAX_AGENT_BODY_CHARS);
        assert!(body.ends_with("(cut short: too long for one message)"));
        assert_eq!(reply("  hi \n").body(), "hi");
    }

    #[test]
    fn only_the_latest_steps_are_sent() {
        let work = reply("").work();
        assert_eq!(work.steps.len(), MAX_AGENT_STEPS);
        assert_eq!(work.steps[0].title, "step 3");
    }

    #[test]
    fn a_notification_says_the_first_line() {
        assert_eq!(first_line("\n  \nHere it is.\nMore"), Some("Here it is."));
        assert_eq!(first_line(""), None);
    }
}
