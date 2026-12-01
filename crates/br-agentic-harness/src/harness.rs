use std::sync::Arc;

use br_llm_clients_core::Client;

use br_agentic_contract::{Fields, IncomingPort, PromptPort, ThreadAccess, ToolsPort, WebAccess};
use br_agentic_harness_contract::{HarnessHistory, MailPort, SandboxPort, SkillsPort};

use crate::client_adapter::ClientAdapter;
use crate::history::HistoryAdapter;
use crate::incoming::IncomingAdapter;
use crate::prompt::PromptAdapter;
use crate::shared::Shared;
use crate::tools::ToolsAdapter;

pub struct HarnessBuilder<F: Fields> {
    history: Arc<dyn HarnessHistory>,
    prompt: Arc<dyn PromptPort<F>>,
    tools: Arc<dyn ToolsPort<F>>,
    mail: Option<Arc<dyn MailPort>>,
    skills: Option<Arc<dyn SkillsPort>>,
    sandbox: Option<Arc<dyn SandboxPort>>,
    web: Option<WebAccess>,
}

impl<F: Fields> HarnessBuilder<F> {
    pub fn mail(mut self, mail: Arc<dyn MailPort>) -> Self {
        self.mail = Some(mail);
        self
    }

    pub fn skills(mut self, skills: Arc<dyn SkillsPort>) -> Self {
        self.skills = Some(skills);
        self
    }

    pub fn sandbox(mut self, sandbox: Arc<dyn SandboxPort>) -> Self {
        self.sandbox = Some(sandbox);
        self
    }

    pub fn web_access(mut self, web: WebAccess) -> Self {
        self.web = Some(web);
        self
    }

    pub fn build(self) -> Harness<F> {
        let shared = Arc::new(Shared::default());
        Harness {
            history: Arc::new(HistoryAdapter::new(
                Arc::clone(&self.history),
                Arc::clone(&shared),
            )),
            prompt: Arc::new(PromptAdapter::new(self.prompt)),
            tools: Arc::new(ToolsAdapter::new(
                self.tools,
                self.mail.clone(),
                self.sandbox.clone(),
                Arc::clone(&shared),
            )),
            incoming: Arc::new(IncomingAdapter::new(
                self.history,
                self.mail,
                Arc::clone(&shared),
            )),
            skills: self.skills,
            sandbox: self.sandbox,
            web: self.web,
            shared,
        }
    }
}

pub struct Harness<F: Fields> {
    pub(crate) history: Arc<HistoryAdapter>,
    pub(crate) prompt: Arc<PromptAdapter<F>>,
    pub(crate) tools: Arc<ToolsAdapter<F>>,
    incoming: Arc<IncomingAdapter>,
    skills: Option<Arc<dyn SkillsPort>>,
    pub(crate) sandbox: Option<Arc<dyn SandboxPort>>,
    pub(crate) web: Option<WebAccess>,
    pub(crate) shared: Arc<Shared>,
}

impl<F: Fields> Harness<F> {
    pub fn builder(
        history: Arc<dyn HarnessHistory>,
        prompt: Arc<dyn PromptPort<F>>,
        tools: Arc<dyn ToolsPort<F>>,
    ) -> HarnessBuilder<F> {
        HarnessBuilder {
            history,
            prompt,
            tools,
            mail: None,
            skills: None,
            sandbox: None,
            web: None,
        }
    }

    pub fn history(&self) -> Arc<dyn ThreadAccess> {
        self.history.clone()
    }

    pub fn prompt(&self) -> Arc<dyn PromptPort<F>> {
        self.prompt.clone()
    }

    pub fn tools(&self) -> Arc<dyn ToolsPort<F>> {
        self.tools.clone()
    }

    /// The incoming adapter. With no mail port it gives no mail and serves compaction only.
    pub fn incoming(&self) -> Option<Arc<dyn IncomingPort>> {
        Some(self.incoming.clone() as Arc<dyn IncomingPort>)
    }

    /// Wraps the model client of the node, so that the harness observes its calls. A runner that
    /// does not wrap its client gets no compaction during a run.
    pub fn client(&self, inner: Arc<dyn Client>) -> Arc<dyn Client> {
        Arc::new(ClientAdapter::new(inner, Arc::clone(&self.shared)))
    }

    pub fn skills(&self) -> Option<&Arc<dyn SkillsPort>> {
        self.skills.as_ref()
    }
}
